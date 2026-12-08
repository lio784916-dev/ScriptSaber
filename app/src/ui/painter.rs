use super::{engine::ScrollList, theme::THEME};
use std::borrow::Cow;

use crate::{
    editor::{Editor, FIELD_PADDING, FONT_SIZE, TEXT_ROW},
    font::{Atlas, SDF_RANGE},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rect(pub [f32; 4]);

impl Rect {
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self([left, top, right.max(left), bottom.max(top)])
    }

    pub fn left(self) -> f32 {
        self.0[0]
    }
    pub fn top(self) -> f32 {
        self.0[1]
    }
    pub fn right(self) -> f32 {
        self.0[2]
    }
    pub fn bottom(self) -> f32 {
        self.0[3]
    }
    pub fn width(self) -> f32 {
        self.right() - self.left()
    }
    pub fn height(self) -> f32 {
        self.bottom() - self.top()
    }

    pub fn center_y(self) -> f32 {
        (self.top() + self.bottom()) * 0.5
    }

    pub fn contains(self, point: [f32; 2]) -> bool {
        self.contains_slanted(point, 0.0)
    }

    pub fn contains_slanted(self, [x, y]: [f32; 2], slant: f32) -> bool {
        let x = x + (y - self.center_y()) * slant;
        x >= self.left() && x < self.right() && y >= self.top() && y < self.bottom()
    }

    pub fn intersect(self, other: Self) -> Self {
        Self::new(
            self.left().max(other.left()),
            self.top().max(other.top()),
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        )
    }

    pub fn inset(self, padding: f32) -> Self {
        Self::new(
            self.left() + padding,
            self.top() + padding,
            self.right() - padding,
            self.bottom() - padding,
        )
    }

    pub fn has_area(self) -> bool {
        self.width() > 0.0 && self.height() > 0.0
    }
}

pub const UI_SOLID: u32 = 0;
pub const UI_SDF: u32 = 1;
pub const UI_PANEL: u32 = 3;
pub const NO_ATLAS_PAGE: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: u32,
    pub kind: u32,
    pub sdf_params: [f32; 2],
    pub border_color: u32,
    pub corner_radius: f32,
    pub border_width: f32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiDrawBatch {
    pub index_offset: u32,
    pub index_count: u32,
    pub atlas_page: u32,
    pub reserved: u32,
    pub clip_rect: [f32; 4],
}

#[derive(Default)]
pub struct UiMesh {
    pub vertices: Vec<UiVertex>,
    pub indices: Vec<u32>,
    pub batches: Vec<UiDrawBatch>,
}

pub(crate) const fn rgba(rgb: u32) -> u32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    u32::from_le_bytes([r, g, b, 255])
}

pub(crate) struct Painter<'a> {
    pub mesh: UiMesh,
    pub atlas: &'a mut Atlas,
    pub clip: Rect,
}

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub(crate) struct TextStyle {
    pub size: f32,
    pub color: u32,
    pub align: Align,
    pub slant: f32,
}

impl Painter<'_> {
    pub fn fill(&mut self, rect: Rect, color: u32) {
        let vertex = UiVertex {
            color,
            ..UiVertex::default()
        };
        self.quad(rect, [0.0; 4], NO_ATLAS_PAGE, vertex, self.clip, [0.0; 2]);
    }

    pub fn panel(
        &mut self,
        rect: Rect,
        fill: u32,
        border_color: u32,
        corner_radius: f32,
        border_width: f32,
        slant: f32,
    ) {
        if !rect.has_area() {
            return;
        }
        const PAD: f32 = 1.5;
        let half_w = rect.width() * 0.5;
        let half_h = rect.height() * 0.5;
        let x_ext = half_w + PAD;
        let y_ext = half_h + PAD;
        let vertex = UiVertex {
            color: fill,
            kind: UI_PANEL,
            sdf_params: [half_w, half_h],
            border_color,
            corner_radius: corner_radius.clamp(0.0, half_w.min(half_h)),
            border_width: border_width.max(0.0),
            reserved: 0,
            ..UiVertex::default()
        };
        self.quad(
            rect.inset(-PAD),
            [-x_ext, -y_ext, x_ext, y_ext],
            NO_ATLAS_PAGE,
            vertex,
            self.clip,
            [y_ext * slant, -y_ext * slant],
        );
    }

    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], thickness: f32, color: u32) {
        let direction = [b[0] - a[0], b[1] - a[1]];
        let length = direction[0].hypot(direction[1]);
        if length <= f32::EPSILON {
            return;
        }
        let offset = [
            -direction[1] * thickness / (2.0 * length),
            direction[0] * thickness / (2.0 * length),
        ];
        let bounds = Rect::new(
            a[0].min(b[0]) - thickness,
            a[1].min(b[1]) - thickness,
            a[0].max(b[0]) + thickness,
            a[1].max(b[1]) + thickness,
        );
        if !bounds.intersect(self.clip).has_area() {
            return;
        }
        let points = [a, a, b, b]
            .into_iter()
            .zip([1.0, -1.0, -1.0, 1.0])
            .map(|(p, side)| [p[0] + offset[0] * side, p[1] + offset[1] * side]);
        self.emit(
            points.map(|pos| (pos, [0.0; 2])),
            NO_ATLAS_PAGE,
            UiVertex {
                color,
                ..UiVertex::default()
            },
            self.clip,
        );
    }

    pub fn text(&mut self, text: &str, origin: [f32; 2], size: f32, color: u32, clip: Rect) {
        self.text_slanted(text, origin, size, color, clip, 0.0);
    }

    pub fn text_slanted(
        &mut self,
        text: &str,
        [mut x, baseline]: [f32; 2],
        size: f32,
        color: u32,
        clip: Rect,
        slant: f32,
    ) {
        let clip = clip.intersect(self.clip);
        if size <= 0.0 || !clip.has_area() {
            return;
        }
        let [min_x, max_x] = self.atlas.horizontal_bounds(size, slant);
        for character in text.chars() {
            if x + min_x >= clip.right() {
                break;
            }
            if x + max_x > clip.left()
                && let Some(image) = self.atlas.image(character)
            {
                let [left, top, right, bottom] = image.bounds;
                let rect = Rect::new(
                    left.mul_add(size, x),
                    top.mul_add(size, baseline),
                    right.mul_add(size, x),
                    bottom.mul_add(size, baseline),
                );
                let vertex = UiVertex {
                    color,
                    kind: UI_SDF,
                    sdf_params: [SDF_RANGE, 0.5],
                    ..UiVertex::default()
                };
                let offsets = [rect.top(), rect.bottom()].map(|y| -(y - baseline) * slant);
                self.quad(rect, image.uv, image.page, vertex, clip, offsets);
            }
            x += self.atlas.advance(character) * size;
        }
    }

    pub fn label(&mut self, text: &str, rect: Rect, padding: f32, size: f32, color: u32) -> bool {
        self.label_aligned(
            text,
            rect,
            padding,
            TextStyle {
                size,
                color,
                align: Align::Left,
                slant: 0.0,
            },
        )
    }

    pub fn label_aligned(
        &mut self,
        text: &str,
        rect: Rect,
        padding: f32,
        style: TextStyle,
    ) -> bool {
        let TextStyle {
            size,
            color,
            align,
            slant,
        } = style;
        let padding = padding + size * slant.abs();
        let available = (rect.width() - 2.0 * padding).max(0.0);
        let fitted = ellipsize(self.atlas, text, available, size);
        let remaining = available - self.atlas.measure(&fitted, size);
        let offset = match align {
            Align::Left => 0.0,
            Align::Center => remaining * 0.5,
            Align::Right => remaining,
        };
        self.text_slanted(
            &fitted,
            [
                rect.left() + padding + offset.max(0.0),
                self.atlas.baseline(rect, size),
            ],
            size,
            color,
            rect,
            slant,
        );
        matches!(fitted, Cow::Owned(_))
    }

    pub fn edit_field(
        &mut self,
        rect: Rect,
        editor: &Editor,
        placeholder: Option<&str>,
        text_color: u32,
        accent: u32,
    ) {
        if let Some(placeholder) = placeholder {
            let text = if editor.text.is_empty() {
                placeholder
            } else {
                &editor.text
            };
            self.label(text, rect, FIELD_PADDING, FONT_SIZE, text_color);
            return;
        }
        let clip = rect.inset(4.0);
        let (caret, offset) = editor.field_position(rect, self.atlas);
        let x = rect.left() + FIELD_PADDING - offset;
        let baseline = self.atlas.baseline(rect, FONT_SIZE);
        let composition_x = x + caret;
        let caret_x = composition_x + Editor::measure(&editor.preedit, self.atlas);
        self.text(
            &editor.text[..editor.caret],
            [x, baseline],
            FONT_SIZE,
            text_color,
            clip,
        );
        self.text(
            &editor.preedit,
            [composition_x, baseline],
            FONT_SIZE,
            accent,
            clip,
        );
        self.text(
            &editor.text[editor.caret..],
            [caret_x, baseline],
            FONT_SIZE,
            text_color,
            clip,
        );
        self.fill(
            Rect::new(composition_x, baseline + 3.0, caret_x, baseline + 5.0).intersect(clip),
            accent,
        );
        self.fill(
            Rect::new(caret_x, clip.top(), caret_x + 1.5, clip.bottom()).intersect(clip),
            accent,
        );
    }

    fn quad(
        &mut self,
        rect: Rect,
        uv: [f32; 4],
        page: u32,
        vertex: UiVertex,
        clip: Rect,
        [dx_top, dx_bottom]: [f32; 2],
    ) {
        let [left, top, right, bottom] = rect.0;
        let bounds = Rect::new(
            left + dx_top.min(dx_bottom),
            top,
            right + dx_top.max(dx_bottom),
            bottom,
        );
        if !rect.has_area() || !bounds.intersect(clip).has_area() {
            return;
        }
        let [u0, v0, u1, v1] = uv;
        self.emit(
            [
                ([left + dx_top, top], [u0, v0]),
                ([right + dx_top, top], [u1, v0]),
                ([right + dx_bottom, bottom], [u1, v1]),
                ([left + dx_bottom, bottom], [u0, v1]),
            ],
            page,
            vertex,
            clip,
        );
    }

    fn emit(
        &mut self,
        points: impl IntoIterator<Item = ([f32; 2], [f32; 2])>,
        page: u32,
        vertex: UiVertex,
        clip: Rect,
    ) {
        let index_offset = self.mesh.indices.len() as u32;
        let base = self.mesh.vertices.len() as u32;
        for (pos, uv) in points {
            self.mesh.vertices.push(UiVertex { pos, uv, ..vertex });
        }
        self.mesh
            .indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);

        if let Some(batch) = self
            .mesh
            .batches
            .last_mut()
            .filter(|batch| batch.clip_rect == clip.0 && batch.atlas_page == page)
        {
            batch.index_count += 6;
        } else {
            self.mesh.batches.push(UiDrawBatch {
                index_offset,
                index_count: 6,
                atlas_page: page,
                reserved: 0,
                clip_rect: clip.0,
            });
        }
    }
}

pub(crate) fn ellipsize<'a>(atlas: &Atlas, text: &'a str, width: f32, size: f32) -> Cow<'a, str> {
    let ellipsis = atlas.advance('…') * size;
    let mut prefix = 0;
    let mut measured = 0.0;
    for (index, character) in text.char_indices() {
        measured += atlas.advance(character) * size;
        if measured > width {
            return Cow::Owned(if ellipsis <= width {
                format!("{}…", text[..prefix].trim_end())
            } else {
                String::new()
            });
        }
        if measured + ellipsis <= width {
            prefix = index + character.len_utf8();
        }
    }
    Cow::Borrowed(text)
}

#[derive(Default)]
pub(crate) struct TextTip {
    scroll: f32,
    max_scroll: f32,
    bounds: Rect,
}

impl TextTip {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn keeps_hover(&self, point: [f32; 2]) -> bool {
        self.max_scroll > 0.0 && self.bounds.inset(-4.0).contains(point)
    }

    pub fn scroll(&mut self, point: [f32; 2], delta: f32) -> bool {
        if self.max_scroll <= 0.0 || !self.bounds.contains(point) {
            return false;
        }
        self.scroll = (self.scroll + delta).clamp(0.0, self.max_scroll);
        true
    }

    pub fn draw(&mut self, painter: &mut Painter<'_>, viewport: Rect, anchor: Rect, text: &str) {
        let outer = viewport.inset(6.0);
        if !outer.has_area() {
            self.reset();
            return;
        }
        let width = outer.width().min(640.0);
        let rows = wrap(painter.atlas, text, (width - 27.0).max(0.0));
        let height = (rows.len() as f32 * TEXT_ROW + 12.0).min(outer.height() * 0.65);
        let x = anchor.left().clamp(outer.left(), outer.right() - width);
        let below = anchor.bottom() + 4.0;
        let above = anchor.top() - height - 4.0;
        let y = if below + height <= outer.bottom() {
            below
        } else if above >= outer.top() {
            above
        } else {
            below.clamp(outer.top(), outer.bottom() - height)
        };
        self.bounds = Rect::new(x, y, x + width, y + height);
        let inner = self.bounds.inset(6.0);
        let mut list = ScrollList {
            rect: Rect::new(
                inner.left(),
                inner.top(),
                inner.right() - 7.0,
                inner.bottom(),
            ),
            height: TEXT_ROW,
            count: rows.len(),
            scroll: 0.0,
        };
        self.max_scroll = list.max_scroll();
        self.scroll = list.clamp(self.scroll);
        list.scroll = self.scroll;
        painter.panel(
            self.bounds,
            THEME.palette.tooltip_bg,
            THEME.palette.accent,
            THEME.radius.small,
            THEME.border.panel,
            THEME.slant.editor,
        );
        let previous = painter.clip;
        painter.clip = list.rect;
        for index in list.visible(self.scroll) {
            let row = list.row(index, self.scroll);
            painter.text(
                rows[index],
                [row.left() + 4.0, painter.atlas.baseline(row, FONT_SIZE)],
                FONT_SIZE,
                THEME.palette.text,
                row,
            );
        }
        painter.clip = previous;
        if let Some(thumb) = list.thumb() {
            painter.fill(thumb, THEME.palette.accent);
        }
    }
}

fn wrap<'a>(atlas: &Atlas, text: &'a str, width: f32) -> Vec<&'a str> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut rest = paragraph;
        while !rest.is_empty() {
            let mut width_used = 0.0;
            let mut end = 0;
            let mut space = 0;
            for (index, character) in rest.char_indices() {
                width_used += atlas.advance(character) * FONT_SIZE;
                if width_used > width && index != 0 {
                    break;
                }
                end = index + character.len_utf8();
                if character.is_whitespace() {
                    space = end;
                }
            }
            if end != rest.len() && space != 0 {
                end = space;
            }
            lines.push(rest[..end].trim_end());
            rest = rest[end..].trim_start();
        }
        if paragraph.is_empty() {
            lines.push("");
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_keeps_local_uvs_and_emits_visible_slant_overhang() {
        let mut atlas = Atlas::new().unwrap();
        let clip = Rect::new(16.0, 18.0, 22.0, 41.0);
        let mut painter = Painter {
            mesh: UiMesh::default(),
            atlas: &mut atlas,
            clip,
        };
        let rect = Rect::new(10.0, 20.0, 14.0, 40.0);
        let fill = rgba(0x112233);
        let border = rgba(0xaabbcc);
        painter.panel(rect.inset(2.0), fill, border, 8.0, 1.0, 0.5);
        painter.panel(rect, fill, border, 8.0, 1.0, 0.0);
        assert!(painter.mesh.vertices.is_empty());
        painter.panel(rect, fill, border, 8.0, 1.0, 0.5);

        let vertices = &painter.mesh.vertices;
        assert_eq!(vertices.len(), 4);
        assert_eq!(painter.mesh.indices, [0, 1, 2, 0, 2, 3]);
        assert_eq!(painter.mesh.batches[0].atlas_page, NO_ATLAS_PAGE);
        assert_eq!(painter.mesh.batches[0].clip_rect, clip.0);
        for (vertex, (pos, uv)) in vertices.iter().zip([
            ([14.25, 18.5], [-3.5, -11.5]),
            ([21.25, 18.5], [3.5, -11.5]),
            ([9.75, 41.5], [3.5, 11.5]),
            ([2.75, 41.5], [-3.5, 11.5]),
        ]) {
            assert_eq!(
                *vertex,
                UiVertex {
                    pos,
                    uv,
                    color: fill,
                    kind: UI_PANEL,
                    sdf_params: [2.0, 10.0],
                    border_color: border,
                    corner_radius: 2.0,
                    border_width: 1.0,
                    reserved: 0,
                }
            );
        }
    }

    #[test]
    fn slanted_text_shears_around_baseline_and_survives_overhang_clipping() {
        let mut atlas = Atlas::new().unwrap();
        let clip = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut painter = Painter {
            mesh: UiMesh::default(),
            atlas: &mut atlas,
            clip,
        };
        let origin = [20.0, 50.0];
        let color = rgba(0xffffff);
        painter.text("W", origin, 20.0, color, clip);
        let straight = std::mem::take(&mut painter.mesh).vertices;
        let right = straight[1].pos[0];
        let overhang = Rect::new(right + 1.0, 0.0, 100.0, 100.0);
        painter.text("W", origin, 20.0, color, overhang);
        assert!(painter.mesh.vertices.is_empty());
        painter.text_slanted("W", origin, 20.0, color, overhang, 0.5);
        assert_eq!(painter.mesh.batches[0].clip_rect, overhang.0);
        assert_eq!(painter.mesh.vertices.len(), 4);
        for (slanted, mut expected) in painter.mesh.vertices.iter().zip(straight) {
            expected.pos[0] -= (expected.pos[1] - origin[1]) * 0.5;
            assert_eq!(*slanted, expected);
        }
    }

    #[test]
    fn slanted_hit_test_inverts_shear_and_preserves_exclusive_edges() {
        let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert!(rect.contains_slanted([34.0, 20.0], 0.5));
        assert!(!rect.contains_slanted([14.0, 20.0], 0.5));
        assert!(!rect.contains_slanted([35.0, 20.0], 0.5));
        assert!(!rect.contains_slanted([15.0, 40.0], 0.5));
        assert!(rect.contains_slanted([5.0, 20.0], -0.5));
    }
}
