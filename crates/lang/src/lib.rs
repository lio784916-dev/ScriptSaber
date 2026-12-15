//! ScriptSaber DSL の構文解析、静的評価、フレームプログラムのコンパイル。
//!
//! [`open`] と [`open_with_parameters`] は完全な定義を検証する。
//! [`geometry_steps()`]、[`geometry_scene()`]、[`evaluate_geometry`] は同じ静的評価の途中経過を公開する。
//! [`editor`] は文書解析が共有する字句走査・構文照会を提供する。
//!
//! # 不変条件
//!
//! - 成功した定義は入力から独立している。診断・形状ステップの範囲は元の
//!   UTF-8 入力のバイト位置であり、BOM も含む。
//! - 形状の部分評価は成功した先行ステップを保持する。フレームプログラムは
//!   実行時と同じデコーダーで検証してから定義に格納する。
//! - ワークスペース外のクレートに依存せず、入力上限は ABI と共有する。

mod event_history;
mod lexical;
mod metadata;
mod syntax;

pub use syntax::{
    CoordinateProvenance, CoordinateReference, Diagnostic, EditableCoordinate, GeometryChange,
    GeometryHalt, GeometryOperation, GeometryScene, GeometryStep, MaterialReference,
    PartialGeometry, SceneFrameProgram, SceneHandle, SceneMaterial, SceneMesh, SceneSection,
    SectionPlane, TextureReference, evaluate_geometry, geometry_scene, geometry_steps, open,
    open_with_parameters,
};

/// ワークスペース内の編集解析が共有する字句走査と構文照会。
pub mod editor {
    pub use crate::event_history::EventHistory;
    pub use crate::lexical::{Token, TokenKind, token_span, tokens};
    pub use crate::metadata::{JsonError, object_prefix};
    pub use crate::syntax::{
        ParameterAdjustment, adjusted_parameter_values, check_gradient_position, decimal_at_most,
        parameter_at, recover_adjustment_entry, subdivision_error, without_trivia,
    };
}
