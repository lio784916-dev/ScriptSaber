pub const FONT_BYTES: &[u8] = include_bytes!("../../assets/NotoSansMonoCJKjp-Regular.otf");

use super::painter::rgba;

/// UI 全体の配色、形状、文字サイズ。色は `rgba(0xRRGGBB)` で指定する。
pub const THEME: Theme = Theme {
    palette: Palette {
        bg: rgba(0x101720),
        panel: rgba(0x1c2632),
        field: rgba(0x0c1219),
        preview_bg: rgba(0x3a3f46),
        preview_grid: rgba(0x4a5058),
        preview_grid_mark: rgba(0x929ca8),
        button: rgba(0x34465b),
        hover: rgba(0x465e75),
        active: rgba(0x36688a),
        pressed: rgba(0x253648),
        accent: rgba(0x8dd2fa),
        text: rgba(0xf1f6fb),
        muted: rgba(0xb5c5d4),
        error: rgba(0xf3ad95),
        tooltip_bg: rgba(0x172838),
        panel_border: rgba(0x385169),
        button_border: rgba(0x56718b),
        active_border: rgba(0x8dd2fa),
        divider: rgba(0x394e62),
        tab_surface: rgba(0x233142),
        tab_inactive: rgba(0x141d28),
        tab_inactive_border: rgba(0x2a3c4e),
        segment_track: rgba(0x0c1219),
        group_bg: rgba(0x16202b),
        group_border: rgba(0x30455a),
        toggle_off: rgba(0x465e75),
        toggle_on: rgba(0x65b9e8),
        knob: rgba(0xf1f6fb),
        caret_row: rgba(0x192a36),
        section_partial: rgba(0xf2c173),
        section_locked: rgba(0x677786),
        syntax_keyword: rgba(0x8dd2fa),
        syntax_number: rgba(0xf1c698),
        syntax_color: rgba(0xf2a2c5),
        syntax_string: rgba(0xa7debd),
        syntax_comment: rgba(0x9baebf),
        syntax_call: rgba(0xc5b7f7),
    },
    slant: Slant {
        ui: 0.12,
        editor: 0.0,
    },
    radius: Radius {
        panel: 8.0,
        button: 6.0,
        small: 4.0,
        pill: 999.0,
    },
    border: Border {
        panel: 1.0,
        button: 1.0,
        active: 1.5,
    },
    space: Space {
        xs: 4.0,
        sm: 6.0,
        md: 10.0,
        lg: 14.0,
    },
    text: TextSizes {
        title: 16.5,
        body: 22.5,
        control: 15.5,
        subtitle: 16.5,
        small: 13.5,
        code: 16.0,
    },
};

pub struct Theme {
    pub palette: Palette,
    pub slant: Slant,
    pub radius: Radius,
    pub border: Border,
    pub space: Space,
    pub text: TextSizes,
}

/// 背景、操作状態、エディターのトークンに対応する色。
pub struct Palette {
    pub bg: u32,
    pub panel: u32,
    pub field: u32,
    pub preview_bg: u32,
    pub preview_grid: u32,
    pub preview_grid_mark: u32,
    pub button: u32,
    pub hover: u32,
    pub active: u32,
    pub pressed: u32,
    pub accent: u32,
    pub text: u32,
    pub muted: u32,
    pub error: u32,
    pub tooltip_bg: u32,
    pub panel_border: u32,
    pub button_border: u32,
    pub active_border: u32,
    pub divider: u32,
    pub tab_surface: u32,
    pub tab_inactive: u32,
    pub tab_inactive_border: u32,
    pub segment_track: u32,
    pub group_bg: u32,
    pub group_border: u32,
    pub toggle_off: u32,
    pub toggle_on: u32,
    pub knob: u32,
    pub caret_row: u32,
    pub section_partial: u32,
    pub section_locked: u32,
    pub syntax_keyword: u32,
    pub syntax_number: u32,
    pub syntax_color: u32,
    pub syntax_string: u32,
    pub syntax_comment: u32,
    pub syntax_call: u32,
}

/// 垂直方向 1 px に対する水平方向のずれ。0.12 は約 7 度。
pub struct Slant {
    pub ui: f32,
    pub editor: f32,
}

/// 角丸半径（px）。pill は短辺の半分に丸められる。
pub struct Radius {
    pub panel: f32,
    pub button: f32,
    pub small: f32,
    pub pill: f32,
}

/// 通常時と選択時の枠線幅（px）。
pub struct Border {
    pub panel: f32,
    pub button: f32,
    pub active: f32,
}

/// ビューで共用する余白と間隔（px）。
pub struct Space {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
}

/// 文字サイズ（px）。バーのボタンとタブは共に control を使う。
pub struct TextSizes {
    pub title: f32,
    pub body: f32,
    pub control: f32,
    pub subtitle: f32,
    pub small: f32,
    pub code: f32,
}

/// ボタンの用途。ビューではここから役割を選ぶ。
#[derive(Clone, Copy)]
pub(crate) enum ButtonStyle {
    Primary,
    Secondary,
    Ghost,
    Toggle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonState {
    Normal,
    Hover,
    Pressed,
    Active,
    Disabled,
}

pub(crate) struct ButtonColors {
    pub fill: u32,
    pub border: u32,
    pub text: u32,
    pub border_width: f32,
}

impl ButtonStyle {
    /// 用途とポインター状態を塗り、枠、文字色に対応づける。
    pub(crate) fn colors(self, state: ButtonState) -> ButtonColors {
        use ButtonState::*;
        let p = &THEME.palette;
        let (fill, border, text) = match state {
            Disabled => (p.field, p.divider, p.muted),
            Pressed => (p.pressed, p.active_border, p.text),
            Active => (p.active, p.active_border, p.text),
            Hover => (p.hover, p.button_border, p.text),
            Normal => match self {
                Self::Primary => (p.active, p.active_border, p.text),
                Self::Secondary => (p.button, p.button_border, p.text),
                Self::Ghost => (p.panel, p.divider, p.text),
                Self::Toggle => (p.button, p.button_border, p.text),
            },
        };
        ButtonColors {
            fill,
            border,
            text,
            border_width: if state == Active {
                THEME.border.active
            } else {
                THEME.border.button
            },
        }
    }
}
