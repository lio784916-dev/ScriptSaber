//! 作品の編集・評価を担う画面なしのセッション。
//!
//! [Session] は本文、編集履歴、ステップ、スイング、試射イベントを管理し、
//! 評価した形状と色を [RenderScene] として返す。TOML の保存・復元では
//! 保存済み・編集中・表示中の本文と停止位置を保持する。
//! [catalog] が作例と作品、[adjusted] が調整版、[content] がセイバーの
//! フレーム出力とトレイル再生を扱う。作品の識別には正規化した本文の SHA-256 を使う。
//! ホストとの入出力、表示言語、画面への配置と描画データの変換は呼び出し側が担う。

pub mod adjusted;
pub mod catalog;
pub mod content;
mod editing;
mod geometry;
mod session;
mod view;

pub use geometry::{Steps, millimeters};
pub use session::{
    Edit, EditState, Example, NEW_SOURCE_TEMPLATE, RenderHand, RenderMesh, RenderScene,
    RenderTrail, SceneHalt, SceneOperation, SceneSource, Session, TrailVertex, blade_length,
    builtin_examples, diagnostic_value,
};
pub use view::{
    MIN_TEMPO, Rotation, SWING_HALF_ANGLE_DEG, SaberSide, SaberView, Swing, SwingCycle,
    TempoChange, ViewSettings, valid_tempo,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) const PLAYER_COLORS_SRGB: [[u8; 3]; 2] = [[255, 50, 65], [45, 127, 255]];
