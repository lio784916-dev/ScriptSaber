use std::ops::Range;

use scriptsaber_ui::theme::THEME;

/// Token colors for the editor. The compiler remains responsible for grammar and diagnostics.
pub(super) fn tokens(source: &str) -> impl Iterator<Item = (Range<usize>, u32)> + '_ {
    let mut offset = 0;
    std::iter::from_fn(move || {
        let tail = &source[offset..];
        let first = tail.chars().next()?;
        let p = &THEME.palette;
        let (length, color) = if tail.starts_with("//") {
            (tail.find('\n').unwrap_or(tail.len()), p.syntax_comment)
        } else if first == '"' {
            (string_end(tail), p.syntax_string)
        } else if first == '#'
            && tail
                .as_bytes()
                .get(1..7)
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
        {
            (7, p.syntax_color)
        } else if first.is_ascii_digit()
            || (first == '.' && tail.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
        {
            (number_end(tail), p.syntax_number)
        } else if first.is_alphabetic() || first == '_' {
            let end = tail
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(tail.len());
            let color = match &tail[..end] {
                "blade" | "grip" | "trail" | "let" | "param" | "meta" | "adjust" | "event"
                | "if" | "else" | "true" | "false" | "stock" => p.syntax_keyword,
                _ if tail[end..].trim_start_matches([' ', '\t']).starts_with('(') => p.syntax_call,
                _ => p.text,
            };
            (end, color)
        } else {
            (first.len_utf8(), p.text)
        };
        let start = offset;
        offset += length;
        Some((start..offset, color))
    })
}

fn string_end(text: &str) -> usize {
    let mut escaped = false;
    for (i, ch) in text.char_indices().skip(1) {
        if ch == '\n' {
            return i;
        }
        if ch == '"' && !escaped {
            return i + 1;
        }
        escaped = ch == '\\' && !escaped;
    }
    text.len()
}

fn number_end(text: &str) -> usize {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut end = digits(text);
    if let Some(fraction) = text[end..].strip_prefix('.') {
        end += 1 + digits(fraction);
    }
    if let Some(exponent) = text[end..].strip_prefix(['e', 'E']) {
        let unsigned = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        let count = digits(unsigned);
        if count > 0 {
            end += 1 + exponent.len() - unsigned.len() + count;
        }
    }
    let suffix = &text[end..];
    if let Some(unit) = ["deg", "rad", "mps", "mm", "cm", "ms", "m", "s"]
        .into_iter()
        .find(|unit| {
            suffix
                .strip_prefix(unit)
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        })
    {
        end += unit.len();
    }
    end
}
