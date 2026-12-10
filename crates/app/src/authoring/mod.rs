//! ScriptSaber Studio sessions, independent of host I/O.

mod editing;
mod geometry;
mod session;
mod view;

pub use geometry::Steps;
pub use session::{
    Example, RenderHand, RenderMesh, RenderScene, RenderTrail, SceneHalt, SceneOperation,
    SceneSource, Session, TrailVertex, builtin_examples,
};
pub use view::{Rotation, SaberSide, SaberView, Swing, TempoChange, ViewSettings};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) use geometry::millimeters;
pub(crate) use session::{
    NEW_SOURCE_TEMPLATE, TrailAppearance, blade_length, build_trail, diagnostic_value,
    document_lines, preview_trail_settings,
};
pub(crate) use view::{MIN_TEMPO, SWING_HALF_ANGLE_DEG, SwingCycle, valid_tempo};

pub(crate) const PLAYER_COLORS_SRGB: [[u8; 3]; 2] = [[255, 50, 65], [45, 127, 255]];
