use std::collections::HashMap;

use crate::{
    BladeColor, Dimension, FramePart, Geometry, MAX_MESHES, MAX_VERTICES, MeshDefinition, MeshKind,
    MeshMaterial, TextureValue,
    analysis::completion::{Operation, mesh_constructor},
    extrusion::{Extrusion, ExtrusionError, Section},
    mesh::{Rotation, translated_span},
    surface::REMOVED_MATCAP,
};

use super::{
    Diagnostic, GeometryChange, Parser, geometry_steps::MeshBounds, number::NumberBinding,
    surface::SurfaceBinding,
};

pub(super) enum GlobalValue {
    Material(MeshMaterial),
    Color(BladeColor),
    Pattern(TextureValue),
    Number(NumberBinding),
}

pub(super) enum LocalValue {
    Path(Section),
    Mesh,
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
pub(super) struct MeshBudget {
    meshes: usize,
    vertices: usize,
}

impl MeshBudget {
    fn release(&mut self, mesh: MeshDefinition) {
        self.meshes -= 1;
        self.vertices -= mesh.geometry.vertex_count();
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
                            LocalValue::Path(self.section_path(
                                value_start,
                                (kind, name),
                                meshes,
                                &resolve,
                            )?)
                        } else {
                            let (geometry, operation, operation_start) = self.mesh_geometry(
                                head,
                                value_start,
                                (kind, name),
                                &locals,
                                &resolve,
                                budget,
                            )?;
                            let mut mesh = MeshDefinition::new(
                                name,
                                kind,
                                geometry,
                                self.adjustments.mesh_scale(),
                            );
                            if !mesh.valid_adjusted_transform() {
                                self.mark_mesh_geometry_failure();
                                return Err(self.error(
                                    operation_start,
                                    "adjust makes the mesh unrepresentable",
                                ));
                            }
                            let bounds = self.record_new_mesh(
                                operation_start..self.offset,
                                operation,
                                name,
                                &mesh,
                            );
                            self.record_scene_meshes(meshes, Some(&mesh));
                            let first_reference = self.texture_reference_count();
                            let first_material = self.material_reference_count();
                            let end = self.mesh_operations(
                                &mut mesh, name, globals, &locals, bounds, meshes,
                            )?;
                            self.record_binding_texture(first_reference, start..end);
                            self.record_binding_material(first_material, start..end);
                            if let Some(trace) = &mut self.geometry_trace
                                && let Some((_, path)) = trace.mesh_path
                            {
                                trace.live_mesh_paths.push((kind, name, path));
                            }
                            meshes.push(mesh);
                            LocalValue::Mesh
                        }
                    };
                    locals.insert(name, value);
                    self.end_operation();
                }
                "delete" => {
                    self.begin_operation(start, "delete", None);
                    let (name, name_start) = self.identifier()?;
                    self.begin_operation(start, "delete", Some((kind, name)));
                    let Some(LocalValue::Mesh) = locals.remove(name) else {
                        return Err(self.error(name_start, format!("unknown mesh `{name}`")));
                    };
                    let index = meshes[block_start..]
                        .iter()
                        .position(|mesh| mesh.name() == name)
                        .expect("active mesh binding refers to a live mesh");
                    budget.release(meshes.remove(block_start + index));
                    self.frames.delete_handler(part, name);
                    if let Some(trace) = &mut self.geometry_trace {
                        trace.live_mesh_paths.retain(|&(mesh_kind, mesh_name, _)| {
                            mesh_kind != kind || mesh_name != name
                        });
                    }
                    self.record_geometry(start, "delete", (kind, name), GeometryChange::Delete);
                    self.record_scene_mesh_deleted(kind, name);
                    self.record_scene_meshes(meshes, None);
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

    fn parameter_dimension(
        &mut self,
        axis: char,
        centered: bool,
        resolve: &super::number::ResolveNumber<'_>,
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
            if number.dimension != crate::Dimension::Length
                || !crate::valid_dimension(meters, centered)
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
        resolve: &super::number::ResolveNumber<'_>,
        budget: &mut MeshBudget,
    ) -> Result<(Geometry, &'static str, usize), Diagnostic> {
        if self.rest().starts_with('(')
            && let Some(operation) = mesh_constructor(head)
        {
            let (values, starts) = self.primitive_arguments(operation, resolve)?;
            let [first, second, third] = values;
            let geometry = match operation.name {
                "box" => Geometry::Box(values),
                "cylinder" => Geometry::Cylinder {
                    radius: first,
                    length: second,
                },
                "cone" => Geometry::Cone {
                    radius: first,
                    length: second,
                },
                "torus" => {
                    if second >= first {
                        return Err(
                            self.error(starts[1], "tubeRadius must be less than majorRadius")
                        );
                    }
                    let axial_radius = if third == 0.0 { second } else { third };
                    Geometry::Torus {
                        major_radius: first,
                        tube_radius: second,
                        axial_radius,
                    }
                }
                "sphere" => Geometry::Sphere { radius: first },
                "tube" => {
                    if second >= first {
                        return Err(
                            self.error(starts[1], "innerRadius must be less than outerRadius")
                        );
                    }
                    Geometry::Tube {
                        outer_radius: first,
                        inner_radius: second,
                        length: third,
                    }
                }
                _ => unreachable!(),
            };
            self.reserve_mesh(budget, start, geometry.vertex_count())?;
            if !geometry.valid_transform([0.0; 3], Rotation::IDENTITY) {
                return Err(self.error(
                    start,
                    format!("{head} dimensions must produce a representable mesh"),
                ));
            }
            return Ok((geometry, operation.name, start));
        }
        let Some(LocalValue::Path(section)) = locals.get(head) else {
            let mut paths = locals.iter().filter_map(|(name, value)| match value {
                LocalValue::Path(_) => Some(name),
                LocalValue::Mesh | LocalValue::Number(_) => None,
            });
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
        self.reserve_mesh(budget, start, section.vertex_count())?;
        self.punctuation('.')?;
        let dot_end = self.offset;
        self.skip_trivia();
        let operation_start = self.offset;
        let operation = self.take_word();
        self.mark_method(dot_end, operation_start, operation, Some(target));
        if operation != "extrude" {
            return Err(self.error(operation_start, "expected `extrude`"));
        }
        self.extrusion(section)
            .map(|extrusion| (Geometry::Extrusion(extrusion), "extrude", operation_start))
    }

    fn primitive_arguments(
        &mut self,
        operation: &Operation,
        resolve: &super::number::ResolveNumber<'_>,
    ) -> Result<([f32; 3], [usize; 3]), Diagnostic> {
        self.punctuation('(')?;
        let parameters = operation.parameters;
        let mut values = [0.0; 3];
        let mut starts = [0; 3];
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
            if values[index] != 0.0 {
                return Err(self.error(start, format!("duplicate argument `{}`", parameter.name)));
            }
            let (axis, centered) = match parameter.name {
                "x" => ('X', true),
                "y" => ('Y', true),
                "z" | "length" => ('Z', true),
                _ => ('R', false),
            };
            self.skip_trivia();
            starts[index] = self.offset;
            values[index] = self.parameter_dimension(axis, centered, resolve)?;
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
        for (parameter, value) in parameters.iter().zip(values) {
            if !parameter.optional && value == 0.0 {
                return Err(self.error(
                    self.offset,
                    format!("missing argument `{}`", parameter.name),
                ));
            }
        }
        self.punctuation(')')?;
        Ok((values, starts))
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

    fn extrusion(&mut self, section: &Section) -> Result<Extrusion, Diagnostic> {
        self.punctuation('(')?;
        self.skip_trivia();
        let length_start = self.offset;
        let length = self.length('Z')?;
        self.skip_trivia();
        let (end_scale, scale_start) = if self.consume(',') {
            self.word("endScale")?;
            self.punctuation('=')?;
            self.skip_trivia();
            let start = self.offset;
            (self.end_scale()?, start)
        } else {
            (1.0, self.offset)
        };
        self.punctuation(')')?;
        Extrusion::new(section.clone(), length, end_scale).map_err(|error| match error {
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
        bounds: Option<MeshBounds>,
        meshes: &[MeshDefinition],
    ) -> Result<usize, Diagnostic> {
        let mut change = bounds.as_ref().map(|bounds| bounds.mesh(mesh));
        let mut end = self.offset;
        self.skip_trivia();
        while self.consume('.') {
            let (method, start) = self.operation_method(Some((mesh.kind, name)))?;
            if method == "onFrame" {
                self.frame_handler(
                    FramePart::from(mesh.kind),
                    name,
                    globals,
                    Some(locals),
                    start,
                )?;
                return Ok(self.offset);
            }
            self.punctuation('(')?;
            let mut material_name = None;
            match method {
                "move" => {
                    let offset = self.mesh_axes("move", |parser| {
                        parser.signed_length(
                            parser.offset,
                            "move distance must be representable in meters",
                        )
                    })?;
                    let translation =
                        std::array::from_fn(|axis| mesh.translation[axis] + offset[axis]);
                    if !mesh.geometry.valid_transform(translation, mesh.rotation) {
                        if let Geometry::Extrusion(extrusion) = &mesh.geometry
                            && (mesh.rotation != Rotation::IDENTITY
                                || translated_span(0.0, extrusion.length, translation[2]))
                        {
                            self.mark_mesh_geometry_failure();
                        }
                        return Err(self.error(start, "move makes the mesh unrepresentable"));
                    }
                    mesh.translation = translation;
                }
                "rotate" => {
                    let resolve = |name: &str| scene_number(globals, locals, name);
                    let degrees = self.mesh_axes("rotate", |parser| {
                        let start = parser.offset;
                        let number = parser.number_expression(&resolve)?.number;
                        if number.dimension != Dimension::Angle || !number.value.is_finite() {
                            return Err(parser.error(start, "rotation requires a finite angle"));
                        }
                        Ok(number.value)
                    })?;
                    let rotation = mesh.rotation.then(degrees);
                    if !mesh.geometry.valid_transform(mesh.translation, rotation) {
                        self.mark_mesh_geometry_failure();
                        return Err(self.error(start, "rotate makes the mesh unrepresentable"));
                    }
                    mesh.rotation = rotation;
                }
                "material" => {
                    let (name, start) = self.identifier()?;
                    let Some(GlobalValue::Material(material)) =
                        globals.get(name).filter(|_| !locals.contains_key(name))
                    else {
                        return Err(self.error(start, format!("unknown material `{name}`")));
                    };
                    mesh.material = *material;
                    material_name = Some(name);
                }
                "color" => {
                    mesh.material.color =
                        self.named_color(globals, |name| locals.contains_key(name))?;
                }
                "emission" => mesh.material.emission = self.emission()?,
                _ => {
                    return Err(self.error(
                        start,
                        "expected `move`, `rotate`, `material`, `color`, or `emission`",
                    ));
                }
            }
            self.punctuation(')')?;
            if matches!(method, "move" | "rotate") && !mesh.valid_adjusted_transform() {
                self.mark_mesh_geometry_failure();
                return Err(self.error(start, "adjust makes the mesh unrepresentable"));
            }
            end = self.offset;
            if let Some(name) = material_name {
                self.record_material_texture(name, start..end);
            }
            if matches!(method, "move" | "rotate") {
                change = bounds.as_ref().map(|bounds| bounds.mesh(mesh));
            }
            if let Some(change) = &change {
                self.record_geometry(start, method, (mesh.kind, name), change.clone());
                if matches!(method, "material" | "color" | "emission") {
                    self.record_mesh_material(material_name, mesh.material);
                }
            }
            self.record_scene_meshes(meshes, Some(mesh));
            self.skip_trivia();
        }
        Ok(end)
    }

    fn mark_mesh_geometry_failure(&mut self) {
        if let Some(trace) = &mut self.geometry_trace {
            trace.failure_path = trace.mesh_path;
        }
    }

    fn mesh_axes<T: Copy + Default>(
        &mut self,
        operation: &str,
        mut parse_value: impl FnMut(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<[T; 3], Diagnostic> {
        let mut offset = [None; 3];
        loop {
            let (name, start) = self.identifier()?;
            let axis = match name {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                _ => {
                    return Err(
                        self.error(start, format!("expected {operation} axis `x`, `y`, or `z`"))
                    );
                }
            };
            if offset[axis].is_some() {
                return Err(self.error(start, format!("duplicate {operation} axis `{name}`")));
            }
            self.punctuation('=')?;
            self.skip_trivia();
            offset[axis] = Some(parse_value(self)?);
            self.skip_trivia();
            if !self.consume(',') {
                return Ok(offset.map(|value| value.unwrap_or_default()));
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
