//! ScriptSaber の C ABI v1 の単一ソース。
//!
//! ホストと共有する `repr(C)` 型、数値、公開関数のシグネチャを定義する。
//! Rust のレイアウトから C・C#・JavaScript の宣言を生成するための
//! メタデータは [`bindings`] にある。関数本体と入力検証は FFI 側が担う。
//!
//! ABI を通る構造体は所有権を持たない固定幅データで構成する。
//! ホストが入力するコードは整数で受け取り、値の妥当性は境界で確認する。
//! 既存の v1 の名前、値、フィールド順、サイズはバイナリ契約である。

#![no_std]

#[macro_use]
mod macros;
pub mod bindings;
mod functions;
mod structs;
mod values;

pub use structs::*;
pub use values::*;
