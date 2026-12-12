//! Unity に依存しない ScriptSaber の構文解析、静的評価、フレーム評価。
//!
//! Static definitions contain named blade and grip meshes with individual
//! materials, plus trail definitions. Lengths use `mm`, `cm`, or `m`.
//! Whitespace and `//` comments separate tokens.
//!
//! ソースは [`open`] で読み込み、各メッシュの生成には
//! [`scriptsaber_geometry::build_mesh`] を用いる。
//! Read each mesh's resolved material through [`scriptsaber_model::MeshDefinition::material`].
//! Read the surviving trails through [`scriptsaber_model::SaberDefinition::trails`].
//! Use [`FrameProgramExt`] to evaluate color updates for one hand.
//! Use [`scriptsaber_model::SaberDefinition::metadata_json`] to read the original JSON object.

pub mod analysis;
mod frame;
mod frame_events;
mod metadata;
mod syntax;

pub use frame::FrameProgramExt;
pub use frame_events::{FrameHistory, SongEventHistory};
pub use syntax::{
    CoordinateProvenance, CoordinateReference, Diagnostic, EditableCoordinate, GeometryChange,
    GeometryHalt, GeometryOperation, GeometryScene, GeometryStep, MaterialReference,
    PartialGeometry, SceneFrameProgram, SceneHandle, SceneMaterial, SceneMesh, SceneSection,
    SectionPlane, TextureReference, evaluate_geometry, geometry_scene, geometry_steps, open,
    open_with_parameters,
};
