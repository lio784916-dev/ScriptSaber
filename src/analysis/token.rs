use std::ops::Range;

use crate::{metadata::object_prefix, syntax::without_trivia};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenKind {
    Word,
    Number,
    Color,
    String,
    Comment,
    Metadata { object_at: usize },
    Symbol(char),
    Operator,
    Invalid,
}

pub(super) struct Token<'a> {
    pub(super) kind: TokenKind,
    pub(super) text: &'a str,
    pub(super) range: Range<usize>,
}

pub(super) fn lex(source: &str) -> Vec<Token<'_>> {
    let start = source.len() - source.strip_prefix('\u{feff}').unwrap_or(source).len();
    tokens_from(source, start).collect()
}

pub(crate) fn top_level_words(source: &str) -> impl Iterator<Item = (&str, usize)> {
    let start = source.len() - source.strip_prefix('\u{feff}').unwrap_or(source).len();
    let mut braces = 0usize;
    tokens_from(source, start).filter_map(move |token| match token.kind {
        TokenKind::Symbol('{') => {
            braces += 1;
            None
        }
        TokenKind::Symbol('}') => {
            braces = braces.saturating_sub(1);
            None
        }
        TokenKind::Word if braces == 0 => Some((token.text, token.range.start)),
        _ => None,
    })
}

fn tokens_from(source: &str, mut offset: usize) -> impl Iterator<Item = Token<'_>> {
    let mut braces = 0usize;
    std::iter::from_fn(move || {
        let rest = source[offset..].trim_start_matches(|ch: char| ch.is_ascii_whitespace());
        let start = source.len() - rest.len();
        let ch = rest.chars().next()?;
        let (mut kind, mut len) = classify(rest, ch);
        if braces == 0 && kind == TokenKind::Word && &rest[..len] == "meta" {
            let object = without_trivia(&rest[len..]);
            if object.starts_with('{') {
                let object_start = rest.len() - object.len();
                kind = TokenKind::Metadata {
                    object_at: start + object_start,
                };
                len = object_start
                    + object_prefix(object).unwrap_or_else(|_| recover_object_end(object));
            }
        }
        match kind {
            TokenKind::Symbol('{') => braces += 1,
            TokenKind::Symbol('}') => braces = braces.saturating_sub(1),
            _ => {}
        }
        offset = start + len;
        Some(Token {
            kind,
            text: &source[start..offset],
            range: start..offset,
        })
    })
}

/// Finds the end of an invalid object without treating its interior as DSL.
fn recover_object_end(source: &str) -> usize {
    let bytes = source.as_bytes();
    let mut offset = 1;
    let mut depth = 1;
    while let Some(&byte) = bytes.get(offset) {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return offset + 1;
                }
            }
            b'"' => {
                offset = recovery_string_end(bytes, offset + 1);
                continue;
            }
            b'/' if bytes.get(offset + 1) == Some(&b'/') => {
                // Skip broken JSON comments when locating the end of the block.
                let line = &source[offset..];
                offset += line.find(['\r', '\n']).unwrap_or(line.len());
                continue;
            }
            _ if byte.is_ascii_alphabetic()
                && bytes[offset - 1].is_ascii_whitespace()
                && is_declaration(&source[offset..]) =>
            {
                return offset;
            }
            _ => {}
        }
        offset += 1;
    }
    source.len()
}

fn recovery_string_end(bytes: &[u8], mut offset: usize) -> usize {
    while let Some(&byte) = bytes.get(offset) {
        match byte {
            b'"' => return offset + 1,
            b'\r' | b'\n' => return offset,
            b'\\' if offset + 1 < bytes.len() => offset += 1,
            _ => {}
        }
        offset += 1;
    }
    bytes.len()
}

fn is_declaration(source: &str) -> bool {
    let word_end = |text: &str| prefix_len(text, |ch| ch.is_ascii_alphanumeric() || ch == '_');
    let end = word_end(source);
    let after = without_trivia(&source[end..]);
    match &source[..end] {
        "blade" | "grip" | "trail" | "meta" | "adjust" => after.starts_with('{'),
        "let" | "param" => {
            word_end(after) > 0 && without_trivia(&after[word_end(after)..]).starts_with('=')
        }
        _ => false,
    }
}

pub(crate) fn token_span(source: &str, start: usize) -> Range<usize> {
    let rest = &source[start..];
    let len = rest
        .chars()
        .next()
        .filter(|ch| !ch.is_ascii_whitespace())
        .map_or(0, |ch| classify(rest, ch).1);
    start..start + len
}

pub(crate) fn missing_before_statement(
    source: &str,
    operation_end: usize,
    diagnostic_offset: usize,
) -> Option<Range<usize>> {
    if diagnostic_offset < operation_end {
        return None;
    }
    let mut following =
        tokens_from(source, diagnostic_offset).filter(|token| token.kind != TokenKind::Comment);
    match following.next()?.text {
        "let" | "param" | "event" => {
            if following.next()?.kind != TokenKind::Word
                || following.next()?.kind != TokenKind::Symbol('=')
            {
                return None;
            }
        }
        "delete" if following.next()?.kind == TokenKind::Word => {}
        _ => return None,
    }
    let end = tokens_from(&source[..diagnostic_offset], operation_end)
        .filter(|token| token.kind != TokenKind::Comment)
        .last()
        .map_or(operation_end, |token| token.range.end);
    Some(end..end)
}

fn classify(rest: &str, ch: char) -> (TokenKind, usize) {
    match ch {
        '/' if rest.starts_with("//") => (
            TokenKind::Comment,
            rest.find(['\r', '\n']).unwrap_or(rest.len()),
        ),
        ch if ch.is_ascii_alphabetic() || ch == '_' => (
            TokenKind::Word,
            prefix_len(rest, |ch| ch.is_ascii_alphanumeric() || ch == '_'),
        ),
        ch if ch.is_ascii_digit() => (TokenKind::Number, number_len(rest)),
        '"' => {
            let len = rest[1..].find(['"', '\r', '\n']).map_or(rest.len(), |end| {
                if rest.as_bytes()[end + 1] == b'"' {
                    end + 2
                } else {
                    end + 1
                }
            });
            (TokenKind::String, len)
        }
        '#' => (
            TokenKind::Color,
            1 + prefix_len(&rest[1..], |ch| ch.is_ascii_alphanumeric() || ch == '_'),
        ),
        '=' | '!' | '<' | '>' if rest.as_bytes().get(1) == Some(&b'=') => (TokenKind::Operator, 2),
        '&' | '|' if rest.as_bytes().get(1) == Some(&(ch as u8)) => (TokenKind::Operator, 2),
        '(' | ')' | '{' | '}' | ',' | '.' | '=' | '<' | '>' | '!' | '%' | '+' | '-' | '*' | '/' => {
            (TokenKind::Symbol(ch), 1)
        }
        _ => (TokenKind::Invalid, ch.len_utf8()),
    }
}

fn number_len(rest: &str) -> usize {
    let mut length = prefix_len(rest, |ch| ch.is_ascii_digit());
    if rest.as_bytes().get(length) == Some(&b'.')
        && rest
            .as_bytes()
            .get(length + 1)
            .is_some_and(u8::is_ascii_digit)
    {
        length += 1 + prefix_len(&rest[length + 1..], |ch| ch.is_ascii_digit());
    }
    length + prefix_len(&rest[length..], |ch| ch.is_ascii_alphabetic())
}

fn prefix_len(source: &str, predicate: impl Fn(char) -> bool) -> usize {
    source.find(|ch| !predicate(ch)).unwrap_or(source.len())
}
