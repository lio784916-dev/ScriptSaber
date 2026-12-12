use std::ops::Range;

use crate::font::Atlas;

use super::FONT_SIZE;

#[derive(Default)]
pub struct DisplayRows {
    pub revision: u64,
    pub width: f32,
    pub rows: Vec<DisplayRow>,
    composition: Option<Composition>,
}

pub struct DisplayRow {
    pub start: usize,
    pub end: usize,
    pub number: Option<usize>,
    pub continues: bool,
    pub newline: bool,
}

struct Composition {
    text: String,
    range: Range<usize>,
}

impl DisplayRows {
    pub fn new(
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
            let mut start = 0;
            loop {
                let end = start + wrap_at(&line[start..], width, atlas);
                let continues = end < line.len();
                rows.push(DisplayRow {
                    start: line_start + start,
                    end: line_start + end,
                    number: (start == 0).then_some(number + 1),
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

    pub fn preedit(&self) -> Option<(usize, &str)> {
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

    pub fn to_source(&self, offset: usize) -> usize {
        self.composition.as_ref().map_or(offset, |composition| {
            offset - (offset.saturating_sub(composition.range.start)).min(composition.range.len())
        })
    }

    pub fn row_at(&self, offset: usize, upstream: bool) -> usize {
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

pub fn document_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut remaining = Some(text);
    std::iter::from_fn(move || {
        let text = remaining.take()?;
        if let Some(end) = text.find(['\r', '\n']) {
            let (line, rest) = text.split_at(end);
            remaining = Some(rest.strip_prefix("\r\n").unwrap_or(&rest[1..]));
            Some(line)
        } else {
            Some(text)
        }
    })
}

pub fn lines(source: &str) -> impl Iterator<Item = (usize, &str)> {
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

pub fn previous(source: &str, cursor: usize) -> usize {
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

pub fn next(source: &str, cursor: usize) -> usize {
    if source[cursor..].starts_with("\r\n") {
        return cursor + 2;
    }
    cursor + source[cursor..].chars().next().map_or(0, char::len_utf8)
}

pub fn hit_x(line: &str, x: f32, atlas: &Atlas) -> usize {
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
