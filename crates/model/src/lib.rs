//! ScriptSaber の処理系とアプリが共有するデータ契約。
//!
//! セイバーの定義、丸め前後のメッシュ、材質、トレイル、`.onFrame` の
//! コンパイル済みプログラムと入出力を公開する。`catalog` は DSL の型・次元、
//! 構築子・演算子・引数とその範囲を共有する。依存は Rust 標準ライブラリのみ。
//!
//! # 不変条件
//!
//! - 定義を組み立てる側が DSL の制約を検証する。確定した定義には刃があり、
//!   メッシュとトレイルは生成順、パラメーターと解決済みの値は宣言順で対応する。
//!   長さはメートル、時間は秒、速度はメートル毎秒で保持する。
//! - メッシュの位置・法線・UV は頂点ごとに対応し、インデックスは頂点配列を
//!   参照する。固定色は sRGB。トレイルのグラデーションは新しい断面を 0、
//!   古い断面を 1 とし、範囲内の停止点を位置順で保持する。
//! - フレームプログラムのバイトコードとその集計値はコンパイラが検証済みで
//!   あることを前提とする。更新対象の番号は定義内の各配列を参照する。
//!   イベント配列は `FrameEvent::KINDS` 順で、未発生は経過時間が正の無限大、
//!   回数が 0。C ABI と共有する入力型のサイズとフィールド位置は固定する。

pub mod catalog;
mod definition;
mod frame;
#[doc(hidden)]
pub mod frame_bytecode;
mod surface;

pub use catalog::{Binary, Dimension, ValueType};
pub use definition::{
    BladeColor, EvaluatedMesh, GradientStop, Mesh, MeshDefinition, MeshKind, MeshSource,
    ParameterDefinition, SaberAdjustments, SaberDefinition, TrailBlend, TrailColor,
    TrailDefinition, TrailKind, TrailSample,
};
pub use frame::{
    FRAME_EVENT_COMBO, FRAME_INPUT_EVENTS, FRAME_INPUT_SPEED, FrameContext, FrameEvaluationError,
    FrameEvent, FrameEventState, FrameGradient, FrameHand, FrameNotification, FramePaint,
    FramePart, FrameProgram, FrameTarget, FrameUpdate,
};
pub use surface::{
    ColorTexture, MeshMaterial, Noise, NormalMap, Stripes, TextureAxis, TextureValue,
};

/// Maximum UTF-8 source size in bytes, including a leading BOM.
pub const MAX_SOURCE_BYTES: usize = 65_536;

pub const MAX_EMISSION: u32 = 8;
pub const MAX_MESHES: usize = 32;
pub const MAX_TRAILS: usize = 32;
pub const MAX_GRADIENT_STOPS: usize = 4;
/// Maximum live mesh vertices per hand.
pub const MAX_VERTICES: usize = 20_000;
pub const MAX_STRIPE_REPEAT: u32 = 256;
pub const MAX_SECTION_POINTS: usize = 512;
pub const MAX_FRAME_STEPS: usize = 128;
pub const MAX_FRAME_DEPTH: usize = 16;

pub fn valid_dimension(meters: f32, centered: bool) -> bool {
    meters.is_finite() && meters > 0.0 && (!centered || meters / 2.0 > 0.0)
}
