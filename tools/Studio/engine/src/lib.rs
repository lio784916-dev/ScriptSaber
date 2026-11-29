//! ScriptSaber Studio sessions and logical commands, independent of host I/O.

mod editing;
mod geometry;
mod session;
mod view;

pub use geometry::Steps;
pub use session::{
    CommandOutput, Example, RenderHand, RenderMesh, RenderScene, SceneHalt, SceneOperation,
    SceneSource, Session, builtin_examples,
};
pub use view::{Camera, SaberSide, SaberView, ViewSettings};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
