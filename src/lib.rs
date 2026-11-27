//! Unity-independent ScriptSaber parsing and static mesh generation.
//!
//! Static definitions contain named blade and grip meshes with individual
//! materials. Lengths use `mm`, `cm`, or `m`. Whitespace and `//` comments
//! separate tokens.
//!
//! Pass the source bytes to [`open`], then use [`build_mesh`] for each entry
//! in [`SaberDefinition::meshes`]. [`build`] and [`build_handle`] select the
//! first blade and grip mesh, respectively. The caller owns the data.

mod extrusion;
mod frame;
mod mesh;
mod native;
mod surface;
mod syntax;

pub use mesh::{Mesh, build, build_handle, build_mesh};
pub use syntax::{Diagnostic, open};

const MAX_EMISSION: u32 = 8;
const MAX_MESHES: usize = 32;
const MAX_VERTICES: usize = 20_000;

/// A validated definition returned by [`open`].
#[derive(Debug, PartialEq)]
pub struct SaberDefinition {
    meshes: Vec<MeshDefinition>,
    frame: Option<frame::FrameProgram>,
}

/// A validated named mesh in the blade or grip block.
#[derive(Debug, PartialEq)]
pub struct MeshDefinition {
    name: String,
    kind: MeshKind,
    geometry: Geometry,
    material: surface::StaticMaterial,
    translation: [f32; 3],
}

impl MeshDefinition {
    fn new(name: &str, kind: MeshKind, geometry: Geometry, material: BladeMaterial) -> Self {
        Self {
            name: name.into(),
            kind,
            geometry,
            material: material.into(),
            translation: [0.0; 3],
        }
    }

    /// The name declared in the enclosing block.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The block containing this mesh.
    pub fn kind(&self) -> MeshKind {
        self.kind
    }

    /// The render material after all source-ordered updates.
    pub fn material(&self) -> BladeMaterial {
        self.material.base
    }
}

/// The block containing a visible mesh.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeshKind {
    Blade = 0,
    Grip = 1,
}

#[derive(Debug, PartialEq)]
enum Geometry {
    LegacyBox([f32; 3]),
    Box([f32; 3]),
    Cylinder { radius: f32, length: f32 },
    Extrusion(extrusion::Extrusion),
}

impl SaberDefinition {
    /// Returns surviving meshes in the order in which the source created them.
    pub fn meshes(&self) -> &[MeshDefinition] {
        &self.meshes
    }

    fn first(&self, kind: MeshKind) -> Option<&MeshDefinition> {
        self.meshes.iter().find(|mesh| mesh.kind == kind)
    }

    fn primary_blade(&self) -> &MeshDefinition {
        self.first(MeshKind::Blade)
            .expect("validated definitions have a blade mesh")
    }

    /// Returns the material of the first blade mesh.
    pub fn material(&self) -> BladeMaterial {
        self.primary_blade().material()
    }

    /// Returns the material of the first grip mesh if present.
    pub fn handle_material(&self) -> Option<BladeMaterial> {
        self.first(MeshKind::Grip).map(MeshDefinition::material)
    }
}

/// The source of a part's opaque color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BladeColor {
    #[default]
    PlayerColor,
    FixedSrgb([u8; 3]),
}

/// The appearance settings for the same part on both hands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BladeMaterial {
    pub color: BladeColor,
    /// The constant emission multiplier, from 0 through 8. The default is 1.
    pub emission: f32,
}

impl Default for BladeMaterial {
    fn default() -> Self {
        Self {
            color: BladeColor::PlayerColor,
            emission: 1.0,
        }
    }
}

fn valid_dimension(meters: f32, centered: bool) -> bool {
    meters.is_finite() && meters > 0.0 && (!centered || meters / 2.0 > 0.0)
}
