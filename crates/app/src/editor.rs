pub(crate) mod rows;

use crate::{font::Atlas, ui::Rect};

pub(crate) const LABEL_LIMIT: usize = 512;
pub(crate) const FONT_SIZE: f32 = crate::ui::theme::THEME.text.code;
pub(crate) const TEXT_ROW: f32 = 23.0;
pub(crate) const FIELD_PADDING: f32 = 8.0;

#[derive(Default)]
pub(crate) struct Editor {
    pub text: String,
    pub preedit: String,
    pub caret: usize,
}

impl Editor {
    pub fn replace(&mut self, text: String) {
        self.text = text;
        self.caret = self.text.len();
        self.preedit.clear();
    }

    pub fn insert(&mut self, text: &str) {
        let clean = single_line(text, LABEL_LIMIT - self.text.len());
        self.text.insert_str(self.caret, &clean);
        self.caret += clean.len();
        self.preedit.clear();
    }

    pub fn previous(&self) -> usize {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(offset, _)| offset)
    }

    pub fn next(&self) -> usize {
        self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    pub fn backspace(&mut self) {
        let previous = self.previous();
        self.text.drain(previous..self.caret);
        self.caret = previous;
    }

    pub fn delete(&mut self) {
        self.text.drain(self.caret..self.next());
    }

    pub fn focus_pointer(&mut self, rect: Rect, x: f32, focused: bool, atlas: &Atlas) {
        let mut x = x - rect.left() - FIELD_PADDING;
        if focused {
            let (caret, offset) = self.field_position(rect, atlas);
            x += offset;
            if x > caret {
                x = (x - Self::measure(&self.preedit, atlas)).max(caret);
            }
        }
        self.preedit.clear();
        let mut position = 0.0;
        self.caret = 0;
        for c in self.text.chars() {
            let advance = atlas.advance(c) * FONT_SIZE;
            if x < position + advance * 0.5 {
                break;
            }
            position += advance;
            self.caret += c.len_utf8();
        }
    }

    pub fn measure(text: &str, atlas: &Atlas) -> f32 {
        atlas.measure(text, FONT_SIZE)
    }

    pub fn field_position(&self, rect: Rect, atlas: &Atlas) -> (f32, f32) {
        let width = (rect.width() - 2.0 * FIELD_PADDING - 4.0).max(0.0);
        let committed = Self::measure(&self.text[..self.caret], atlas);
        let composing = Self::measure(&self.preedit, atlas);
        let offset = (committed + composing - width).max(0.0);
        (committed, offset)
    }
}

pub(crate) fn single_line(text: &str, limit: usize) -> String {
    let mut size = 0;
    text.chars()
        .filter(|c| !c.is_control())
        .take_while(|c| {
            size += c.len_utf8();
            size <= limit
        })
        .collect()
}
