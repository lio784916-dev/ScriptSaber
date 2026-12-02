//! ScriptSaber Studio sessions and logical commands, independent of host I/O.

mod editing;
mod geometry;
mod session;
mod view;

pub use geometry::Steps;
pub use session::{
    CommandOutput, Example, RenderHand, RenderMesh, RenderScene, RenderTrail, SceneHalt,
    SceneOperation, SceneSource, Session, TrailPoints, builtin_examples,
};
pub use view::{Camera, Rotation, SaberSide, SaberView, Swing, ViewSettings};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
