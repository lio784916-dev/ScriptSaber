use std::ops::Range;

use scriptsaber_core::analysis::{
    AnalysisDiagnostic, analyze,
    completion::{Completion, SignatureHelp},
};

use crate::{
    Direction, Key,
    authoring::{Session, document_lines},
    editor::{Editor, FONT_SIZE, TEXT_ROW},
    font::Atlas,
    ui::Rect,
};

use super::layout::GUTTER;

#[derive(Default)]
pub(super) struct SourceEditor {
    pub anchor: Option<usize>,
    pub composing: String,
    pub scroll: f32,
    pub display: DisplayRows,
    preferred_x: Option<f32>,
    upstream: bool,
    pub diagnostics: Vec<AnalysisDiagnostic>,
    analysis_revision: u64,
    completion_at: Option<(u64, usize)>,
    dismissed_at: Option<(u64, usize)>,
    pub completion: Option<Completion>,
    /// Argument hints for the call enclosing the caret, kept even without candidates.
    pub signature: Option<SignatureHelp>,
    pub keyboard_completion: bool,
    pub candidate: usize,
    pub detail_scroll: f32,
}

impl SourceEditor {
    pub fn update_analysis(
        &mut self,
        session: &Session,
        source_focused: bool,
        select_completion: bool,
    ) {
        let revision = session.revision();
        let position = (revision, session.cursor_byte());
        if self.dismissed_at != Some(position) {
            self.dismissed_at = None;
        }
        let eligible =
            source_focused && self.composing.is_empty() && self.range(session).is_empty();
        if !eligible {
            self.completion_at = None;
            self.hide_completion();
        }
        let refresh = self.analysis_revision != revision;
        let query = eligible && self.dismissed_at.is_none() && self.completion_at != Some(position);
        if !refresh && !query {
            return;
        }

        let analysis = analyze(session.current());
        if refresh {
            self.analysis_revision = revision;
            self.diagnostics = analysis.diagnostics().to_vec();
            self.detail_scroll = 0.0;
        }
        if query {
            self.completion_at = Some(position);
            self.hide_completion();
            let mut completion = analysis.complete(position.1);
            self.signature = completion.signature.take();
            if !completion.candidates.is_empty() {
                self.completion = Some(completion);
                self.keyboard_completion = select_completion;
                self.detail_scroll = 0.0;
            }
        }
    }

    fn hide_completion(&mut self) {
        self.signature = None;
        if self.completion.take().is_some() {
            self.detail_scroll = 0.0;
        }
        self.keyboard_completion = false;
        self.candidate = 0;
    }

    pub fn dismiss_completion(&mut self, session: &Session) {
        self.dismissed_at = Some((session.revision(), session.cursor_byte()));
        self.hide_completion();
    }

    pub fn select(&mut self, session: &mut Session, cursor: usize, extend: bool) {
        if extend {
            self.anchor.get_or_insert(session.cursor_byte());
        } else {
            self.anchor = None;
        }
        session.move_cursor_byte(cursor);
        self.composing.clear();
        self.upstream = false;
        self.keyboard_completion = false;
    }

    pub fn range(&self, session: &Session) -> Range<usize> {
        let caret = session.cursor_byte();
        let anchor = self.anchor.unwrap_or(caret);
        anchor.min(caret)..anchor.max(caret)
    }

    pub fn insert(&mut self, session: &mut Session, text: String) -> crate::authoring::Result<()> {
        self.replace(session, self.range(session), text)
    }

    pub fn replace(
        &mut self,
        session: &mut Session,
        range: Range<usize>,
        text: String,
    ) -> crate::authoring::Result<()> {
        let end = range.start + text.len();
        session.replace_range(range, text)?;
        self.select(session, end, false);
        self.preferred_x = None;
        Ok(())
    }

    pub fn delete(&mut self, session: &mut Session, key: Key) -> crate::authoring::Result<()> {
        let mut range = self.range(session);
        if range.is_empty() {
            match key {
                Key::Backspace => range.start = previous(session.current(), range.start),
                Key::Delete => range.end = next(session.current(), range.end),
                _ => {}
            }
        }
        self.replace(session, range, String::new())
    }

    pub fn focus_pointer(
        &mut self,
        session: &mut Session,
        rect: Rect,
        point: [f32; 2],
        extend: bool,
        atlas: &Atlas,
    ) {
        self.layout(session, rect, atlas);
        let row = ((point[1] - rect.top() + self.scroll) / TEXT_ROW).max(0.0) as usize;
        let x = point[0] - text_left(rect);
        let (offset, upstream) =
            self.display
                .rows
                .get(row)
                .map_or((session.current().len(), false), |row| {
                    let text = self.display.text(session.editor_source());
                    let offset = row.start + hit_x(&text[row.start..row.end], x, atlas);
                    (
                        self.display.to_source(offset),
                        offset == row.end && row.continues,
                    )
                });
        self.select(session, offset, extend);
        self.upstream = upstream;
        self.preferred_x = None;
    }

    pub fn navigate(
        &mut self,
        session: &mut Session,
        direction: Direction,
        extend: bool,
        rect: Rect,
        atlas: &Atlas,
    ) {
        self.composing.clear();
        self.layout(session, rect, atlas);
        let source = session.current();
        let cursor = session.cursor_byte();
        let index = self.display.row_at(cursor, self.upstream);
        let row = &self.display.rows[index];
        let (next, upstream) = match direction {
            Direction::Up | Direction::Down => {
                let x = *self.preferred_x.get_or_insert_with(|| {
                    Editor::measure(&source[row.start..cursor.clamp(row.start, row.end)], atlas)
                });
                let target = match direction {
                    Direction::Up => index.checked_sub(1),
                    _ => Some(index + 1),
                };
                target
                    .and_then(|index| self.display.rows.get(index))
                    .map_or((cursor, self.upstream), |row| {
                        let offset = row.start + hit_x(&source[row.start..row.end], x, atlas);
                        (offset, offset == row.end && row.continues)
                    })
            }
            _ => {
                self.preferred_x = None;
                let selection = self.range(session);
                match direction {
                    Direction::Left if !extend && !selection.is_empty() => (selection.start, false),
                    Direction::Right if !extend && !selection.is_empty() => (selection.end, false),
                    Direction::Left => (previous(source, cursor), false),
                    Direction::Right => (next(source, cursor), false),
                    Direction::Home => (row.start, false),
                    Direction::End => (row.end, row.continues),
                    _ => unreachable!(),
                }
            }
        };
        self.select(session, next, extend);
        self.upstream = upstream;
    }

    pub fn reveal(&mut self, session: &Session, rect: Rect, atlas: &Atlas) {
        if rect.height() < TEXT_ROW {
            return;
        }
        self.layout(session, rect, atlas);
        self.reveal_row(self.caret_row(session), rect);
    }

    pub fn reveal_offset(&mut self, session: &Session, offset: usize, rect: Rect, atlas: &Atlas) {
        self.layout(session, rect, atlas);
        let row = self.display.row_at(self.display.to_display(offset), false);
        self.reveal_row(row, rect);
    }

    fn reveal_row(&mut self, row: usize, rect: Rect) {
        let y = row as f32 * TEXT_ROW;
        self.scroll = if y < self.scroll {
            y
        } else {
            self.scroll.max(y + TEXT_ROW - rect.height())
        };
    }

    pub fn caret_row(&self, session: &Session) -> usize {
        let caret = self.display.to_display(session.editor_cursor());
        self.display
            .row_at(caret, self.upstream || !self.composing.is_empty())
    }

    pub fn scroll(&mut self, session: &Session, rect: Rect, delta: f32, atlas: &Atlas) {
        self.layout(session, rect, atlas);
        self.scroll += delta;
        self.clamp_scroll(rect);
    }

    pub fn layout(&mut self, session: &Session, rect: Rect, atlas: &Atlas) {
        let width = (rect.right() - text_left(rect) - 8.0).max(1.0);
        let revision = session.editor_revision();
        let revision_changed = self.display.revision != revision;
        let width_changed = self.display.width != width;
        let preedit = (!self.composing.is_empty())
            .then(|| (session.editor_cursor(), self.composing.as_str()));
        if revision_changed || width_changed || self.display.preedit() != preedit {
            let previous_top = (width_changed && !revision_changed)
                .then(|| self.display.rows.get((self.scroll / TEXT_ROW) as usize))
                .flatten()
                .map(|row| self.display.to_source(row.start));
            self.display =
                DisplayRows::new(session.editor_source(), revision, width, preedit, atlas);
            if width_changed || revision_changed {
                self.preferred_x = None;
            }
            if let Some(offset) = previous_top {
                let top_row = self.display.row_at(self.display.to_display(offset), false);
                self.scroll = top_row as f32 * TEXT_ROW + self.scroll % TEXT_ROW;
            }
            self.clamp_scroll(rect);
        }
    }

    fn clamp_scroll(&mut self, rect: Rect) {
        let height = self.display.rows.len() as f32 * TEXT_ROW;
        self.scroll = self.scroll.clamp(0.0, (height - rect.height()).max(0.0));
    }

    pub fn complete(&mut self, session: &Session) {
        if self.dismissed_at.take().is_some() {
            self.completion_at = None;
        }
        self.update_analysis(session, true, false);
        self.keyboard_completion = self.completion.is_some();
    }

    pub fn accept(&mut self, session: &mut Session, index: usize) -> crate::authoring::Result<()> {
        if let Some(candidate) = self
            .completion
            .as_ref()
            .and_then(|list| list.candidates.get(index))
        {
            self.replace(
                session,
                candidate.replacement.clone(),
                candidate.insert_text.clone(),
            )?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct DisplayRows {
    revision: u64,
    width: f32,
    pub rows: Vec<DisplayRow>,
    composition: Option<Composition>,
}

pub(super) struct DisplayRow {
    pub start: usize,
    pub end: usize,
    pub number: Option<usize>,
    pub comment: bool,
    pub continues: bool,
    pub newline: bool,
}

struct Composition {
    text: String,
    range: Range<usize>,
}

impl DisplayRows {
    fn new(
        source: &str,
        revision: u64,
        width: f32,
        preedit: Option<(usize, &str)>,
        atlas: &Atlas,
    ) -> Self {
        let composition = preedit.map(|(caret, preedit)| {
            let mut text = source.to_owned();
            text.insert_str(caret, preedit);
            Composition {
                text,
                range: caret..caret + preedit.len(),
            }
        });
        let text = composition.as_ref().map_or(source, |preedit| &preedit.text);
        let mut rows = Vec::new();
        for (number, (line_start, line)) in lines(text).enumerate() {
            let comment = line.trim_start().starts_with("//");
            let mut start = 0;
            loop {
                let end = start + wrap_at(&line[start..], width, atlas);
                let continues = end < line.len();
                rows.push(DisplayRow {
                    start: line_start + start,
                    end: line_start + end,
                    number: (start == 0).then_some(number + 1),
                    comment,
                    continues,
                    newline: !continues && line_start + end < text.len(),
                });
                if !continues {
                    break;
                }
                start = end;
            }
        }
        Self {
            revision,
            width,
            rows,
            composition,
        }
    }

    fn preedit(&self) -> Option<(usize, &str)> {
        self.composition.as_ref().map(|composition| {
            let range = &composition.range;
            (range.start, &composition.text[range.clone()])
        })
    }

    pub fn text<'a>(&'a self, source: &'a str) -> &'a str {
        self.composition
            .as_ref()
            .map_or(source, |composition| &composition.text)
    }

    pub fn composition_range(&self) -> Range<usize> {
        self.composition
            .as_ref()
            .map_or(0..0, |composition| composition.range.clone())
    }

    pub fn to_display(&self, offset: usize) -> usize {
        self.composition.as_ref().map_or(offset, |composition| {
            if offset >= composition.range.start {
                offset + composition.range.len()
            } else {
                offset
            }
        })
    }

    fn to_source(&self, offset: usize) -> usize {
        self.composition.as_ref().map_or(offset, |composition| {
            offset - (offset.saturating_sub(composition.range.start)).min(composition.range.len())
        })
    }

    fn row_at(&self, offset: usize, upstream: bool) -> usize {
        let index = self
            .rows
            .partition_point(|row| row.start <= offset)
            .saturating_sub(1);
        if upstream
            && index > 0
            && self.rows[index - 1].continues
            && self.rows[index].start == offset
        {
            index - 1
        } else {
            index
        }
    }
}

pub(super) fn text_left(rect: Rect) -> f32 {
    rect.left() + GUTTER.min(rect.width() * 0.25)
}

fn wrap_at(text: &str, width: f32, atlas: &Atlas) -> usize {
    let mut x = 0.0;
    let mut break_at = None;
    let mut has_content = false;
    for (index, ch) in text.char_indices() {
        let end = index + ch.len_utf8();
        x += atlas.advance(ch) * FONT_SIZE;
        if x > width {
            return break_at.unwrap_or(if index == 0 { end } else { index });
        }
        has_content |= !ch.is_whitespace();
        if has_content && (ch.is_whitespace() || matches!(ch, ',' | ';')) {
            break_at = Some(end);
        }
    }
    text.len()
}

pub(super) fn lines(source: &str) -> impl Iterator<Item = (usize, &str)> {
    document_lines(source).map(move |line| {
        let start = line.as_ptr() as usize - source.as_ptr() as usize;
        let line = if start == 0 {
            line.strip_prefix('\u{feff}').unwrap_or(line)
        } else {
            line
        };
        (line.as_ptr() as usize - source.as_ptr() as usize, line)
    })
}

pub(super) fn line_at(source: &str, cursor: usize) -> (usize, usize, &str) {
    lines(source)
        .enumerate()
        .take_while(|(_, (start, _))| *start <= cursor)
        .last()
        .map_or((0, 0, ""), |(row, (start, line))| (row, start, line))
}

fn previous(source: &str, cursor: usize) -> usize {
    if source[..cursor].ends_with("\r\n") {
        return cursor - 2;
    }
    let floor = source.strip_prefix('\u{feff}').map_or(0, |_| 3);
    source[..cursor]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
        .max(floor)
}

fn next(source: &str, cursor: usize) -> usize {
    if source[cursor..].starts_with("\r\n") {
        return cursor + 2;
    }
    cursor + source[cursor..].chars().next().map_or(0, char::len_utf8)
}

fn hit_x(line: &str, x: f32, atlas: &Atlas) -> usize {
    let mut width = 0.0;
    for (index, ch) in line.char_indices() {
        let advance = atlas.advance(ch) * FONT_SIZE;
        if x < width + advance * 0.5 {
            return index;
        }
        width += advance;
    }
    line.len()
}
