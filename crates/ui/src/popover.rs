//! Inline value editor. The owner validates candidates and controls the transaction.
use crate::{
    Key,
    editor::Editor,
    font::Atlas,
    painter::{Painter, Rect},
    theme::THEME,
};

#[derive(Clone, Copy)]
pub enum Kind {
    Number { unit: &'static str, integer: bool },
    Color([u8; 3]),
    Bool,
    Choices(&'static [&'static str]),
}

#[derive(Debug, PartialEq)]
pub enum Action {
    None,
    Preview(String),
    Commit,
    Cancel,
}

enum Drag {
    Number {
        start: f32,
        base: f64,
        original: String,
        direct: bool,
        moved: bool,
    },
    Hue,
    SaturationValue,
}

pub struct Popover {
    kind: Kind,
    anchor: [f32; 2],
    field: Editor,
    initial: String,
    original_rgb: Option<[u8; 3]>,
    hsv: [f32; 3],
    selected: bool,
    drag: Option<Drag>,
    pub valid: bool,
}

fn part(rect: Rect, index: usize, count: usize) -> Rect {
    let w = rect.width() / count as f32;
    let x = rect.left() + w * index as f32;
    Rect::new(x + 1., rect.top(), x + w - 1., rect.bottom())
}

impl Popover {
    pub fn new(kind: Kind, original: &str, anchor: [f32; 2], direct: bool) -> Self {
        let mut field = Editor::default();
        let text = match kind {
            Kind::Number { unit, .. } => original.strip_suffix(unit).unwrap_or(original),
            _ => original,
        };
        field.replace(text.to_owned());
        let mut result = Self {
            kind,
            anchor,
            initial: text.to_owned(),
            original_rgb: if let Kind::Color(rgb) = kind {
                Some(rgb)
            } else {
                None
            },
            hsv: match kind {
                Kind::Color(rgb) => to_hsv(rgb),
                _ => [0.; 3],
            },
            field,
            selected: true,
            drag: None,
            valid: true,
        };
        if direct {
            result.scrub(anchor[0], true);
        }
        result
    }

    fn scrub(&mut self, start: f32, direct: bool) {
        if matches!(self.kind, Kind::Number { .. })
            && let Ok(base) = self.field.text.replace(char::is_whitespace, "").parse()
        {
            self.drag = Some(Drag::Number {
                start,
                base,
                original: self.field.text.clone(),
                direct,
                moved: false,
            });
        }
    }

    pub fn captured(&self) -> bool {
        self.drag.is_some()
    }

    fn bounds(&self, code: Rect) -> Rect {
        let w = code.width().min(244.);
        let h = match self.kind {
            Kind::Color(_) => 122.,
            Kind::Number { .. } => 96.,
            _ => 66.,
        };
        let x = self.anchor[0].min(code.right() - w).max(code.left());
        let below = self.anchor[1] + 15.;
        let y = if below + h <= code.bottom() {
            below
        } else {
            (self.anchor[1] - 15. - h).max(code.top())
        };
        Rect::new(x, y, x + w, y + h)
    }

    fn row(&self, code: Rect, index: usize) -> Rect {
        let b = self.bounds(code).inset(5.);
        let top = b.top() + index as f32 * 30.;
        Rect::new(
            b.left(),
            top,
            b.right(),
            if index == 1 {
                b.bottom() - 30.
            } else {
                top + 26.
            },
        )
    }

    fn footer_count(&self) -> usize {
        if matches!(self.kind, Kind::Number { .. } | Kind::Color(_)) {
            3
        } else {
            2
        }
    }

    fn footer(&self, code: Rect) -> Rect {
        let b = self.bounds(code).inset(5.);
        Rect::new(b.left(), b.bottom() - 26., b.right(), b.bottom())
    }

    fn field_rect(&self, code: Rect) -> Rect {
        let r = self.row(code, 0);
        Rect::new(r.left(), r.top(), r.right() - 42., r.bottom())
    }

    fn candidate(&mut self) -> Action {
        let text = &self.field.text;
        self.valid = false;
        let value = match self.kind {
            Kind::Number { unit, integer } => {
                let Ok(n) = text.parse::<f64>() else {
                    return Action::None;
                };
                if !n.is_finite()
                    || text.contains(['e', 'E'])
                    || text.ends_with('.')
                    || text.trim_start_matches(['+', '-']).starts_with('.')
                    || (integer && n.fract() != 0.)
                {
                    return Action::None;
                }
                format!("{text}{unit}")
            }
            Kind::Color(ref mut rgb) => {
                let hex = text.strip_prefix('#').unwrap_or(text);
                if hex.len() != 6 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return Action::None;
                }
                let [_, r, g, b] = u32::from_str_radix(hex, 16).unwrap().to_be_bytes();
                *rgb = [r, g, b];
                if self.drag.is_none() {
                    self.hsv = to_hsv(*rgb);
                }
                format!("#{hex}")
            }
            _ => text.clone(),
        };
        Action::Preview(value)
    }

    pub fn text(&mut self, text: &str) -> Action {
        if text.is_empty() || !matches!(self.kind, Kind::Number { .. } | Kind::Color(_)) {
            return Action::None;
        }
        if self.selected {
            self.field.replace(String::new());
            self.selected = false;
        }
        self.field.insert(text);
        self.candidate()
    }

    pub fn key(&mut self, key: Key) -> Action {
        match key {
            Key::Escape => return Action::Cancel,
            Key::Enter if self.valid => return Action::Commit,
            _ if !matches!(self.kind, Kind::Number { .. } | Kind::Color(_)) => return Action::None,
            Key::SelectAll => {
                self.selected = true;
                return Action::None;
            }
            Key::Backspace | Key::Delete => {
                if self.selected {
                    self.field.replace(String::new());
                } else if key == Key::Backspace {
                    self.field.backspace()
                } else {
                    self.field.delete()
                }
                self.selected = false;
                return self.candidate();
            }
            Key::Left => self.field.caret = self.field.previous(),
            Key::Right => self.field.caret = self.field.next(),
            Key::Home => self.field.caret = 0,
            Key::End => self.field.caret = self.field.text.len(),
            _ => return Action::None,
        }
        self.selected = false;
        Action::None
    }

    pub fn press(&mut self, code: Rect, point: [f32; 2], atlas: &Atlas) -> Option<Action> {
        if !self.bounds(code).contains(point) {
            return None;
        }
        let row = self.row(code, 0);
        let footer = self.footer(code);
        let count = self.footer_count();
        if count == 3 && part(footer, 1, count).contains(point) {
            self.field.replace(self.initial.clone());
            self.selected = true;
            return Some(self.candidate());
        }
        if part(footer, 0, count).contains(point) && self.valid {
            return Some(Action::Commit);
        }
        if part(footer, count - 1, count).contains(point) {
            return Some(Action::Cancel);
        }
        let middle = self.row(code, 1);
        match self.kind {
            Kind::Bool if row.contains(point) => {
                self.field.replace((self.field.text != "true").to_string());
                return Some(self.candidate());
            }
            Kind::Choices(options) => {
                for (i, option) in options.iter().enumerate() {
                    if part(row, i, options.len()).contains(point) {
                        self.field.replace((*option).into());
                        return Some(self.candidate());
                    }
                }
            }
            Kind::Number { .. } if middle.contains(point) => self.scrub(point[0], false),
            Kind::Color(_) if middle.contains(point) => {
                self.drag = Some(if point[0] >= middle.right() - 24. {
                    Drag::Hue
                } else {
                    Drag::SaturationValue
                });
                return Some(self.motion(code, point, false));
            }
            Kind::Number { .. } | Kind::Color(_) if self.field_rect(code).contains(point) => {
                self.selected = false;
                self.field
                    .focus_pointer(self.field_rect(code), point[0], true, atlas);
            }
            _ => {}
        }
        Some(Action::None)
    }

    pub fn motion(&mut self, code: Rect, [x, y]: [f32; 2], fine: bool) -> Action {
        let middle = self.row(code, 1);
        let text = match (&mut self.drag, self.kind) {
            (Some(drag @ (Drag::Hue | Drag::SaturationValue)), Kind::Color(_)) => {
                let vertical = ((y - middle.top()) / middle.height()).clamp(0., 1.);
                if matches!(drag, Drag::Hue) {
                    self.hsv[0] = vertical;
                } else {
                    self.hsv[1] =
                        ((x - middle.left()) / (middle.width() - 28.).max(1.)).clamp(0., 1.);
                    self.hsv[2] = 1. - vertical;
                }
                let [r, g, b] = to_rgb(self.hsv);
                format!("#{r:02X}{g:02X}{b:02X}")
            }
            (
                Some(Drag::Number {
                    start,
                    base,
                    moved,
                    original,
                    ..
                }),
                Kind::Number { integer, .. },
            ) => {
                let delta = x - *start;
                if !*moved && delta.abs() < 4. {
                    return Action::None;
                }
                *moved = true;
                let step = if integer {
                    1.
                } else {
                    10f64.powf(base.abs().max(0.01).log10().floor() - 1.)
                };
                let value = *base + (delta as f64 / if fine { 80. } else { 8. }) * step;
                if delta == 0. || (integer && value.round() == *base) {
                    original.clone()
                } else if integer {
                    value.round().to_string()
                } else {
                    let digits = (3. - step.log10()).clamp(1., 15.) as usize;
                    format!("{value:.digits$}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                }
            }
            _ => return Action::None,
        };
        if text == self.field.text {
            return Action::None;
        }
        self.field.replace(text);
        self.selected = true;
        self.candidate()
    }

    pub fn release(&mut self) -> Action {
        if matches!(
            self.drag.take(),
            Some(Drag::Number {
                direct: true,
                moved: true,
                ..
            })
        ) {
            if self.valid {
                Action::Commit
            } else {
                Action::Cancel
            }
        } else {
            Action::None
        }
    }

    pub fn draw(&self, p: &mut Painter<'_>, code: Rect, en: bool) {
        let palette = THEME.palette;
        let b = self.bounds(code);
        let clip = p.clip;
        p.clip = clip.intersect(b);
        p.fill(
            b,
            if self.valid {
                palette.accent
            } else {
                palette.error
            },
        );
        p.fill(b.inset(1.), palette.panel);
        let button = |p: &mut Painter<'_>, r: Rect, label: &str, active: bool| {
            p.fill(
                r,
                if active {
                    palette.active
                } else {
                    palette.button
                },
            );
            p.label(label, r, 6., THEME.text.small, palette.text);
        };
        let row = self.row(code, 0);
        let middle = self.row(code, 1);
        match self.kind {
            Kind::Bool => button(p, row, &self.field.text, self.field.text == "true"),
            Kind::Choices(options) => {
                for (i, &option) in options.iter().enumerate() {
                    button(
                        p,
                        part(row, i, options.len()),
                        option,
                        option == self.field.text,
                    );
                }
            }
            kind => {
                let field = self.field_rect(code);
                p.fill(
                    field,
                    if self.selected {
                        palette.active
                    } else {
                        palette.field
                    },
                );
                p.edit_field(field, &self.field, None, palette.text, palette.accent);
                let suffix = Rect::new(field.right(), row.top(), row.right(), row.bottom());
                if let Kind::Number { unit, .. } = kind {
                    p.label(unit, suffix, 3., THEME.text.small, palette.accent);
                    button(
                        p,
                        middle,
                        if en {
                            "← Drag →   Shift fine"
                        } else {
                            "← ドラッグ →   Shift 微調整"
                        },
                        false,
                    );
                } else if let Kind::Color(rgb) = kind {
                    let color = |[r, g, b]: [u8; 3]| u32::from_le_bytes([r, g, b, 255]);
                    if let Some(original) = self.original_rgb {
                        p.fill(part(suffix, 0, 2), color(original));
                    }
                    p.fill(part(suffix, 1, 2), color(rgb));
                    let [h, s, v] = self.hsv;
                    let x = |u: f32| middle.left() + u * (middle.width() - 28.);
                    let y = |u: f32| middle.top() + u * middle.height();
                    let bar = middle.right() - 22.;
                    for j in 0..24 {
                        let t = j as f32 / 24.;
                        let bottom = y((j + 1) as f32 / 24.);
                        p.fill(
                            Rect::new(bar, y(t), middle.right(), bottom),
                            color(to_rgb([t, 1., 1.])),
                        );
                        for i in 0..48 {
                            let u = i as f32 / 48.;
                            p.fill(
                                Rect::new(x(u), y(t), x((i + 1) as f32 / 48.), bottom),
                                color(to_rgb([h, i as f32 / 47., 1. - j as f32 / 23.])),
                            );
                        }
                    }
                    let cx = x(s);
                    let cy = y(1. - v);
                    for mark in [
                        Rect::new(cx - 3., cy - 3., cx + 3., cy + 3.),
                        Rect::new(bar, y(h) - 2., middle.right(), y(h) + 2.),
                    ] {
                        p.fill(mark, palette.field);
                        p.fill(mark.inset(1.), palette.text);
                    }
                }
            }
        }
        let footer = self.footer(code);
        let label = match (en, self.valid) {
            (true, true) => "Apply",
            (true, false) => "Invalid",
            (false, true) => "確定",
            (false, false) => "入力エラー",
        };
        let count = self.footer_count();
        if count == 3 {
            button(
                p,
                part(footer, 1, count),
                if en { "Reset" } else { "初期値" },
                false,
            );
        }
        button(p, part(footer, 0, count), label, self.valid);
        button(
            p,
            part(footer, count - 1, count),
            if en { "Cancel" } else { "取消" },
            false,
        );
        p.clip = clip;
    }
}

fn to_hsv(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|n| n as f32 / 255.);
    let v = r.max(g).max(b);
    let d = v - r.min(g).min(b);
    if d == 0. {
        return [0., 0., v];
    }
    let hue = if v == r {
        (g - b) / d
    } else if v == g {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    [hue.rem_euclid(6.) / 6., d / v, v]
}

fn to_rgb([h, s, v]: [f32; 3]) -> [u8; 3] {
    [5., 3., 1.].map(|n| {
        let k = (n + h * 6.) % 6.;
        ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8
    })
}
