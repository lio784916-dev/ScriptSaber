use std::collections::HashMap;

use crate::{
    BladeColor, BladeMaterial, Geometry, MAX_MESHES, MAX_VERTICES, MeshDefinition, MeshKind,
    extrusion::{Extrusion, ExtrusionError, Section},
    mesh::{BOX_VERTICES, CYLINDER_VERTICES},
    surface::{MatCap, StaticMaterial},
};

use super::{Diagnostic, Parser, surface::Pattern};

pub(super) enum GlobalValue {
    Material(StaticMaterial),
    Color(BladeColor),
    Pattern(Pattern),
    MatCap(MatCap),
}

enum LocalValue {
    Path(Section),
    Mesh,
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
    ) -> Result<GlobalValue, Diagnostic> {
        self.skip_trivia();
        if self.rest().starts_with('#') {
            return self.color().map(GlobalValue::Color);
        }
        let start = self.offset;
        let constructor = self.take_word();
        self.skip_trivia();
        let is_call = self.rest().starts_with('(');
        self.offset = start;
        match (constructor, is_call) {
            ("material", true) => self.material_chain(globals).map(GlobalValue::Material),
            ("matcap", true) => self.matcap_expression(globals).map(GlobalValue::MatCap),
            _ => self.pattern_expression(globals).map(GlobalValue::Pattern),
        }
    }

    pub(super) fn named_block(
        &mut self,
        kind: MeshKind,
        globals: &HashMap<&str, GlobalValue>,
        budget: &mut MeshBudget,
    ) -> Result<Vec<MeshDefinition>, Diagnostic> {
        let mut locals = HashMap::new();
        let mut meshes = Vec::new();
        loop {
            self.skip_trivia();
            if self.consume('}') {
                return Ok(meshes);
            }
            let start = self.offset;
            match self.take_word() {
                "let" => {
                    let (name, name_start) = self.identifier()?;
                    if locals.contains_key(name) {
                        return Err(self.error(name_start, format!("duplicate name `{name}`")));
                    }
                    self.punctuation('=')?;
                    let (head, value_start) = self.identifier()?;
                    self.skip_trivia();
                    let value = if head == "path2" && self.rest().starts_with('(') {
                        let path = Section::new(self.section_path()?).ok_or_else(|| {
                            self.error(value_start, "path2 must enclose a simple section with nonzero area and representable dimensions")
                        })?;
                        LocalValue::Path(path)
                    } else {
                        let geometry = self.mesh_geometry(head, value_start, &locals, budget)?;
                        let mut mesh =
                            MeshDefinition::new(name, kind, geometry, BladeMaterial::default());
                        self.mesh_operations(&mut mesh, globals, &locals)?;
                        meshes.push(mesh);
                        LocalValue::Mesh
                    };
                    locals.insert(name, value);
                }
                "delete" => {
                    let (name, start) = self.identifier()?;
                    let Some(LocalValue::Mesh) = locals.remove(name) else {
                        return Err(self.error(start, format!("unknown mesh `{name}`")));
                    };
                    let index = meshes
                        .iter()
                        .position(|mesh| mesh.name() == name)
                        .expect("active mesh binding refers to a live mesh");
                    budget.release(meshes.remove(index));
                }
                _ => return Err(self.error(start, "expected `let`, `delete`, or `}`")),
            }
        }
    }

    fn mesh_geometry(
        &mut self,
        head: &str,
        start: usize,
        locals: &HashMap<&str, LocalValue>,
        budget: &mut MeshBudget,
    ) -> Result<Geometry, Diagnostic> {
        if self.rest().starts_with('(') {
            match head {
                "box" => {
                    self.reserve_mesh(budget, start, BOX_VERTICES)?;
                    self.punctuation('(')?;
                    let x = self.length('X')?;
                    self.punctuation(',')?;
                    let y = self.length('Y')?;
                    self.punctuation(',')?;
                    let z = self.dimension('Z', true)?;
                    self.punctuation(')')?;
                    return Ok(Geometry::Box([x, y, z]));
                }
                "cylinder" => {
                    self.reserve_mesh(budget, start, CYLINDER_VERTICES)?;
                    self.punctuation('(')?;
                    let radius = self.dimension('R', false)?;
                    self.punctuation(',')?;
                    let length = self.dimension('Z', true)?;
                    self.punctuation(')')?;
                    let cylinder = Geometry::Cylinder { radius, length };
                    if !cylinder.valid_translation([0.0; 3]) {
                        return Err(self.error(
                            start,
                            "cylinder dimensions must produce a representable mesh",
                        ));
                    }
                    return Ok(cylinder);
                }
                _ => {}
            }
        }
        let Some(LocalValue::Path(section)) = locals.get(head) else {
            let mut paths = locals.iter().filter_map(|(name, value)| match value {
                LocalValue::Path(_) => Some(name),
                LocalValue::Mesh => None,
            });
            let message = match (paths.next(), paths.next()) {
                (Some(name), None) => format!("unknown path `{head}`; expected section `{name}`"),
                _ => {
                    format!("expected `box`, `cylinder`, or a defined path; unknown name `{head}`")
                }
            };
            return Err(self.error(start, message));
        };
        self.reserve_mesh(budget, start, section.vertex_count())?;
        self.punctuation('.')?;
        self.word("extrude")?;
        self.extrusion(section).map(Geometry::Extrusion)
    }

    pub(super) fn reserve_mesh(
        &self,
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
            ExtrusionError::CollapsedTip => self.error(
                scale_start,
                "endScale makes the tip section unrepresentable",
            ),
        })
    }

    fn mesh_operations(
        &mut self,
        mesh: &mut MeshDefinition,
        globals: &HashMap<&str, GlobalValue>,
        locals: &HashMap<&str, LocalValue>,
    ) -> Result<(), Diagnostic> {
        self.skip_trivia();
        while self.consume('.') {
            let (method, start) = self.identifier()?;
            self.punctuation('(')?;
            match method {
                "move" => {
                    let offset = self.move_arguments()?;
                    let translation =
                        std::array::from_fn(|axis| mesh.translation[axis] + offset[axis]);
                    if !mesh.geometry.valid_translation(translation) {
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
                "emission" => mesh.material.base.emission = self.emission(')')?,
                _ => {
                    return Err(
                        self.error(start, "expected `move`, `material`, `color`, or `emission`")
                    );
                }
            }
            self.punctuation(')')?;
            self.skip_trivia();
        }
        Ok(())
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
