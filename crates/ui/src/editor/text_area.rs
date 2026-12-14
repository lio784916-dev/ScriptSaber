use std::ops::Range;

use crate::{
    Direction, Key,
    editor::{
        Editor, FIELD_PADDING, FONT_SIZE, TEXT_ROW,
        rows::{DisplayRows, hit_x, next, previous},
    },
    font::Atlas,
    painter::{Painter, Rect},
    theme::THEME,
};

#[derive(Default)]
pub struct TextArea {
    pub text: String,
    pub scroll: f32,
    revision: u64,
    rows: DisplayRows,
}

impl TextArea {
    pub fn replace(&mut self, text: String) {
        self.text = text;
        self.revision += 1;
        self.scroll = 0.0;
    }

    pub fn layout(&mut self, rect: Rect, composing: Option<(usize, &str)>, atlas: &Atlas) {
        let width = (rect.width() - 2.0 * FIELD_PADDING).max(1.0);
        let composing = composing.filter(|(_, preedit)| !preedit.is_empty());
        if self.rows.revision != self.revision
            || self.rows.width != width
            || self.rows.preedit() != composing
        {
            self.rows = DisplayRows::new(&self.text, self.revision, width, composing, atlas);
        }
        self.scroll_by(0.0, rect);
    }

    pub fn scroll_by(&mut self, delta: f32, rect: Rect) {
        let height = self.rows.rows.len() as f32 * TEXT_ROW;
        self.scroll = (self.scroll + delta).clamp(0.0, (height - rect.height()).max(0.0));
    }

    pub fn draw(&mut self, painter: &mut Painter<'_>, rect: Rect, color: u32) {
        self.layout(rect, None, painter.atlas);
        self.draw_rows(painter, rect, color, None);
    }

    fn draw_rows(
        &self,
        painter: &mut Painter<'_>,
        rect: Rect,
        color: u32,
        edit: Option<(Range<usize>, usize, bool)>,
    ) {
        let clip = rect.intersect(painter.clip);
        if !clip.has_area() {
            return;
        }
        let x = rect.left() + FIELD_PADDING;
        let text = self.rows.text(&self.text);
        let first = (self.scroll / TEXT_ROW) as usize;
        let count = (rect.height() / TEXT_ROW).ceil() as usize + 1;
        let p = &THEME.palette;
        for (index, row) in self.rows.rows.iter().enumerate().skip(first).take(count) {
            let y = rect.top() + index as f32 * TEXT_ROW - self.scroll;
            let measure = |end, atlas: &Atlas| Editor::measure(&text[row.start..end], atlas);
            if let Some((selection, _, _)) = &edit {
                let start = selection.start.max(row.start);
                let end = selection.end.min(row.end);
                if start < end {
                    let left = x + measure(start, painter.atlas);
                    let right = x + measure(end, painter.atlas);
                    painter.fill(
                        Rect::new(left, y, right, y + TEXT_ROW).intersect(clip),
                        p.active,
                    );
                }
            }
            painter.text(
                &text[row.start..row.end],
                [x, y + 17.0],
                FONT_SIZE,
                color,
                clip,
            );
            if let Some((_, caret, upstream)) = edit.as_ref()
                && index == self.rows.row_at(*caret, *upstream)
            {
                let caret_x = x + measure((*caret).clamp(row.start, row.end), painter.atlas);
                painter.fill(
                    Rect::new(caret_x, y + 3.0, caret_x + 1.5, y + TEXT_ROW - 3.0).intersect(clip),
                    p.accent,
                );
            }
        }
    }
}

#[derive(Default)]
pub struct TextInput<const MAX_BYTES: usize> {
    pub area: TextArea,
    pub caret: usize,
    pub preedit: String,
    anchor: Option<usize>,
    upstream: bool,
}

impl<const MAX_BYTES: usize> TextInput<MAX_BYTES> {
    pub fn replace(&mut self, text: String) {
        self.area.replace(text);
        self.caret = self.area.text.len();
        self.anchor = None;
        self.preedit.clear();
        self.upstream = false;
    }

    fn selection(&self) -> Range<usize> {
        let anchor = self.anchor.unwrap_or(self.caret);
        anchor.min(self.caret)..anchor.max(self.caret)
    }

    fn select(&mut self, caret: usize, extend: bool, upstream: bool) {
        if extend {
            self.anchor.get_or_insert(self.caret);
        } else {
            self.anchor = None;
        }
        self.caret = caret;
        self.upstream = upstream;
    }

    fn layout(&mut self, rect: Rect, atlas: &Atlas) {
        self.area
            .layout(rect, Some((self.caret, &self.preedit)), atlas);
    }

    fn display_caret(&self) -> (usize, bool) {
        (
            self.area.rows.to_display(self.caret),
            self.upstream && self.preedit.is_empty(),
        )
    }

    pub fn reveal(&mut self, rect: Rect, atlas: &Atlas) {
        self.layout(rect, atlas);
        let (caret, upstream) = self.display_caret();
        let row = self.area.rows.row_at(caret, upstream) as f32;
        let top = row * TEXT_ROW;
        self.area.scroll = self
            .area
            .scroll
            .clamp((top + TEXT_ROW - rect.height()).clamp(0.0, top), top);
    }

    pub fn click(&mut self, rect: Rect, point: [f32; 2], atlas: &Atlas) {
        self.layout(rect, atlas);
        let row = ((point[1] - rect.top() + self.area.scroll) / TEXT_ROW).max(0.0) as usize;
        let x = point[0] - rect.left() - FIELD_PADDING;
        let (offset, upstream) =
            self.area
                .rows
                .rows
                .get(row)
                .map_or((self.area.text.len(), false), |row| {
                    let text = self.area.rows.text(&self.area.text);
                    let offset = row.start + hit_x(&text[row.start..row.end], x, atlas);
                    (
                        self.area.rows.to_source(offset),
                        offset == row.end && row.continues,
                    )
                });
        self.select(offset, false, upstream);
    }

    pub fn insert(&mut self, text: &str, rect: Rect, atlas: &Atlas) {
        self.replace_range(self.selection(), text, rect, atlas);
    }

    fn replace_range(&mut self, range: Range<usize>, text: &str, rect: Rect, atlas: &Atlas) {
        let mut limit = text
            .len()
            .min(MAX_BYTES.saturating_sub(self.area.text.len() - range.len()));
        while !text.is_char_boundary(limit) {
            limit -= 1;
        }
        let caret = range.start + limit;
        self.area.text.replace_range(range, &text[..limit]);
        self.area.revision += 1;
        self.preedit.clear();
        self.select(caret, false, false);
        self.reveal(rect, atlas);
    }

    pub fn key(&mut self, key: Key, rect: Rect, atlas: &Atlas) -> Option<String> {
        if !self.preedit.is_empty() {
            return None;
        }
        let selection = self.selection();
        match key {
            Key::SelectAll => {
                self.anchor = Some(0);
                self.caret = self.area.text.len();
                self.upstream = false;
                self.reveal(rect, atlas);
            }
            Key::Copy | Key::Cut if !selection.is_empty() => {
                let copy = self.area.text[selection.clone()].to_owned();
                if key == Key::Cut {
                    self.replace_range(selection, "", rect, atlas);
                }
                return Some(copy);
            }
            Key::Backspace | Key::Delete => {
                let range = if !selection.is_empty() {
                    selection
                } else if key == Key::Backspace {
                    previous(&self.area.text, self.caret).min(self.caret)..self.caret
                } else {
                    self.caret..next(&self.area.text, self.caret)
                };
                self.replace_range(range, "", rect, atlas);
            }
            Key::Enter => self.insert("\n", rect, atlas),
            Key::Tab => self.insert("    ", rect, atlas),
            Key::Left => self.navigate(Direction::Left, false, rect, atlas),
            Key::Right => self.navigate(Direction::Right, false, rect, atlas),
            Key::Up => self.navigate(Direction::Up, false, rect, atlas),
            Key::Down => self.navigate(Direction::Down, false, rect, atlas),
            Key::Home => self.navigate(Direction::Home, false, rect, atlas),
            Key::End => self.navigate(Direction::End, false, rect, atlas),
            _ => {}
        }
        None
    }

    pub fn navigate(&mut self, direction: Direction, extend: bool, rect: Rect, atlas: &Atlas) {
        if !self.preedit.is_empty() {
            return;
        }
        self.layout(rect, atlas);
        let display = &self.area.rows;
        let text = &self.area.text;
        let selection = self.selection();
        let index = display.row_at(self.caret, self.upstream);
        let row = &display.rows[index];
        let (offset, upstream) = match direction {
            Direction::Left if !extend && !selection.is_empty() => (selection.start, false),
            Direction::Right if !extend && !selection.is_empty() => (selection.end, false),
            Direction::Left => (previous(text, self.caret).min(self.caret), false),
            Direction::Right => (next(text, self.caret), false),
            Direction::Home => (row.start, false),
            Direction::End => (row.end, row.continues),
            Direction::Up | Direction::Down => {
                let x = Editor::measure(
                    &text[row.start..self.caret.clamp(row.start, row.end)],
                    atlas,
                );
                let index = if direction == Direction::Up {
                    index.saturating_sub(1)
                } else {
                    (index + 1).min(display.rows.len() - 1)
                };
                let target = &display.rows[index];
                let offset = target.start + hit_x(&text[target.start..target.end], x, atlas);
                (offset, offset == target.end && target.continues)
            }
        };
        self.select(offset, extend, upstream);
        self.reveal(rect, atlas);
    }

    pub fn draw(&mut self, painter: &mut Painter<'_>, rect: Rect, focused: bool) {
        self.layout(rect, painter.atlas);
        let selection = if self.preedit.is_empty() {
            self.selection()
        } else {
            self.area.rows.composition_range()
        };
        let (caret, upstream) = self.display_caret();
        self.area.draw_rows(
            painter,
            rect,
            THEME.palette.text,
            focused.then_some((selection, caret, upstream)),
        );
    }
}
