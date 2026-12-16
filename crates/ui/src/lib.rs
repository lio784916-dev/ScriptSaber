//! 画面とホストから独立した 2D UI キット。
//!
//! - [engine] はノードを配置し、スロット矩形・スクロール情報・ヒットした操作を返す。
//!   利用側がスロットと操作の型、操作ごとのポインター状態を渡す。
//! - [painter] は論理ピクセル座標の描画を頂点・インデックス・クリップ付きバッチに変換する。
//!   バッチの描画順とアトラスページ番号を保ったままホストへ渡す。
//! - [font] と [theme] はオンデマンドの SDF アトラス、同梱フォント、既定の外観を提供する。
//! - [editor] は単行・複数行の編集、折り返しと IME の表示を扱う。
//!   カーソルや選択の位置には UTF-8 のバイト境界を使う。
//!
//! GUI、GPU、OS の I/O および ScriptSaber の他クレートに依存しない。

pub mod editor;
pub mod engine;
pub mod font;
pub mod painter;
pub mod popover;
pub mod theme;

/// Viewport dimensions in host pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
    pub dpi_scale: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            width: 960.0,
            height: 600.0,
            dpi_scale: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Enter,
    Escape,
    Copy,
    Paste,
    Up,
    Down,
    SelectAll,
    Undo,
    Redo,
    Complete,
    Tab,
    Cut,
    EditValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

#[derive(Clone, Copy, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
}
