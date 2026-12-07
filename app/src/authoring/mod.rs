//! ScriptSaber Studio sessions and logical commands, independent of host I/O.

mod editing;
mod geometry;
mod session;
mod view;

pub use geometry::Steps;
pub use session::{
    CommandAccess, CommandOutput, Example, RenderHand, RenderMesh, RenderScene, RenderTrail,
    SceneHalt, SceneOperation, SceneSource, Session, TrailVertex, builtin_examples, command_access,
};
pub use view::{Rotation, SaberSide, SaberView, Swing, ViewSettings};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) use session::{
    TrailAppearance, blade_length, build_trail, document_lines, preview_trail_settings,
};
pub(crate) use view::{SWING_HALF_ANGLE_DEG, SwingCycle, TempoChange};
