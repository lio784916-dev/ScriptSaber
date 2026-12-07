//! Validates the JSON grammar without decoding or rewriting the source.

use std::ops::Range;

const MAX_DEPTH: usize = 32;

pub(crate) struct JsonError {
    pub range: Range<usize>,
    pub message: &'static str,
}

/// The byte length of the object at the beginning of the input.
pub(crate) fn object_prefix(source: &str) -> Result<usize, JsonError> {
    let mut parser = Json { source, offset: 0 };
    parser.require(b'{', "expected a JSON object after `meta`")?;
    parser.members(1)?;
    Ok(parser.offset)
}

struct Json<'a> {
    source: &'a str,
    offset: usize,
}

impl Json<'_> {
    fn members(&mut self, depth: usize) -> Result<(), JsonError> {
        self.skip_space();
        if self.consume(b'}') {
            return Ok(());
        }
        loop {
            self.require(b'"', "expected a JSON member name")?;
            self.string()?;
            self.skip_space();
            self.require(b':', "expected `:` after the JSON member name")?;
            self.value(depth)?;
            self.skip_space();
            if self.consume(b'}') {
                return Ok(());
            }
            self.require(b',', "expected `,` or `}` in the JSON object")?;
            self.skip_space();
        }
    }

    fn array(&mut self, depth: usize) -> Result<(), JsonError> {
        self.skip_space();
        if self.consume(b']') {
            return Ok(());
        }
        loop {
            self.value(depth)?;
            self.skip_space();
            if self.consume(b']') {
                return Ok(());
            }
            self.require(b',', "expected `,` or `]` in the JSON array")?;
        }
    }

    fn value(&mut self, depth: usize) -> Result<(), JsonError> {
        self.skip_space();
        match self.peek() {
            Some(b'{' | b'[') if depth == MAX_DEPTH => {
                Err(self.error("JSON is nested more than 32 levels"))
            }
            Some(b'{') => {
                self.offset += 1;
                self.members(depth + 1)
            }
            Some(b'[') => {
                self.offset += 1;
                self.array(depth + 1)
            }
            Some(b'"') => {
                self.offset += 1;
                self.string()
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b't') => self.literal(b"true"),
            Some(b'f') => self.literal(b"false"),
            Some(b'n') => self.literal(b"null"),
            _ => Err(self.error("expected a JSON value")),
        }
    }

    fn string(&mut self) -> Result<(), JsonError> {
        loop {
            match self.peek() {
                Some(b'"') => {
                    self.offset += 1;
                    return Ok(());
                }
                Some(b'\\') => {
                    self.offset += 1;
                    match self.peek() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                            self.offset += 1;
                        }
                        Some(b'u') => {
                            self.offset += 1;
                            for _ in 0..4 {
                                if !self.peek().is_some_and(|byte| byte.is_ascii_hexdigit()) {
                                    return Err(self.error(
                                        "expected four hexadecimal digits in a JSON Unicode escape",
                                    ));
                                }
                                self.offset += 1;
                            }
                        }
                        _ => return Err(self.error("invalid JSON string escape")),
                    }
                }
                Some(0..=31) => {
                    return Err(self.error("unescaped control character in JSON string"));
                }
                Some(_) => self.offset += 1,
                None => return Err(self.error("expected a closing quote in the JSON string")),
            }
        }
    }

    fn number(&mut self) -> Result<(), JsonError> {
        self.consume(b'-');
        if self.consume(b'0') {
            if self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(self.error("leading zero in JSON number"));
            }
        } else {
            self.digits()?;
        }
        if self.consume(b'.') {
            self.digits()?;
        }
        if self.consume(b'e') || self.consume(b'E') {
            if !self.consume(b'+') {
                self.consume(b'-');
            }
            self.digits()?;
        }
        Ok(())
    }

    fn digits(&mut self) -> Result<(), JsonError> {
        let start = self.offset;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.offset += 1;
        }
        if self.offset == start {
            return Err(self.error("expected a digit in the JSON number"));
        }
        Ok(())
    }

    fn literal(&mut self, literal: &[u8]) -> Result<(), JsonError> {
        for &byte in literal {
            self.require(byte, "expected a JSON literal (`true`, `false`, or `null`)")?;
        }
        Ok(())
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.offset += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.offset).copied()
    }

    fn consume(&mut self, expected: u8) -> bool {
        let matched = self.peek() == Some(expected);
        self.offset += usize::from(matched);
        matched
    }

    fn require(&mut self, byte: u8, message: &'static str) -> Result<(), JsonError> {
        self.consume(byte)
            .then_some(())
            .ok_or_else(|| self.error(message))
    }

    fn error(&self, message: &'static str) -> JsonError {
        // Only ASCII bytes can mark errors inside a string. Outside strings,
        // the cursor is always at a scalar boundary.
        let end = self.source[self.offset..]
            .chars()
            .next()
            .map_or(self.offset, |scalar| self.offset + scalar.len_utf8());
        JsonError {
            range: self.offset..end,
            message,
        }
    }
}
