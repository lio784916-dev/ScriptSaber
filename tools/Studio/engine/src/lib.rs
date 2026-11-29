//! ScriptSaber Studio sessions and logical commands, independent of host I/O.

mod editing;
mod geometry;
mod session;

pub use geometry::Steps;
pub use session::{CommandOutput, Session};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
