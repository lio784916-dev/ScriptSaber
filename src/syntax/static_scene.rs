use std::{collections::HashMap, ops::Range};

use crate::{
    BladeColor, BladeMaterial, Geometry, MAX_MESHES, MAX_VERTICES, MeshDefinition, MeshKind,
    extrusion::{Extrusion, ExtrusionError, Section},
    mesh::{BOX_VERTICES, CYLINDER_VERTICES, translated_span},
    surface::{MatCap, StaticMaterial},
};

use super::{
    Diagnostic, GeometryChange, Parser, geometry_steps::MeshBounds, number::NumberBinding,
    surface::Pattern,
};

pub(super) enum GlobalValue {
    Material(StaticMaterial),
    Color(BladeColor),
    Pattern(Pattern),
    MatCap(MatCap),
    Number(NumberBinding),
}

enum LocalValue {
    Path(Section),
    Mesh,
    Number(NumberBinding),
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
        binding_span: Range<usize>,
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
        match (constructor, suffix) {
            ("material", Some('(')) => self.material_chain(globals).map(GlobalValue::Material),
            ("matcap", Some('(')) => self.matcap_expression(globals).map(GlobalValue::MatCap),
            ("texture", Some('.')) => self.pattern_expression(globals).map(GlobalValue::Pattern),
            _ if self.starts_number(&resolve) => self
                .number_binding(&resolve, binding_span)
                .map(GlobalValue::Number),
            _ => self.pattern_expression(globals).map(GlobalValue::Pattern),
        }
    }

    pub(super) fn named_block(
        &mut self,
        kind: MeshKind,
        globals: &HashMap<&str, GlobalValue>,
        budget: &mut MeshBudget,
        meshes: &mut Vec<MeshDefinition>,
    ) -> Result<(), Diagnostic> {
        let mut locals = HashMap::new();
        let block_start = meshes.len();
        loop {
            self.skip_trivia();
            if self.consume('}') {
                return Ok(());
            }
            let start = self.offset;
            self.end_operation();
            match self.take_word() {
                "let" => {
                    self.begin_operation(start, "let", None);
                    let (name, name_start) = self.identifier()?;
                    if locals.contains_key(name) {
                        return Err(self.error(name_start, format!("duplicate name `{name}`")));
                    }
                    self.punctuation('=')?;
                    self.skip_trivia();
                    let value_start = self.offset;
                    let resolve = |name: &str| match locals.get(name) {
                        Some(LocalValue::Number(binding)) => Some(binding),
                        Some(_) => None,
                        None => match globals.get(name) {
                            Some(GlobalValue::Number(binding)) => Some(binding),
                            _ => None,
                        },
                    };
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
                            let mut mesh =
                                MeshDefinition::new(name, kind, geometry, BladeMaterial::default());
                            let bounds = self.record_new_mesh(
                                operation_start..self.offset,
                                operation,
                                name,
                                &mesh,
                            );
                            self.record_scene_meshes(meshes, Some(&mesh));
                            self.mesh_operations(
                                &mut mesh, name, globals, &locals, bounds, meshes,
                            )?;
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
                    if let Some(trace) = &mut self.geometry_trace {
                        trace.live_mesh_paths.retain(|&(mesh_kind, mesh_name, _)| {
                            mesh_kind != kind || mesh_name != name
                        });
                    }
                    self.record_geometry(start, "delete", (kind, name), GeometryChange::Delete);
                    self.record_scene_mesh_deleted(kind, name);
                    self.record_scene_meshes(meshes, None);
                }
                _ => return Err(self.error(start, "expected `let`, `delete`, or `}`")),
            }
        }
    }

    fn starts_geometry_constructor(&mut self) -> bool {
        let start = self.offset;
        let name = self.take_word();
        self.skip_trivia();
        let matched = matches!(name, "path2" | "box" | "cylinder") && self.rest().starts_with('(');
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
        if self.rest().starts_with('(') {
            match head {
                "box" => {
                    self.reserve_mesh(budget, start, BOX_VERTICES)?;
                    self.punctuation('(')?;
                    let x = self.parameter_dimension('X', true, resolve)?;
                    self.punctuation(',')?;
                    let y = self.parameter_dimension('Y', true, resolve)?;
                    self.punctuation(',')?;
                    let z = self.parameter_dimension('Z', true, resolve)?;
                    self.punctuation(')')?;
                    return Ok((Geometry::Box([x, y, z]), "box", start));
                }
                "cylinder" => {
                    self.reserve_mesh(budget, start, CYLINDER_VERTICES)?;
                    self.punctuation('(')?;
                    let radius = self.parameter_dimension('R', false, resolve)?;
                    self.punctuation(',')?;
                    let length = self.parameter_dimension('Z', true, resolve)?;
                    self.punctuation(')')?;
                    let cylinder = Geometry::Cylinder { radius, length };
                    if !cylinder.valid_translation([0.0; 3]) {
                        return Err(self.error(
                            start,
                            "cylinder dimensions must produce a representable mesh",
                        ));
                    }
                    return Ok((cylinder, "cylinder", start));
                }
                _ => {}
            }
        }
        let Some(LocalValue::Path(section)) = locals.get(head) else {
            let mut paths = locals.iter().filter_map(|(name, value)| match value {
                LocalValue::Path(_) => Some(name),
                LocalValue::Mesh | LocalValue::Number(_) => None,
            });
            let message = match (paths.next(), paths.next()) {
                (Some(name), None) => format!("unknown path `{head}`; expected section `{name}`"),
                _ => {
                    format!("expected `box`, `cylinder`, or a defined path; unknown name `{head}`")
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
        globals: &HashMap<&str, GlobalValue>,
        locals: &HashMap<&str, LocalValue>,
        bounds: Option<MeshBounds>,
        meshes: &[MeshDefinition],
    ) -> Result<(), Diagnostic> {
        self.skip_trivia();
        while self.consume('.') {
            let (method, start) = self.operation_method(Some((mesh.kind, name)))?;
            self.punctuation('(')?;
            match method {
                "move" => {
                    let offset = self.move_arguments()?;
                    let translation =
                        std::array::from_fn(|axis| mesh.translation[axis] + offset[axis]);
                    if !mesh.geometry.valid_translation(translation) {
                        if let Geometry::Extrusion(extrusion) = &mesh.geometry
                            && translated_span(0.0, extrusion.length, translation[2])
                        {
                            self.mark_mesh_geometry_failure();
                        }
                        return Err(self.error(start, "move makes the mesh unrepresentable"));
                    }
                    mesh.translation = translation;
                }
                "material" => {
                    let (name, start) = self.identifier()?;
                    let Some(GlobalValue::Material(material)) =
                        globals.get(name).filter(|_| !locals.contains_key(name))
                    else {
                        return Err(self.error(start, format!("unknown material `{name}`")));
                    };
                    mesh.material = *material;
                }
                "color" => {
                    mesh.material.base.color =
                        self.named_color(globals, |name| locals.contains_key(name))?;
                }
                "emission" => mesh.material.base.emission = self.emission()?,
                _ => {
                    return Err(
                        self.error(start, "expected `move`, `material`, `color`, or `emission`")
                    );
                }
            }
            self.punctuation(')')?;
            if let Some(bounds) = &bounds {
                self.record_geometry(
                    start,
                    method,
                    (mesh.kind, name),
                    bounds.mesh(mesh.translation),
                );
            }
            self.record_scene_meshes(meshes, Some(mesh));
            self.skip_trivia();
        }
        Ok(())
    }

    fn mark_mesh_geometry_failure(&mut self) {
        if let Some(trace) = &mut self.geometry_trace {
            trace.failure_path = trace.mesh_path;
        }
    }

    fn move_arguments(&mut self) -> Result<[f32; 3], Diagnostic> {
        let mut offset = [None; 3];
        loop {
            let (name, start) = self.identifier()?;
            let axis = match name {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                _ => return Err(self.error(start, "expected move axis `x`, `y`, or `z`")),
            };
            if offset[axis].is_some() {
                return Err(self.error(start, format!("duplicate move axis `{name}`")));
            }
            self.punctuation('=')?;
            self.skip_trivia();
            offset[axis] = Some(
                self.signed_length(self.offset, "move distance must be representable in meters")?,
            );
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
