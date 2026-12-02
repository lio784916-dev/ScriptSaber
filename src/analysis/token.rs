use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenKind {
    Word,
    Number,
    Color,
    String,
    Comment,
    Symbol(char),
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

fn tokens_from(source: &str, mut offset: usize) -> impl Iterator<Item = Token<'_>> {
    std::iter::from_fn(move || {
        let rest = source[offset..].trim_start_matches(|ch: char| ch.is_ascii_whitespace());
        let start = source.len() - rest.len();
        let ch = rest.chars().next()?;
        let (kind, len) = classify(rest, ch);
        offset = start + len;
        Some(Token {
            kind,
            text: &source[start..offset],
            range: start..offset,
        })
    })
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
        "let" | "param" => {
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
        '(' | ')' | '{' | '}' | ',' | '.' | '=' | '+' | '-' | '*' | '/' => {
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
