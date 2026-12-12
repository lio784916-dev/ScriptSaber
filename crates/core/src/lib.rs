//! Unity-independent ScriptSaber parsing, mesh generation, and frame evaluation.
//!
//! Static definitions contain named blade and grip meshes with individual
//! materials, plus trail definitions. Lengths use `mm`, `cm`, or `m`.
//! Whitespace and `//` comments separate tokens.
//!
//! Pass the source bytes to [`open`], then use [`build_mesh`] for each entry
//! in [`scriptsaber_model::SaberDefinition::meshes`]. [`build`] and [`build_handle`] select the
//! first blade and grip mesh, respectively. The caller owns the data.
//! Read each mesh's resolved material through [`scriptsaber_model::MeshDefinition::material`].
//! Read the surviving trails through [`scriptsaber_model::SaberDefinition::trails`].
//! Use [`FrameProgramExt`] to evaluate color updates for one hand.
//! Use [`scriptsaber_model::SaberDefinition::metadata_json`] to read the original JSON object.

pub mod analysis;
mod extrusion;
mod frame;
mod frame_events;
mod lathe;
mod mesh;
mod metadata;
mod syntax;
pub mod trail;

pub use frame::FrameProgramExt;
pub use frame_events::{FrameHistory, SongEventHistory};
pub use mesh::{build, build_handle, build_mesh, build_sphere, mirror_x};
pub use syntax::{
    CoordinateProvenance, CoordinateReference, Diagnostic, EditableCoordinate, GeometryChange,
    GeometryHalt, GeometryOperation, GeometryScene, GeometryStep, MaterialReference,
    PartialGeometry, SceneFrameProgram, SceneHandle, SceneMaterial, SceneMesh, SceneSection,
    SectionPlane, TextureReference, evaluate_geometry, geometry_scene, geometry_steps, open,
    open_with_parameters,
};
