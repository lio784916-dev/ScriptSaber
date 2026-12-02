use std::ops::Range;

use crate::Diagnostic;

use super::{
    AnalysisDiagnostic, Block, Declaration, Reference, Scope, ValueType,
    expression::{Infer, Problem, Value},
    make_diagnostic, scope_context,
    token::{Token, TokenKind},
    visible,
};

#[derive(Default)]
pub(super) struct Document {
    pub declarations: Vec<Declaration>,
    pub references: Vec<Reference>,
    pub blocks: Vec<Block>,
    pub statements: Vec<Range<usize>>,
    issues: Vec<(Range<usize>, Problem)>,
}

impl Document {
    pub fn reconcile_strict(&mut self, strict: Diagnostic, source: &str, tokens: &[Token<'_>]) {
        let offset = strict.byte_offset;
        if scope_context(source, &self.blocks, offset).is_none()
            && self.blocks.iter().any(|block| {
                block
                    .ambiguous_at
                    .is_some_and(|start| start <= offset && offset <= block.body.end)
            })
        {
            return;
        }
        let index = tokens.partition_point(|token| token.range.end <= offset);
        let end = tokens
            .get(index)
            .filter(|token| token.range.start <= offset)
            .map_or(offset, |token| token.range.end);
        let problem = Problem::new(offset..end, strict.message);
        if let Some((_, previous)) = self.issues.iter_mut().find(|(statement, problem)| {
            statement.contains(&offset)
                || offset == statement.end && (problem.incomplete || statement.is_empty())
        }) {
            // The strict cursor can reach the next statement while seeking
            // punctuation. Keep the error at the end of the broken RHS.
            if !(previous.incomplete && offset >= previous.range.end) {
                *previous = problem;
            }
            return;
        }
        let statement = self
            .statements
            .iter()
            .rev()
            .find(|statement| statement.contains(&offset))
            .cloned()
            .unwrap_or(offset..offset);
        if offset > statement.start
            && let Some(binding) = self
                .declarations
                .iter_mut()
                .find(|binding| statement.contains(&binding.range.start))
            && binding.value_type != ValueType::Path2
        {
            binding.value_type = ValueType::Unknown;
            binding.value = None;
        }
        self.issues.push((statement, problem));
    }

    pub fn diagnostics(&mut self, source: &str) -> Vec<AnalysisDiagnostic> {
        self.issues.sort_by_key(|(_, problem)| problem.range.start);
        self.issues
            .drain(..)
            .filter_map(|(_, problem)| {
                problem
                    .message
                    .map(|message| make_diagnostic(source, problem.range, message))
            })
            .collect()
    }
}

struct Parser<'a, 's> {
    source: &'s str,
    tokens: Vec<&'a Token<'s>>,
    document: Document,
}

pub(super) fn parse<'s>(source: &'s str, tokens: &[Token<'s>]) -> Document {
    Parser {
        source,
        tokens: tokens
            .iter()
            .filter(|token| token.kind != TokenKind::Comment)
            .collect(),
        document: Document::default(),
    }
    .parse()
}

impl Parser<'_, '_> {
    fn parse(mut self) -> Document {
        let mut start = 0;
        while start < self.tokens.len() {
            if let Some((brace, scope)) = self.block_header(start) {
                start = self.block(brace, scope);
                continue;
            }
            let end = self.statement_end(start, self.tokens.len(), Scope::Global);
            let range = self.position(start)..self.position(end);
            self.document.statements.push(range.clone());
            if self.tokens[start].text == "let" {
                self.declaration(start, end, range, Scope::Global, None);
            } else if self.tokens[start].text == "param" {
                let default_end = (start + 3..end)
                    .find(|&i| self.word(i, "range"))
                    .unwrap_or(end);
                self.declaration(start, default_end, range, Scope::Global, None);
            } else {
                self.issue(
                    range,
                    Problem::new(
                        self.tokens[start].range.clone(),
                        "expected a top-level declaration or block",
                    ),
                );
            }
            start = end;
        }
        self.document
    }

    fn block(&mut self, brace: usize, scope: Option<Scope>) -> usize {
        let start = brace + 1;
        let (end, closed) = self.block_end(start);
        let owner = self.document.blocks.len();
        self.document.blocks.push(Block {
            body: self.tokens[brace].range.end..self.position(end),
            scope,
            ambiguous_at: None,
        });

        let mut incomplete = false;
        if let Some(scope) = scope {
            let mut cursor = start;
            let body_indentation = self.line_indentation(self.position(start));
            while cursor < end {
                if !closed && (incomplete || self.possible_global(cursor, scope, body_indentation))
                {
                    self.document.blocks[owner].ambiguous_at = Some(self.position(cursor));
                    break;
                }
                let next = self.statement_end(cursor, end, scope);
                let range = self.position(cursor)..self.position(next);
                self.document.statements.push(range.clone());
                match self.tokens[cursor].text {
                    "let" => incomplete = self.declaration(cursor, next, range, scope, Some(owner)),
                    "delete" if scope != Scope::Frame => {
                        self.delete(cursor, next, range, owner, scope)
                    }
                    "blade" | "grip" if scope == Scope::Frame => {
                        self.frame_update(cursor, next, range, owner, ValueType::FrameMesh, "mesh")
                    }
                    "trail" if scope == Scope::Frame => self.frame_update(
                        cursor,
                        next,
                        range,
                        owner,
                        ValueType::FrameTrail,
                        "trail",
                    ),
                    _ => self.issue(
                        range,
                        Problem::new(
                            self.tokens[cursor].range.clone(),
                            "expected a statement or the closing brace",
                        ),
                    ),
                }
                cursor = next;
            }
        }

        if !closed && (!incomplete || end != self.tokens.len()) {
            let at = self.position(end);
            self.issue(at..at, Problem::new(at..at, "expected a closing brace"));
        }
        end + usize::from(closed)
    }

    fn declaration(
        &mut self,
        start: usize,
        end: usize,
        statement: Range<usize>,
        scope: Scope,
        owner: Option<usize>,
    ) -> bool {
        let Some(name) = self
            .tokens
            .get(start + 1)
            .filter(|token| start + 1 < end && token.kind == TokenKind::Word)
            .copied()
        else {
            let problem = self.missing(start + 1, end, "expected a name after let");
            let incomplete = problem.incomplete;
            self.issue(statement, problem);
            return incomplete;
        };
        if self.document.declarations.iter().any(|binding| {
            binding.owner == owner
                && binding.name == name.text
                && visible(binding, owner, name.range.start)
        }) {
            self.issue(
                statement,
                Problem::new(
                    name.range.clone(),
                    format!("duplicate name '{}'", name.text),
                ),
            );
            return false;
        }

        let expression_start = (start + 3).min(end);
        let expression_end = self.tokens[end - 1].range.end;
        let tokens = &self.tokens[expression_start..end];
        let expression = tokens
            .first()
            .map_or(expression_end..expression_end, |first| {
                first.range.start..expression_end
            });
        let result = if start + 2 >= end || !self.symbol(start + 2, '=') {
            Err(self.missing(start + 2, end, "expected = after the declaration name"))
        } else if scope == Scope::Frame && name.text == "saber" {
            Err(Problem::new(
                name.range.clone(),
                "'saber' is reserved in on frame",
            ))
        } else {
            let mut infer = Infer::new(
                tokens,
                expression.end,
                scope,
                owner,
                &self.document.declarations,
            );
            let result = infer.finish();
            self.document.references.extend(infer.references);
            result.and_then(|value| check_bound_value(value, scope, expression.clone(), tokens))
        };
        let mut incomplete = false;
        let (value_type, value) = match result {
            Ok(value) => {
                if value.ty == ValueType::Path2 {
                    let mut problem = Problem::new(
                        expression.end..expression.end,
                        "expected .lineTo, .cubicTo, or .close",
                    );
                    problem.incomplete = true;
                    self.issue(statement, problem);
                }
                (value.ty, value.number)
            }
            Err(problem) => {
                incomplete = problem.incomplete;
                self.issue(statement, problem);
                (ValueType::Unknown, None)
            }
        };
        self.document.declarations.push(Declaration {
            name: name.text.to_owned(),
            range: name.range.clone(),
            expression,
            value_type,
            scope,
            deleted_at: None,
            owner,
            value,
        });
        incomplete
    }

    fn delete(
        &mut self,
        start: usize,
        end: usize,
        statement: Range<usize>,
        owner: usize,
        scope: Scope,
    ) {
        let Some(name) = self
            .tokens
            .get(start + 1)
            .filter(|token| start + 1 < end && token.kind == TokenKind::Word)
            .copied()
        else {
            self.issue(
                statement,
                self.missing(start + 1, end, "expected a mesh or trail name after delete"),
            );
            return;
        };
        let binding = self.document.declarations.iter_mut().rev().find(|binding| {
            binding.name == name.text
                && binding.owner == Some(owner)
                && visible(binding, Some(owner), name.range.start)
        });
        if let Some(binding) = binding
            && matches!(
                binding.value_type,
                ValueType::Mesh | ValueType::Trail | ValueType::Unknown
            )
        {
            self.document.references.push(Reference {
                range: name.range.clone(),
                declaration: binding.range.clone(),
            });
            binding.deleted_at = Some(name.range.end);
            if start + 2 < end {
                self.issue(
                    statement,
                    Problem::new(
                        self.tokens[start + 2].range.clone(),
                        "expected let, delete, or a closing brace",
                    ),
                );
            }
            return;
        }
        self.issue(
            statement,
            Problem::new(
                name.range.clone(),
                match scope {
                    Scope::Trail => format!("unknown trail '{}'", name.text),
                    _ => format!("unknown mesh '{}'", name.text),
                },
            ),
        );
    }

    fn frame_update(
        &mut self,
        start: usize,
        end: usize,
        statement: Range<usize>,
        owner: usize,
        expected: ValueType,
        kind: &str,
    ) {
        let mut infer = Infer::new(
            &self.tokens[start..end],
            self.tokens[end - 1].range.end,
            Scope::Frame,
            Some(owner),
            &self.document.declarations,
        );
        let result = infer.finish();
        self.document.references.extend(infer.references);
        match result {
            Ok(value) if value.ty == expected && self.word(start + 4, "color") => {}
            Ok(_) => self.issue(
                statement,
                Problem::new(
                    self.tokens[start].range.clone(),
                    format!("expected a frame {kind} color update"),
                ),
            ),
            Err(problem) => self.issue(statement, problem),
        }
    }

    fn issue(&mut self, statement: Range<usize>, problem: Problem) {
        self.document.issues.push((statement, problem));
    }

    fn missing(&self, token: usize, end: usize, message: &'static str) -> Problem {
        if token < end {
            Problem::new(self.tokens[token].range.clone(), message)
        } else {
            let at = self.tokens[end - 1].range.end;
            let mut problem = Problem::new(at..at, message);
            problem.incomplete = true;
            problem
        }
    }

    fn position(&self, index: usize) -> usize {
        self.tokens
            .get(index)
            .map_or(self.source.len(), |token| token.range.start)
    }

    fn symbol(&self, index: usize, symbol: char) -> bool {
        self.tokens
            .get(index)
            .is_some_and(|token| token.kind == TokenKind::Symbol(symbol))
    }

    fn word(&self, index: usize, word: &str) -> bool {
        self.tokens
            .get(index)
            .is_some_and(|token| token.kind == TokenKind::Word && token.text == word)
    }

    fn block_header(&self, index: usize) -> Option<(usize, Option<Scope>)> {
        let (brace, scope) = match self.tokens.get(index)?.text {
            "blade" => (index + 1, Some(Scope::Blade)),
            "grip" => (index + 1, Some(Scope::Grip)),
            "on" if self.word(index + 1, "frame") => (index + 2, Some(Scope::Frame)),
            "trail" => (index + 1, Some(Scope::Trail)),
            _ => return None,
        };
        self.symbol(brace, '{').then_some((brace, scope))
    }

    fn block_end(&self, start: usize) -> (usize, bool) {
        let mut nested = 0usize;
        for index in start..self.tokens.len() {
            match self.tokens[index].kind {
                TokenKind::Symbol('{') => nested += 1,
                TokenKind::Symbol('}') if nested == 0 => return (index, true),
                TokenKind::Symbol('}') => nested -= 1,
                _ if nested == 0 && self.block_header(index).is_some() => return (index, false),
                _ => {}
            }
        }
        (self.tokens.len(), false)
    }

    fn statement_end(&self, start: usize, limit: usize, scope: Scope) -> usize {
        let mut parentheses = 0usize;
        let mut braces = 0usize;
        for index in start + 1..limit {
            let token = self.tokens[index];
            let declaration_name = index == start + 1
                && matches!(self.tokens[start].text, "let" | "param" | "delete")
                && !self.let_header(index, limit);
            if braces == 0
                && ((scope == Scope::Global && self.block_header(index).is_some())
                    || (parentheses == 0 && scope == Scope::Global && self.symbol(index, '}'))
                    || (!declaration_name
                        && self.next_statement(index, limit, scope, parentheses == 0)))
            {
                return index;
            }
            match token.kind {
                TokenKind::Symbol('(') => parentheses += 1,
                TokenKind::Symbol(')') => parentheses = parentheses.saturating_sub(1),
                TokenKind::Symbol('{') => braces += 1,
                TokenKind::Symbol('}') => braces = braces.saturating_sub(1),
                _ => {}
            }
        }
        limit
    }

    fn next_statement(
        &self,
        index: usize,
        limit: usize,
        scope: Scope,
        at_statement_level: bool,
    ) -> bool {
        let next_word = index + 1 < limit && self.tokens[index + 1].kind == TokenKind::Word;
        let can_finish = matches!(
            self.tokens[index - 1].kind,
            TokenKind::Word | TokenKind::Number | TokenKind::Color | TokenKind::Symbol(')')
        );
        let partial = at_statement_level && can_finish && (next_word || index + 1 == limit);
        match self.tokens[index].text {
            "let" | "param" if scope == Scope::Global => self.let_header(index, limit) || partial,
            "let" => self.let_header(index, limit) || partial,
            "delete" if matches!(scope, Scope::Blade | Scope::Grip | Scope::Trail) => {
                (next_word && !self.let_header(index + 1, limit)) || partial
            }
            "blade" | "grip" if scope == Scope::Frame => {
                self.symbol(index + 1, '.') && self.symbol(index + 3, '.')
            }
            _ => false,
        }
    }

    fn let_header(&self, index: usize, limit: usize) -> bool {
        index + 2 < limit
            && (self.word(index, "let") || self.word(index, "param"))
            && self.tokens[index + 1].kind == TokenKind::Word
            && self.symbol(index + 2, '=')
    }

    fn possible_global(&self, index: usize, scope: Scope, body_indentation: Option<usize>) -> bool {
        if scope == Scope::Frame || !self.word(index, "let") {
            return false;
        }
        let dedented = self
            .line_indentation(self.position(index))
            .zip(body_indentation)
            .is_some_and(|(current, body)| current < body);
        let first = self.tokens.get(index + 3);
        if dedented {
            // A dedented declaration may follow an omitted brace. Mesh and
            // path constructors are only valid in a named block.
            let local_call = first
                .is_some_and(|token| matches!(token.text, "path2" | "box" | "cylinder"))
                && self.symbol(index + 4, '(');
            let extrusion = self.symbol(index + 4, '.') && self.word(index + 5, "extrude");
            return !local_call && !extrusion;
        }
        first.is_some_and(|first| first.kind == TokenKind::Color)
            || self.word(index + 3, "material") && self.symbol(index + 4, '(')
            || self.word(index + 3, "matcap") && self.symbol(index + 4, '(')
            || self.word(index + 3, "texture") && self.symbol(index + 4, '.')
    }

    fn line_indentation(&self, offset: usize) -> Option<usize> {
        let prefix = self.source[..offset]
            .strip_prefix('\u{feff}')
            .unwrap_or(&self.source[..offset]);
        let line = prefix.rsplit(['\r', '\n']).next().unwrap_or("");
        line.bytes()
            .all(|byte| matches!(byte, b' ' | b'\t'))
            .then_some(line.len())
    }
}

fn check_bound_value(
    value: Value,
    scope: Scope,
    range: Range<usize>,
    tokens: &[&Token<'_>],
) -> Result<Value, Problem> {
    let head = |index| tokens.get(index).map(|token: &&Token<'_>| token.text);
    let constructor = |name| head(0) == Some(name) && head(1) == Some("(");
    let allowed = match scope {
        Scope::Global => match value.ty {
            ValueType::Material => constructor("material"),
            ValueType::MatCap => constructor("matcap"),
            ValueType::Color => matches!(tokens, [token] if token.kind == TokenKind::Color),
            ValueType::Noise | ValueType::ColorTexture | ValueType::NormalTexture => {
                matches!(tokens.first(), Some(token) if token.kind == TokenKind::Word)
            }
            ValueType::Number(_) => true,
            _ => false,
        },
        Scope::Blade | Scope::Grip => match value.ty {
            ValueType::Number(_) => true,
            ValueType::Path2 | ValueType::ClosedPath2 => constructor("path2"),
            ValueType::Mesh => {
                constructor("box")
                    || constructor("cylinder")
                    || (head(1) == Some(".") && head(2) == Some("extrude") && head(3) == Some("("))
            }
            _ => false,
        },
        Scope::Trail => value.ty == ValueType::Trail,
        Scope::Frame => matches!(value.ty, ValueType::Number(_)),
    };
    if allowed {
        Ok(value)
    } else {
        Err(Problem::new(
            range,
            format!("{} cannot be bound in this scope", value.ty.label()),
        ))
    }
}
