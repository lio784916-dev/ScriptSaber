use std::collections::HashMap;
use std::fmt;

use scriptsaber_geometry::{
    EvaluatedMeshGeometry, Extrusion, ExtrusionError, Geometry, Lathe, MeshDefinitionGeometry,
    Section, SectionPoint, sin_cos_degrees,
};
use scriptsaber_model::{
    BladeColor, Dimension, FramePart, MAX_MESHES, MAX_VERTICES, MeshDefinition, MeshKind,
    TextureValue, ValueType,
    catalog::{
        AXIAL_SEGMENTS, DEFAULT_ROUND_ROWS, DEFAULT_ROUND_SEGMENTS, MAX_BEND_DEGREES,
        MAX_TWIST_DEGREES, Operation, PATTERN_COUNT, ParameterForm, ParameterHint, REMOVED_MATCAP,
        ROUND_SEGMENTS, check_move_axes, mesh_constructor,
    },
};

use super::{
    Diagnostic, GeometryChange, Parser, SceneHandle,
    number::{NumberBinding, ResolveNumber},
    subdivision_error,
    surface::{MaterialBinding, SurfaceBinding, UNLIT_CONFLICT},
};

enum MeshEffect<'a> {
    Transform,
    // Expansion checks need the complete call before allocating vertices.
    Expansion,
    Material(Option<&'a str>),
}

pub(super) enum GlobalValue {
    Material(MaterialBinding),
    Color(BladeColor),
    Pattern(TextureValue),
    Number(NumberBinding),
}

pub(super) enum LocalValue {
    OpenPath {
        points: Vec<SectionPoint>,
        handles: Vec<SceneHandle>,
    },
    ClosedPath(Section),
    Mesh {
        on_frame: bool,
    },
    Number(NumberBinding),
}

fn scene_number<'a>(
    globals: &'a HashMap<&str, GlobalValue>,
    locals: &'a HashMap<&str, LocalValue>,
    name: &str,
) -> Option<&'a NumberBinding> {
    match locals.get(name) {
        Some(LocalValue::Number(binding)) => Some(binding),
        Some(_) => None,
        None => match globals.get(name) {
            Some(GlobalValue::Number(binding)) => Some(binding),
            _ => None,
        },
    }
}

#[derive(Default)]
struct PrimitiveArguments {
    dimensions: [f32; 3],
    dimension_starts: [usize; 3],
    subdivisions: [Option<usize>; 2],
}

#[derive(Default)]
pub(super) struct MeshBudget {
    meshes: usize,
    vertices: usize,
}

impl MeshBudget {
    fn release(&mut self, mesh: &MeshDefinition) {
        self.meshes -= 1;
        self.vertices -= mesh.mesh.vertex_count();
    }
}

impl<'a> Parser<'a> {
    pub(super) fn global_value(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
        binding_start: usize,
        name: &'a str,
        name_start: usize,
        meshes: &[MeshDefinition],
    ) -> Result<GlobalValue, Diagnostic> {
        self.skip_trivia();
        if self.rest().starts_with('#') {
            return self.color().map(GlobalValue::Color);
        }
        let start = self.offset;
        let constructor = self.take_word();
        self.skip_trivia();
        let suffix = self.rest().chars().next();
        self.offset = start;
        if !constructor.is_empty() {
            self.begin_operation(start, constructor, None);
        }
        let resolve = |name: &str| match globals.get(name) {
            Some(GlobalValue::Number(binding)) => Some(binding),
            _ => None,
        };
        let binding = SurfaceBinding {
            name,
            start: binding_start,
            meshes,
        };
        match (constructor, suffix) {
            ("material", Some('(')) => self
                .material_chain(globals, binding)
                .map(GlobalValue::Material),
            ("matcap", Some('(')) => Err(self.error(start, REMOVED_MATCAP)),
            ("texture", Some('.')) => self
                .pattern_expression(globals, binding, true)
                .map(GlobalValue::Pattern),
            _ if self.starts_number(&resolve) => self
                .number_binding(&resolve, name_start..name_start + name.len())
                .map(GlobalValue::Number),
            _ => self
                .pattern_expression(globals, binding, true)
                .map(GlobalValue::Pattern),
        }
    }

    pub(super) fn named_block(
        &mut self,
        kind: MeshKind,
        globals: &HashMap<&'a str, GlobalValue>,
        budget: &mut MeshBudget,
        meshes: &mut Vec<MeshDefinition>,
    ) -> Result<(), Diagnostic> {
        let mut locals = HashMap::new();
        let part = FramePart::from(kind);
        let block_start = meshes.len();
        loop {
            self.skip_trivia();
            if self.consume('}') {
                return Ok(());
            }
            let start = self.offset;
            self.end_operation();
            match self.take_word() {
                "event" => self.event_declaration(
                    part,
                    globals,
                    Some(&locals),
                    |name| locals.contains_key(name),
                    start,
                )?,
                "let" => {
                    self.begin_operation(start, "let", None);
                    let (name, name_start) = self.identifier()?;
                    if locals.contains_key(name) || self.frames.has_event(part, name) {
                        return Err(self.error(name_start, format!("duplicate name `{name}`")));
                    }
                    self.punctuation('=')?;
                    self.skip_trivia();
                    let value_start = self.offset;
                    let resolve = |name: &str| scene_number(globals, &locals, name);
                    let starts_number = self.starts_number(&resolve);
                    let value = if starts_number && !self.starts_geometry_constructor() {
                        LocalValue::Number(
                            self.number_binding(&resolve, name_start..name_start + name.len())?,
                        )
                    } else {
                        let (head, _) = self.identifier()?;
                        self.begin_operation(value_start, head, Some((kind, name)));
                        self.skip_trivia();
                        if head == "path2" && self.rest().starts_with('(') {
                            self.section_path(value_start, (kind, name), meshes, &resolve)?
                        } else {
                            let target = (kind, name);
                            let (mut mesh, operation, operation_start, end_scale) = if head
                                == "merge"
                                && self.rest().starts_with('(')
                            {
                                let mesh = self.merge_meshes(
                                    target,
                                    value_start,
                                    &mut locals,
                                    budget,
                                    meshes,
                                )?;
                                (mesh, "merge", value_start, None)
                            } else if head == "copy" && self.rest().starts_with('(') {
                                self.punctuation('(')?;
                                let (source, at) = self.identifier()?;
                                self.punctuation(')')?;
                                let Some(original) =
                                    meshes[block_start..].iter().find(|m| m.name() == source)
                                else {
                                    return Err(self.error(
                                        at,
                                        format!("unknown live mesh `{source}` in this part"),
                                    ));
                                };
                                self.reserve_mesh(
                                    budget,
                                    value_start,
                                    original.mesh.vertex_count(),
                                )?;
                                self.inherit_mesh_paths(kind, source);
                                let mut mesh = original.clone();
                                mesh.name = name.into();
                                (mesh, "copy", value_start, None)
                            } else {
                                let (geometry, operation, start) = self.mesh_geometry(
                                    head,
                                    value_start,
                                    target,
                                    &locals,
                                    &resolve,
                                    budget,
                                )?;
                                let end_scale = match &geometry {
                                    Geometry::Extrusion(extrusion) => Some(extrusion.end_scale()),
                                    _ => None,
                                };
                                let mesh = MeshDefinition::new(
                                    name,
                                    kind,
                                    geometry.evaluate(),
                                    self.adjustments.mesh_scale(),
                                );
                                (mesh, operation, start, end_scale)
                            };
                            if !mesh.mesh.valid_transform([1.0; 3]) {
                                self.mark_mesh_geometry_failure();
                                return Err(self.error(
                                    operation_start,
                                    format!(
                                        "{operation} dimensions must produce a representable mesh"
                                    ),
                                ));
                            }
                            if !mesh.valid_adjusted_transform() {
                                self.mark_mesh_geometry_failure();
                                return Err(self.error(
                                    operation_start,
                                    "adjust makes the mesh unrepresentable",
                                ));
                            }
                            let change = self.record_new_mesh(
                                operation_start..self.offset,
                                operation,
                                name,
                                &mesh,
                                end_scale,
                                meshes,
                            );
                            if operation == "lathe"
                                && let Some(LocalValue::OpenPath { points, handles }) =
                                    locals.get(head)
                            {
                                self.record_scene_lathe(points, handles);
                            }
                            let initial_vertices = mesh.mesh.vertex_count();
                            let first_reference = self.texture_reference_count();
                            let first_material = self.material_reference_count();
                            let (end, on_frame) = self.mesh_operations(
                                &mut mesh, name, globals, &locals, change, meshes,
                            )?;
                            budget.vertices =
                                budget.vertices - initial_vertices + mesh.mesh.vertex_count();
                            self.record_binding_texture(first_reference, start..end);
                            self.record_binding_material(first_material, start..end);
                            self.record_mesh_paths(kind, name);
                            meshes.push(mesh);
                            LocalValue::Mesh { on_frame }
                        }
                    };
                    locals.insert(name, value);
                    self.end_operation();
                }
                "delete" => {
                    self.begin_operation(start, "delete", None);
                    let (name, name_start) = self.identifier()?;
                    self.begin_operation(start, "delete", Some((kind, name)));
                    let Some(LocalValue::Mesh { .. }) = locals.remove(name) else {
                        return Err(self.error(name_start, format!("unknown mesh `{name}`")));
                    };
                    let index = meshes[block_start..]
                        .iter()
                        .position(|mesh| mesh.name() == name)
                        .expect("active mesh binding refers to a live mesh");
                    budget.release(&meshes.remove(block_start + index));
                    self.frames.delete_handler(part, name);
                    self.forget_mesh(kind, name);
                    self.record_mesh_step(
                        start,
                        "delete",
                        (kind, name),
                        Some(&GeometryChange::Delete),
                        meshes,
                        None,
                    );
                }
                _ => return Err(self.error(start, "expected `event`, `let`, `delete`, or `}`")),
            }
        }
    }

    fn starts_geometry_constructor(&mut self) -> bool {
        let start = self.offset;
        let name = self.take_word();
        self.skip_trivia();
        let matched =
            (name == "path2" || mesh_constructor(name).is_some()) && self.rest().starts_with('(');
        self.offset = start;
        matched
    }

    fn merge_meshes(
        &mut self,
        (kind, name): (MeshKind, &'a str),
        start: usize,
        locals: &mut HashMap<&'a str, LocalValue>,
        budget: &mut MeshBudget,
        meshes: &mut Vec<MeshDefinition>,
    ) -> Result<MeshDefinition, Diagnostic> {
        self.punctuation('(')?;
        self.skip_trivia();
        let mut sources = Vec::new();
        if !self.rest().starts_with(')') {
            loop {
                let (source, at) = self.identifier()?;
                match locals.get(source) {
                    Some(LocalValue::Mesh { on_frame: false }) => {}
                    Some(LocalValue::Mesh { on_frame: true }) => {
                        return Err(
                            self.error(at, format!("cannot merge mesh `{source}` with .onFrame"))
                        );
                    }
                    _ => {
                        return Err(
                            self.error(at, format!("unknown live mesh `{source}` in this part"))
                        );
                    }
                }
                if sources.contains(&source) {
                    return Err(self.error(at, format!("duplicate merge source `{source}`")));
                }
                sources.push(source);
                self.skip_trivia();
                if !self.consume(',') {
                    break;
                }
            }
        }
        self.skip_trivia();
        if sources.len() < 2 {
            return Err(self.error(self.offset, "merge requires at least two mesh bindings"));
        }
        self.punctuation(')')?;

        let mut inputs = sources.into_iter().map(|source| {
            locals.remove(source);
            let index = meshes
                .iter()
                .position(|mesh| mesh.kind() == kind && mesh.name() == source)
                .expect("active mesh binding refers to a live mesh");
            let mut input = meshes.remove(index);
            budget.release(&input);
            self.inherit_mesh_paths(kind, source);
            self.forget_mesh(kind, source);
            if input.sources.is_empty() {
                input.add_leaf_source(super::geometry_steps::qualified_name(kind, source));
            }
            input
        });
        let mut merged = inputs.next().expect("merge has at least two inputs");
        for input in inputs {
            merged.append_source(input);
        }
        merged.name = name.into();
        self.reserve_mesh(budget, start, merged.mesh.vertex_count())?;
        Ok(merged)
    }

    fn forget_mesh(&mut self, kind: MeshKind, name: &'a str) {
        if let Some(trace) = &mut self.geometry_trace {
            trace
                .live_mesh_paths
                .retain(|&(mesh_kind, mesh_name, _)| mesh_kind != kind || mesh_name != name);
        }
        self.record_scene_mesh_deleted(kind, name);
    }

    fn parameter_dimension(
        &mut self,
        axis: char,
        centered: bool,
        resolve: &ResolveNumber<'_>,
    ) -> Result<f32, Diagnostic> {
        self.skip_trivia();
        if self
            .rest()
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        {
            let start = self.offset;
            let number = self.number_expression(resolve)?.number;
            let meters = number.value as f32;
            if number.dimension != scriptsaber_model::Dimension::Length
                || !scriptsaber_model::valid_dimension(meters, centered)
            {
                return Err(self.error(
                    start,
                    format!("{axis} dimension must be positive and representable in meters"),
                ));
            }
            Ok(meters)
        } else {
            self.dimension(axis, centered)
        }
    }

    fn mesh_geometry(
        &mut self,
        head: &'a str,
        start: usize,
        target: (MeshKind, &'a str),
        locals: &HashMap<&str, LocalValue>,
        resolve: &ResolveNumber<'_>,
        budget: &mut MeshBudget,
    ) -> Result<(Geometry, &'static str, usize), Diagnostic> {
        if self.rest().starts_with('(')
            && let Some(operation) = mesh_constructor(head)
        {
            let PrimitiveArguments {
                dimensions,
                dimension_starts,
                subdivisions,
            } = self.primitive_arguments(operation, resolve)?;
            let [first, second, third] = dimensions;
            let segments = subdivisions[0].unwrap_or(if head == "box" {
                1
            } else {
                DEFAULT_ROUND_SEGMENTS
            });
            let rows = subdivisions[1].unwrap_or(DEFAULT_ROUND_ROWS);
            let geometry = match operation.name {
                "box" => Geometry::Box {
                    size: dimensions,
                    segments,
                },
                "cylinder" => Geometry::Cylinder {
                    radius: first,
                    length: second,
                    segments,
                },
                "cone" => Geometry::Cone {
                    radius: first,
                    length: second,
                    segments,
                },
                "torus" => {
                    if second >= first {
                        return Err(self.error(
                            dimension_starts[1],
                            "tubeRadius must be less than majorRadius",
                        ));
                    }
                    let axial_radius = if third == 0.0 { second } else { third };
                    Geometry::Torus {
                        major_radius: first,
                        tube_radius: second,
                        axial_radius,
                        segments,
                        tube_segments: rows,
                    }
                }
                "sphere" => Geometry::Sphere {
                    radius: first,
                    segments,
                    rings: rows,
                },
                "tube" => {
                    if second >= first {
                        return Err(self.error(
                            dimension_starts[1],
                            "innerRadius must be less than outerRadius",
                        ));
                    }
                    Geometry::Tube {
                        outer_radius: first,
                        inner_radius: second,
                        length: third,
                        segments,
                    }
                }
                _ => unreachable!(),
            };
            self.reserve_mesh(budget, start, geometry.vertex_count())?;
            return Ok((geometry, operation.name, start));
        }
        let is_path = |value: &LocalValue| {
            matches!(
                value,
                LocalValue::OpenPath { .. } | LocalValue::ClosedPath(_)
            )
        };
        let Some(path) = locals.get(head).filter(|value| is_path(value)) else {
            let mut paths = locals
                .iter()
                .filter_map(|(name, value)| is_path(value).then_some(name));
            let message = match (paths.next(), paths.next()) {
                (Some(name), None) => format!("unknown path `{head}`; expected section `{name}`"),
                _ => {
                    format!(
                        "expected a primitive constructor or a defined path; unknown name `{head}`"
                    )
                }
            };
            return Err(self.error(start, message));
        };
        if let Some(trace) = &mut self.geometry_trace {
            trace.mesh_path = Some((target.0, head));
        }
        self.punctuation('.')?;
        let dot_end = self.offset;
        self.skip_trivia();
        let operation_start = self.offset;
        let operation = self.take_word();
        self.mark_method(dot_end, operation_start, operation, Some(target));
        let (geometry, name) = match (path, operation) {
            (LocalValue::ClosedPath(section), "extrude") => (
                Geometry::Extrusion(self.extrusion(section, resolve)?),
                "extrude",
            ),
            (LocalValue::OpenPath { points, .. }, "lathe") => {
                self.punctuation('(')?;
                self.skip_trivia();
                let segments = if self.rest().starts_with(')') {
                    DEFAULT_ROUND_SEGMENTS
                } else {
                    self.word("segments")?;
                    self.punctuation('=')?;
                    self.subdivision(ROUND_SEGMENTS, resolve)?
                };
                self.punctuation(')')?;
                let lathe = Lathe::new(points, segments).map_err(|message| {
                    self.mark_mesh_geometry_failure();
                    self.error(operation_start, message)
                })?;
                (Geometry::Lathe(lathe), "lathe")
            }
            (LocalValue::ClosedPath(_), "lathe") => {
                return Err(self.error(operation_start, "lathe requires an open path2"));
            }
            (LocalValue::OpenPath { .. }, "extrude") => {
                return Err(self.error(operation_start, "extrude requires a closed path2"));
            }
            (LocalValue::ClosedPath(_), _) => {
                return Err(self.error(operation_start, "expected `extrude`"));
            }
            _ => return Err(self.error(operation_start, "expected `lathe`")),
        };
        self.reserve_mesh(budget, start, geometry.vertex_count())?;
        Ok((geometry, name, operation_start))
    }

    fn primitive_arguments(
        &mut self,
        operation: &Operation,
        resolve: &ResolveNumber<'_>,
    ) -> Result<PrimitiveArguments, Diagnostic> {
        self.punctuation('(')?;
        let parameters = operation.parameters;
        let mut arguments = PrimitiveArguments::default();
        let mut seen = [false; 5];
        let mut named = false;
        let mut position = 0;
        self.skip_trivia();
        while !self.rest().starts_with(')') {
            let start = self.offset;
            let name = self.take_word();
            self.skip_trivia();
            let index = if !name.is_empty() && self.consume('=') {
                named = true;
                parameters
                    .iter()
                    .position(|param| param.name == name)
                    .ok_or_else(|| self.error(start, format!("unknown argument `{name}`")))?
            } else {
                self.offset = start;
                if named {
                    return Err(
                        self.error(start, "positional arguments must precede named arguments")
                    );
                }
                if position == parameters.len() {
                    return Err(self.error(start, "too many arguments"));
                }
                position
            };
            let parameter = &parameters[index];
            if !named && parameter.form == ParameterForm::Named {
                return Err(self.error(start, format!("argument {} must be named", parameter.name)));
            }
            if std::mem::replace(&mut seen[index], true) {
                return Err(self.error(start, format!("duplicate argument `{}`", parameter.name)));
            }
            self.skip_trivia();
            if parameter.is_subdivision() {
                let slot = usize::from(parameter.name != "segments");
                arguments.subdivisions[slot] = Some(self.subdivision(*parameter, resolve)?);
            } else {
                let (axis, centered) = match parameter.name {
                    "x" => ('X', true),
                    "y" => ('Y', true),
                    "z" | "length" => ('Z', true),
                    _ => ('R', false),
                };
                arguments.dimension_starts[index] = self.offset;
                arguments.dimensions[index] = self.parameter_dimension(axis, centered, resolve)?;
            }
            self.skip_trivia();
            if !self.consume(',') {
                break;
            }
            self.skip_trivia();
            if self.rest().starts_with(')') {
                return Err(self.error(self.offset, "expected an argument after `,`"));
            }
            position += 1;
        }
        for (parameter, seen) in parameters.iter().zip(seen) {
            if !parameter.optional && !seen {
                return Err(self.error(
                    self.offset,
                    format!("missing argument `{}`", parameter.name),
                ));
            }
        }
        self.punctuation(')')?;
        Ok(arguments)
    }

    fn reserve_mesh(
        &mut self,
        budget: &mut MeshBudget,
        start: usize,
        vertices: usize,
    ) -> Result<(), Diagnostic> {
        if budget.meshes == MAX_MESHES {
            return Err(self.error(
                start,
                format!("a saber supports at most {MAX_MESHES} live meshes"),
            ));
        }
        if budget.vertices + vertices > MAX_VERTICES {
            if let Some(trace) = &mut self.geometry_trace {
                trace.shared_vertex_budget = true;
            }
            return Err(self.error(
                start,
                format!("a saber supports at most {MAX_VERTICES} live vertices"),
            ));
        }
        budget.meshes += 1;
        budget.vertices += vertices;
        Ok(())
    }

    pub(super) fn subdivision(
        &mut self,
        parameter: ParameterHint,
        resolve: &ResolveNumber<'_>,
    ) -> Result<usize, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let number = self.number_expression(resolve)?.number;
        if number.dimension != Dimension::Scalar || !parameter.accepts_subdivision(number.value) {
            return Err(self.error(start, subdivision_error(&parameter)));
        }
        Ok(number.value as usize)
    }

    fn extrusion(
        &mut self,
        section: &Section,
        resolve: &ResolveNumber<'_>,
    ) -> Result<Extrusion, Diagnostic> {
        self.punctuation('(')?;
        self.skip_trivia();
        let length_start = self.offset;
        let length = self.length('Z')?;
        let mut scale_start = self.offset;
        let mut end_scale = None;
        let mut segments = None;
        self.skip_trivia();
        while self.consume(',') {
            let (name, start) = self.identifier()?;
            self.punctuation('=')?;
            self.skip_trivia();
            match name {
                "endScale" if end_scale.is_none() => {
                    scale_start = self.offset;
                    end_scale = Some(self.end_scale()?);
                }
                "segments" if segments.is_none() => {
                    segments = Some(self.subdivision(AXIAL_SEGMENTS, resolve)?);
                }
                "endScale" | "segments" => {
                    return Err(self.error(start, format!("duplicate argument {name}")));
                }
                _ => return Err(self.error(start, format!("unknown argument {name}"))),
            }
            self.skip_trivia();
        }
        self.punctuation(')')?;
        Extrusion::new(
            section.clone(),
            length,
            end_scale.unwrap_or(1.0),
            segments.unwrap_or(1),
        )
        .map_err(|error| match error {
            ExtrusionError::InvalidLength => self.error(length_start, "invalid extrusion length"),
            ExtrusionError::InvalidScale => {
                self.error(scale_start, "endScale must be greater than 0 and at most 1")
            }
            ExtrusionError::CollapsedTip => {
                self.mark_mesh_geometry_failure();
                self.error(
                    scale_start,
                    "endScale makes the tip section unrepresentable",
                )
            }
        })
    }

    fn mesh_operations(
        &mut self,
        mesh: &mut MeshDefinition,
        name: &'a str,
        globals: &HashMap<&'a str, GlobalValue>,
        locals: &HashMap<&'a str, LocalValue>,
        mut change: Option<GeometryChange>,
        meshes: &[MeshDefinition],
    ) -> Result<(usize, bool), Diagnostic> {
        let resolve = |name: &str| scene_number(globals, locals, name);
        let target = (mesh.kind(), name);
        let mut outline_affects_depth = self.geometry_trace.as_ref().is_some_and(|trace| {
            !trace.merged_mesh_paths.is_empty()
                || trace.mesh_path.is_some_and(|(_, path)| {
                    matches!(locals.get(path), Some(LocalValue::OpenPath { .. }))
                })
        });
        let mut end = self.offset;
        self.skip_trivia();
        while self.consume('.') {
            let (method, start) = self.operation_method(Some(target))?;
            if method == "onFrame" {
                self.frame_handler(
                    FramePart::from(mesh.kind()),
                    name,
                    globals,
                    Some(locals),
                    start,
                )?;
                return Ok((self.offset, true));
            }
            self.punctuation('(')?;
            let mut path_dependent = true;
            let effect = match method {
                "scale" => {
                    mesh.mesh.scale(self.scale_factors(&resolve)?);
                    MeshEffect::Transform
                }
                "move" => {
                    let offset = self.move_offset(&resolve)?;
                    // After a rotation the source XY outline can contribute to depth.
                    path_dependent = outline_affects_depth || offset[0] != 0.0 || offset[1] != 0.0;
                    mesh.mesh.translate(offset);
                    MeshEffect::Transform
                }
                "rotate" => {
                    let (degrees, center) = self.rotation_angles(&resolve)?;
                    outline_affects_depth |= degrees[..2].iter().any(|angle| angle % 180.0 != 0.0);
                    mesh.mesh.rotate(degrees, center);
                    MeshEffect::Transform
                }
                "bend" => {
                    let degrees = self.deformation_angle(&resolve, "bend", MAX_BEND_DEGREES)?;
                    self.skip_trivia();
                    let axis = if self.consume(',') {
                        self.word("axis")?;
                        self.punctuation('=')?;
                        let (axis, start) = self.identifier()?;
                        ValueType::BendAxis
                            .transform_axes()
                            .iter()
                            .position(|&name| name == axis)
                            .ok_or_else(|| self.error(start, "expected bend axis x or y"))?
                    } else {
                        0
                    };
                    if !mesh.mesh.bend(degrees, axis) {
                        self.mark_mesh_geometry_failure();
                        return Err(
                            self.error(start, "bend angle is too tight for the mesh thickness")
                        );
                    }
                    outline_affects_depth |= degrees != 0.0;
                    MeshEffect::Transform
                }
                "inflate" => {
                    self.skip_trivia();
                    let at = self.offset;
                    let distance = self.number_expression(&resolve)?.number;
                    if distance.dimension != Dimension::Length
                        || !distance.value.is_finite()
                        || distance.value <= 0.0
                    {
                        return Err(self.error(at, "inflate requires a positive finite length"));
                    }
                    mesh.mesh.inflate(distance.value);
                    MeshEffect::Transform
                }
                "invert" => {
                    mesh.mesh.invert();
                    MeshEffect::Transform
                }
                "twist" => {
                    let degrees = self.deformation_angle(&resolve, "twist", MAX_TWIST_DEGREES)?;
                    mesh.mesh.twist(degrees);
                    MeshEffect::Transform
                }
                "radial" | "linear" => {
                    let count = self.subdivision(PATTERN_COUNT, &resolve)?;
                    self.skip_trivia();
                    if method == "radial" {
                        let [step, start_angle] = if self.consume(',') {
                            self.mesh_axes("radial", ["step", "start"], |parser, name| {
                                parser.transform_angle(&resolve, name)
                            })?
                        } else {
                            [None; 2]
                        };
                        self.punctuation(')')?;
                        self.check_expansion(
                            mesh,
                            meshes,
                            start,
                            format_args!(".radial({count})"),
                            Some(count),
                        )?;
                        let step = step.unwrap_or(360.0 / count as f64) % 360.0;
                        let start_angle = start_angle.unwrap_or_default() % 360.0;
                        mesh.radial(count, start_angle, step);
                    } else {
                        if !self.consume(',') {
                            return Err(
                                self.error(self.offset, "linear requires at least one axis")
                            );
                        }
                        let offset =
                            self.mesh_axes("linear", ["x", "y", "z"], |parser, name| {
                                let at = parser.offset;
                                let number = parser.number_expression(&resolve)?.number;
                                if number.dimension != Dimension::Length
                                    || !number.value.is_finite()
                                {
                                    return Err(parser
                                        .error(at, format!("{name} requires a finite length")));
                                }
                                Ok(number.value)
                            })?;
                        self.punctuation(')')?;
                        self.check_expansion(
                            mesh,
                            meshes,
                            start,
                            format_args!(".linear({count})"),
                            Some(count),
                        )?;
                        mesh.linear(count, offset.map(Option::unwrap_or_default));
                    }
                    MeshEffect::Expansion
                }
                "mirror" => {
                    let (axis, at) = self.identifier()?;
                    let index = ValueType::MirrorAxis
                        .transform_axes()
                        .iter()
                        .position(|&name| name == axis)
                        .ok_or_else(|| self.error(at, "expected mirror axis x, y, or z"))?;
                    self.punctuation(')')?;
                    self.check_expansion(
                        mesh,
                        meshes,
                        start,
                        format_args!(".mirror({axis})"),
                        Some(2),
                    )?;
                    mesh.mirror(index);
                    outline_affects_depth |= index == 2;
                    MeshEffect::Expansion
                }
                "flat" => {
                    self.skip_trivia();
                    if !self.rest().starts_with(')') {
                        return Err(self.error(self.offset, "flat takes no arguments"));
                    }
                    self.punctuation(')')?;
                    self.check_expansion(mesh, meshes, start, format_args!(".flat()"), None)?;
                    mesh.flatten_normals();
                    MeshEffect::Expansion
                }
                "material" => {
                    let (name, start) = self.identifier()?;
                    let Some(GlobalValue::Material(material)) =
                        globals.get(name).filter(|_| !locals.contains_key(name))
                    else {
                        return Err(self.error(start, format!("unknown material `{name}`")));
                    };
                    mesh.material = material.value;
                    mesh.material_has_explicit_optics = material.has_explicit_optics;
                    MeshEffect::Material(Some(name))
                }
                "color" => {
                    mesh.material.color =
                        self.named_color(globals, |name| locals.contains_key(name))?;
                    MeshEffect::Material(None)
                }
                "emission" => {
                    mesh.material.emission = self.emission()?;
                    MeshEffect::Material(None)
                }
                "unlit" => {
                    if mesh.material_has_explicit_optics {
                        return Err(self.error(start, UNLIT_CONFLICT));
                    }
                    mesh.material.unlit = true;
                    MeshEffect::Material(None)
                }
                _ => {
                    return Err(self.error(
                        start,
                        "expected `scale`, `move`, `rotate`, `bend`, `twist`, `inflate`, `invert`, `flat`, `radial`, `linear`, `mirror`, `material`, `color`, `emission`, or `unlit`",
                    ));
                }
            };
            if !matches!(effect, MeshEffect::Expansion) {
                self.punctuation(')')?;
            }
            if !matches!(effect, MeshEffect::Material(_)) {
                if !mesh.mesh.valid_transform([1.0; 3]) {
                    if path_dependent {
                        self.mark_mesh_geometry_failure();
                    }
                    return Err(
                        self.error(start, format!("{method} makes the mesh unrepresentable"))
                    );
                }
                if !mesh.valid_adjusted_transform() {
                    self.mark_mesh_geometry_failure();
                    return Err(self.error(start, "adjust makes the mesh unrepresentable"));
                }
                if let Some(GeometryChange::Mesh { end_scale, .. }) = change {
                    change = Some(GeometryChange::for_mesh(mesh, end_scale));
                }
            }
            end = self.offset;
            if let MeshEffect::Material(Some(name)) = effect {
                self.record_material_texture(name, start..end);
            }
            self.record_mesh_step(start, method, target, change.as_ref(), meshes, Some(mesh));
            if let MeshEffect::Material(material_name) = effect {
                self.record_mesh_material(material_name, mesh.material);
            }
            self.skip_trivia();
        }
        Ok((end, false))
    }

    fn check_expansion(
        &mut self,
        mesh: &MeshDefinition,
        meshes: &[MeshDefinition],
        start: usize,
        call: fmt::Arguments<'_>,
        copies: Option<usize>,
    ) -> Result<(), Diagnostic> {
        let base = mesh.mesh.vertex_count();
        let needed = copies.map_or_else(|| mesh.mesh.flat_vertex_count(), |count| base * count);
        let used: usize = meshes.iter().map(|mesh| mesh.mesh.vertex_count()).sum();
        if used + needed <= MAX_VERTICES {
            return Ok(());
        }
        if let Some(trace) = &mut self.geometry_trace {
            trace.shared_vertex_budget = true;
        }
        let breakdown = match copies {
            None => format!("{} triangles * 3 = {needed}", needed / 3),
            Some(count) => format!("{base} * {count} = {needed}"),
        };
        Err(self.error(
            start,
            format!("vertex limit exceeded ({MAX_VERTICES}): {call} needs {breakdown} vertices (used {used})"),
        ))
    }

    fn mark_mesh_geometry_failure(&mut self) {
        if let Some(trace) = &mut self.geometry_trace {
            trace.failure_paths.extend(trace.mesh_path);
            trace.failure_paths.extend(&trace.merged_mesh_paths);
        }
    }

    fn scale_factors(&mut self, resolve: &ResolveNumber<'_>) -> Result<[f64; 3], Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let name = self.take_word();
        self.skip_trivia();
        let named = !name.is_empty() && self.rest().starts_with('=');
        self.offset = start;
        let factor = |parser: &mut Self| {
            let start = parser.offset;
            let number = parser.number_expression(resolve)?.number;
            if number.dimension != Dimension::Scalar
                || !number.value.is_finite()
                || number.value <= 0.0
            {
                return Err(parser.error(start, "scale factor must be a positive finite scalar"));
            }
            Ok(number.value)
        };
        if named {
            let axes = self.mesh_axes("scale", ["x", "y", "z"], |parser, _| factor(parser))?;
            Ok(axes.map(|value| value.unwrap_or(1.0)))
        } else {
            Ok([factor(self)?; 3])
        }
    }

    fn move_offset(&mut self, resolve: &ResolveNumber<'_>) -> Result<[f64; 3], Diagnostic> {
        let names = ["x", "y", "z", "radius", "angle"];
        let values = self.mesh_axes("move", names, |parser, name| {
            let start = parser.offset;
            match name {
                "angle" => parser.transform_angle(resolve, "move angle"),
                "radius" => {
                    let number = parser.number_expression(resolve)?.number;
                    if number.dimension != Dimension::Length || !number.value.is_finite() {
                        return Err(parser.error(start, "move radius requires a finite length"));
                    }
                    Ok(number.value)
                }
                _ => parser
                    .signed_length(start, "move distance must be representable in meters")
                    .map(f64::from),
            }
        })?;
        check_move_axes(
            |key| {
                names
                    .iter()
                    .zip(values)
                    .any(|(&name, value)| name == key && value.is_some())
            },
            true,
        )
        .map_err(|message| self.error(self.offset, message))?;
        let [x, y, z, radius, angle] = values;
        let z = z.unwrap_or_default();
        if let (Some(radius), Some(angle)) = (radius, angle) {
            let (sin, cos) = sin_cos_degrees(angle);
            Ok([radius * cos, radius * sin, z])
        } else {
            Ok([x.unwrap_or_default(), y.unwrap_or_default(), z])
        }
    }

    fn rotation_angles(
        &mut self,
        resolve: &ResolveNumber<'_>,
    ) -> Result<([f64; 3], bool), Diagnostic> {
        let [x, y, z, pivot] =
            self.mesh_axes("rotate", ["x", "y", "z", "pivot"], |parser, name| {
                if name != "pivot" {
                    return parser.transform_angle(resolve, "rotation");
                }
                let (pivot, start) = parser.identifier()?;
                if pivot != "center" {
                    return Err(parser.error(start, "expected rotation pivot center"));
                }
                Ok(0.0)
            })?;
        if [x, y, z].iter().all(Option::is_none) {
            return Err(self.error(self.offset, "expected at least one rotation axis"));
        }
        Ok(([x, y, z].map(Option::unwrap_or_default), pivot.is_some()))
    }

    fn transform_angle(
        &mut self,
        resolve: &ResolveNumber<'_>,
        label: &str,
    ) -> Result<f64, Diagnostic> {
        let start = self.offset;
        let number = self.number_expression(resolve)?.number;
        if number.dimension != Dimension::Angle || !number.value.is_finite() {
            return Err(self.error(start, format!("{label} requires a finite angle")));
        }
        Ok(number.value)
    }

    fn deformation_angle(
        &mut self,
        resolve: &ResolveNumber<'_>,
        method: &str,
        limit: f64,
    ) -> Result<f64, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let angle = self.transform_angle(resolve, method)?;
        if angle.abs() > limit {
            return Err(self.error(
                start,
                format!("{method} angle must be between -{limit}deg and {limit}deg"),
            ));
        }
        Ok(angle)
    }

    fn mesh_axes<const N: usize>(
        &mut self,
        operation: &str,
        names: [&str; N],
        mut parse_value: impl FnMut(&mut Self, &str) -> Result<f64, Diagnostic>,
    ) -> Result<[Option<f64>; N], Diagnostic> {
        let mut values = [None; N];
        loop {
            let (name, start) = self.identifier()?;
            let index = names.iter().position(|&axis| axis == name).ok_or_else(|| {
                self.error(
                    start,
                    format!("expected {operation} axis or option ({})", names.join(", ")),
                )
            })?;
            if values[index].is_some() {
                return Err(self.error(
                    start,
                    format!("duplicate {operation} axis or option {name}"),
                ));
            }
            self.punctuation('=')?;
            self.skip_trivia();
            values[index] = Some(parse_value(self, name)?);
            self.skip_trivia();
            if !self.consume(',') {
                return Ok(values);
            }
        }
    }

    pub(super) fn named_color(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
        shadowed: impl FnOnce(&str) -> bool,
    ) -> Result<BladeColor, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        if self.rest().starts_with('#') {
            return self.color();
        }
        let name = self.take_word();
        if name == "context" {
            self.skip_trivia();
            if self.rest().starts_with('.') {
                self.offset = start;
                return self.color();
            }
        }
        match globals.get(name).filter(|_| !shadowed(name)) {
            Some(GlobalValue::Color(color)) => Ok(*color),
            _ => Err(self.error(start, format!("unknown color `{name}`; expected a named color, `context.playerColor`, or `#RRGGBB`"))),
        }
    }
}
