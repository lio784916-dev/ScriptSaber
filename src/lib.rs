//! Unity-independent ScriptSaber parsing, mesh generation, and frame evaluation.
//!
//! Static definitions contain named blade and grip meshes with individual
//! materials. Lengths use `mm`, `cm`, or `m`. Whitespace and `//` comments
//! separate tokens.
//!
//! Pass the source bytes to [`open`], then use [`build_mesh`] for each entry
//! in [`SaberDefinition::meshes`]. [`build`] and [`build_handle`] select the
//! first blade and grip mesh, respectively. The caller owns the data.
//! Read each mesh's surface effects through [`MeshDefinition::surface`].
//! Use [`SaberDefinition::frame_program`] to evaluate color updates for one hand.

pub mod analysis;
mod extrusion;
mod frame;
mod mesh;
#[cfg(not(target_family = "wasm"))]
mod native;
mod surface;
mod syntax;

pub use analysis::Dimension;
pub use frame::{FrameColor, FrameEvaluationError, FrameProgram};
pub use mesh::{Mesh, build, build_handle, build_mesh};
pub use surface::{
    ColorTexture, MatCap, MatCapLight, Noise, NormalMap, Stripes, Surface, TextureAxis,
};
pub use syntax::{
    CoordinateProvenance, CoordinateReference, Diagnostic, EditableCoordinate, GeometryChange,
    GeometryHalt, GeometryOperation, GeometryScene, GeometryStep, PartialGeometry,
    SceneFrameProgram, SceneHandle, SceneMesh, SceneSection, evaluate_geometry, geometry_scene,
    geometry_steps, open,
};

const MAX_EMISSION: u32 = 8;
const MAX_MESHES: usize = 32;
const MAX_VERTICES: usize = 20_000;

/// A validated definition returned by [`open`].
#[derive(Debug, PartialEq)]
pub struct SaberDefinition {
    meshes: Vec<MeshDefinition>,
    frame: Option<FrameProgram>,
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

    /// Returns the evaluated surface settings after all source-ordered updates.
    /// Returns `None` for a mesh with no texture, normal map, or MatCap.
    /// The base color and emission are available through [`Self::material`].
    pub fn surface(&self) -> Option<&Surface> {
        let surface = &self.material.surface;
        (!surface.is_empty()).then_some(surface)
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

    /// Returns the reusable frame program if `on frame` writes any mesh colors.
    pub fn frame_program(&self) -> Option<&FrameProgram> {
        self.frame.as_ref()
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
