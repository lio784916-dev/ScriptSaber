use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use scriptsaber_model::{ParameterDefinition, ValueType, catalog::mesh_constructor};

use scriptsaber_lang::{
    Diagnostic,
    editor::{
        ParameterAdjustment, Token, TokenKind, adjusted_parameter_values, object_prefix,
        parameter_at, recover_adjustment_entry, token_span, without_trivia,
    },
};
use scriptsaber_model::catalog::{ADJUSTMENT_FIELDS, frame_reserved};

use super::{
    AnalysisDiagnostic, Block, Declaration, EditableLiteral, Reference, Scope,
    expression::{Infer, Problem, Value},
    make_diagnostic, scope_context, visible,
};

#[derive(Default)]
pub(super) struct Document {
    pub declarations: Vec<Declaration>,
    pub references: Vec<Reference>,
    pub editable_literals: Vec<EditableLiteral>,
    pub blocks: Vec<Block>,
    pub statements: Vec<Range<usize>>,
    issues: Vec<(Range<usize>, Problem)>,
}

impl Document {
    pub fn reconcile_strict(&mut self, strict: Diagnostic, source: &str, tokens: &[Token<'_>]) {
        if let Some(range) = strict.explicit_span() {
            if !self.issues.iter().any(|(_, problem)| {
                problem.range == range && problem.message.as_deref() == Some(&strict.message)
            }) {
                self.issues
                    .push((range.clone(), Problem::new(range, strict.message)));
            }
            return;
        }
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
        // A zero-width recovery boundary belongs to the preceding unclosed block.
        if self
            .issues
            .iter()
            .any(|(boundary, _)| *boundary == (statement.start..statement.start))
        {
            return;
        }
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
    parameters: HashMap<&'s str, (Range<usize>, Option<ParameterDefinition>)>,
    parameter_adjustments: Vec<(Range<usize>, ParameterAdjustment<'s>)>,
    adjusted_values: HashMap<&'s str, f64>,
}

pub(super) fn parse<'s>(source: &'s str, tokens: &[Token<'s>]) -> Document {
    Parser {
        source,
        tokens: tokens
            .iter()
            .filter(|token| token.kind != TokenKind::Comment)
            .collect(),
        document: Document::default(),
        parameters: HashMap::new(),
        parameter_adjustments: Vec::new(),
        adjusted_values: adjusted_parameter_values(source),
    }
    .parse()
}

impl Parser<'_, '_> {
    fn parse(mut self) -> Document {
        let mut start = 0;
        let mut has_metadata = false;
        let mut has_adjust = false;
        while start < self.tokens.len() {
            if let TokenKind::Metadata { object_at } = self.tokens[start].kind {
                let range = self.tokens[start].range.clone();
                self.document.blocks.push(Block {
                    body: range.start..if range.end == self.source.len() {
                        range.end
                    } else {
                        range.end - 1
                    },
                    scope: None,
                    ambiguous_at: None,
                    parent: None,
                    receiver: None,
                });
                if has_metadata {
                    let keyword = range.start..range.start + "meta".len();
                    self.issue(range, Problem::new(keyword, "duplicate `meta` block"));
                } else if let Err(error) = object_prefix(&self.source[object_at..]) {
                    let error_span = object_at + error.range.start..object_at + error.range.end;
                    self.issue(range, Problem::new(error_span, error.message));
                }
                has_metadata = true;
                start += 1;
                continue;
            }
            if let Some((brace, scope)) = self.block_header(start) {
                if scope == Scope::Particles
                    && self
                        .document
                        .blocks
                        .iter()
                        .any(|b| b.scope == Some(Scope::Particles))
                {
                    let keyword = self.tokens[start].range.clone();
                    self.issue(
                        keyword.clone(),
                        Problem::new(keyword, "duplicate `particles` block"),
                    );
                }
                if scope == Scope::Adjust {
                    if has_adjust {
                        let keyword = self.tokens[start].range.clone();
                        self.issue(
                            keyword.clone(),
                            Problem::new(keyword, "duplicate `adjust` block"),
                        );
                    }
                    has_adjust = true;
                    start = self.adjust_block(brace);
                } else {
                    start = self.block(brace, scope, self.tokens.len(), None, None);
                }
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
            } else if self.tokens[start].text == "meta" {
                let keyword = self.tokens[start].range.clone();
                if has_metadata {
                    self.issue(range, Problem::new(keyword, "duplicate `meta` block"));
                } else {
                    let tail = without_trivia(&self.source[keyword.end..]);
                    let at = self.source.len() - tail.len();
                    let end = at + tail.chars().next().map_or(0, char::len_utf8);
                    self.issue(
                        range,
                        Problem::new(at..end, "expected a JSON object after `meta`"),
                    );
                }
                has_metadata = true;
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
        for (statement, adjustment) in std::mem::take(&mut self.parameter_adjustments) {
            let parameter = self.parameters.get(adjustment.name);
            if let Some((range, _)) = parameter {
                self.document.references.push(Reference {
                    range: adjustment.name_span.clone(),
                    declaration: range.clone(),
                });
            }
            let declaration = parameter.and_then(|(_, parameter)| parameter.as_ref());
            if (parameter.is_none() || declaration.is_some())
                && let Err(error) = adjustment.resolve(self.source, declaration)
            {
                let span = error.explicit_span().expect("adjustment error has a span");
                self.issue(statement, Problem::new(span, error.message));
            }
        }
        self.document
            .references
            .sort_by_key(|reference| reference.range.start);
        self.document
    }

    fn adjust_block(&mut self, brace: usize) -> usize {
        let start = brace + 1;
        let limit = self.tokens.len();
        let end = (start..limit)
            .find(|&index| {
                self.symbol(index, '}')
                    || self.block_header(index).is_some()
                    || matches!(self.tokens[index].kind, TokenKind::Metadata { .. })
                    || self.word(index, "meta") && self.symbol(index + 1, '{')
                    || (self.word(index, "param") || self.word(index, "let"))
                        && self.let_header(index, limit)
            })
            .unwrap_or(limit);
        self.document.blocks.push(Block {
            body: self.tokens[brace].range.end..self.position(end),
            scope: Some(Scope::Adjust),
            ambiguous_at: None,
            parent: None,
            receiver: None,
        });

        let mut keys = HashSet::new();
        let mut cursor = start;
        while cursor < end {
            let key_end = self.adjustment_key_end(cursor, end);
            let next = (key_end..end)
                .find(|&index| self.starts_adjustment(index, end))
                .unwrap_or(end);
            let at = self.position(cursor);
            let entry = at..self.tokens[next - 1].range.end;
            let statement = at..self.position(next);
            self.document.statements.push(statement.clone());
            let key = self.tokens[cursor].text;
            let name = (key_end == cursor + 3).then(|| self.tokens[cursor + 2].text);
            if self.symbol(key_end, '=') && !keys.insert((key, name)) {
                let span = at..self.tokens[key_end - 1].range.end;
                self.issue(statement, Problem::new(span, "duplicate adjustment key"));
            } else {
                let value_tokens = &self.tokens[(key_end + 1).min(next)..next];
                let parsed = recover_adjustment_entry(self.source, entry.clone());
                if parsed.is_ok() {
                    Self::record_value_literals(
                        &mut self.document.editable_literals,
                        value_tokens,
                        Scope::Adjust,
                    );
                }
                match parsed {
                    Ok(Some(parameter)) => self.parameter_adjustments.push((statement, parameter)),
                    Ok(None) => {}
                    Err(error) => {
                        let span = error.explicit_span().unwrap_or_else(|| {
                            token_span(&self.source[..entry.end], error.byte_offset)
                        });
                        let mut problem = Problem::new(span, error.message);
                        problem.incomplete = error.byte_offset == entry.end;
                        self.issue(statement, problem);
                    }
                }
            }
            cursor = next;
        }
        let closed = self.symbol(end, '}');
        if !closed {
            let at = self.position(end);
            self.issue(at..at, Problem::new(at..at, "expected a closing brace"));
        }
        end + usize::from(closed)
    }

    fn adjustment_key_end(&self, index: usize, end: usize) -> usize {
        if self.word(index, "param") && index + 1 < end && self.symbol(index + 1, '.') {
            let after_dot = index + 2;
            after_dot
                + usize::from(after_dot < end && self.tokens[after_dot].kind == TokenKind::Word)
        } else {
            index + 1
        }
    }

    fn starts_adjustment(&self, index: usize, end: usize) -> bool {
        let token = self.tokens[index];
        if token.kind != TokenKind::Word || self.symbol(index - 1, '.') {
            return false;
        }
        if self.symbol(self.adjustment_key_end(index, end), '=') {
            return true;
        }
        // A partially typed key can follow a complete value.
        let previous = self.tokens[index - 1];
        previous.range.end < token.range.start
            && (matches!(
                previous.kind,
                TokenKind::Number | TokenKind::Color | TokenKind::Symbol(')')
            ) || matches!(previous.text, "true" | "false"))
            && ("param".starts_with(token.text)
                || ADJUSTMENT_FIELDS
                    .iter()
                    .any(|(key, _)| key.starts_with(token.text)))
    }

    fn block(
        &mut self,
        brace: usize,
        scope: Scope,
        limit: usize,
        parent: Option<usize>,
        receiver: Option<ValueType>,
    ) -> usize {
        let start = brace + 1;
        let (end, closed) = self.block_end(start, limit);
        let owner = self.document.blocks.len();
        self.document.blocks.push(Block {
            body: self.tokens[brace].range.end..self.position(end),
            scope: Some(scope),
            ambiguous_at: None,
            parent,
            receiver,
        });

        let mut incomplete = false;
        {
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
                    "let" if scope == Scope::Frame => {
                        incomplete = self.declaration(cursor, next, range, scope, Some(owner));
                    }
                    "let" => incomplete = self.part_declaration(cursor, next, range, scope, owner),
                    "event" if scope != Scope::Frame => {
                        incomplete = self.declaration(cursor, next, range, scope, Some(owner));
                    }
                    "delete" if scope != Scope::Frame => {
                        self.delete(cursor, next, range, owner, scope)
                    }
                    "self" if scope == Scope::Frame => {
                        self.frame_update(cursor, next, range, owner)
                    }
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

    fn part_declaration(
        &mut self,
        start: usize,
        end: usize,
        statement: Range<usize>,
        scope: Scope,
        owner: usize,
    ) -> bool {
        if scope == Scope::Particles
            && self
                .document
                .declarations
                .iter()
                .filter(|d| {
                    d.owner == Some(owner)
                        && d.value_type == ValueType::Particle
                        && d.deleted_at.is_none()
                })
                .count()
                >= scriptsaber_model::MAX_PARTICLE_EMITTERS
        {
            self.issue(
                statement.clone(),
                Problem::new(
                    self.tokens[start].range.clone(),
                    "too many live particle emitters",
                ),
            );
        }
        let handler = (start + 4..end.saturating_sub(1))
            .find(|&index| self.symbol(index, '.') && self.word(index + 1, "onFrame"));
        let Some(suffix) = handler else {
            return self.declaration(start, end, statement, scope, Some(owner));
        };
        let incomplete = self.declaration(start, suffix, statement.clone(), scope, Some(owner));
        let binding = self.document.declarations.last().filter(|binding| {
            binding.range == self.tokens[start + 1].range && binding.owner == Some(owner)
        });
        let receiver = match binding.map(|binding| binding.value_type) {
            Some(ValueType::Mesh) => ValueType::FrameMesh,
            Some(ValueType::Particle) => ValueType::FrameParticle,
            Some(ValueType::Trail) if !self.word(start + 3, "stock") => ValueType::FrameTrail,
            Some(ValueType::Unknown) | None => return incomplete,
            _ => {
                self.issue(
                    statement,
                    Problem::new(
                        self.tokens[suffix + 1].range.clone(),
                        "`.onFrame` requires a mesh, plane, or line",
                    ),
                );
                return false;
            }
        };
        let brace = suffix + 2;
        if brace >= end || !self.symbol(brace, '{') {
            self.issue(
                statement,
                self.missing(brace, end, "expected `{` after `.onFrame`"),
            );
            return true;
        }
        self.document
            .declarations
            .last_mut()
            .expect("handler owner")
            .on_frame = true;
        self.block(brace, Scope::Frame, end, Some(owner), Some(receiver));
        false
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

        let event = self.word(start, "event");
        let expression_start = (start + if event { 4 } else { 3 }).min(end);
        let expression_end = self.tokens[end - 1].range.end;
        let tokens = &self.tokens[expression_start..end];
        let expression = tokens
            .first()
            .map_or(expression_end..expression_end, |first| {
                first.range.start..expression_end
            });
        let has_when = event && start + 3 < end && self.word(start + 3, "when");
        let (expression_scope, expression_owner) = if has_when {
            let index = self.document.blocks.len();
            let body_start = self.tokens[start + 3].range.end;
            let boundary = self.position(end);
            let body_end = if end < self.tokens.len() && !self.symbol(end, '}') {
                boundary
                    - self.source[..boundary]
                        .chars()
                        .next_back()
                        .map_or(0, char::len_utf8)
            } else {
                boundary
            };
            self.document.blocks.push(Block {
                body: body_start..body_end.max(body_start),
                scope: Some(Scope::Condition),
                ambiguous_at: None,
                parent: owner,
                receiver: None,
            });
            (Scope::Condition, Some(index))
        } else {
            (scope, owner)
        };
        let parameter = scope == Scope::Global && self.word(start, "param");
        let result = if start + 2 >= end || !self.symbol(start + 2, '=') {
            Err(self.missing(start + 2, end, "expected = after the declaration name"))
        } else if parameter {
            let source = &self.source[..statement.end];
            let parsed = parameter_at(source, statement.start);
            Self::record_value_literals(
                &mut self.document.editable_literals,
                tokens,
                Scope::Global,
            );
            if end < self.tokens.len()
                && self.tokens[end].range.start < statement.end
                && self.word(end, "range")
            {
                let tuples = self.tokens[end..]
                    .iter()
                    .copied()
                    .take_while(|token| token.range.start < statement.end && token.text != "label")
                    .collect::<Vec<_>>();
                for tuple in tuples.split(|token| token.text == "step") {
                    if tuple.len() >= 3 && tuple[tuple.len() - 1].text == ")" {
                        let start = usize::from(tuple[0].text == "range") + 1;
                        let arguments = &tuple[start..tuple.len() - 1];
                        for value in arguments.split(|token| token.text == ",") {
                            Self::record_value_literals(
                                &mut self.document.editable_literals,
                                value,
                                Scope::Global,
                            );
                        }
                    }
                }
            }
            self.parameters.insert(
                name.text,
                (name.range.clone(), parsed.as_ref().ok().cloned()),
            );
            parsed
                .map(|definition| Value {
                    ty: ValueType::Number(definition.dimension),
                    number: Some(definition.default),
                })
                .map_err(|error| {
                    let span = error
                        .explicit_span()
                        .unwrap_or_else(|| token_span(source, error.byte_offset));
                    let mut problem = Problem::new(span, error.message);
                    problem.incomplete = error.byte_offset == source.len();
                    problem
                })
        } else if event && !has_when {
            Err(self.missing(
                start + 3,
                end,
                "expected `when` after the event declaration",
            ))
        } else if (scope == Scope::Frame || event) && frame_reserved(name.text) {
            Err(Problem::new(
                name.range.clone(),
                format!("`{}` is reserved", name.text),
            ))
        } else {
            let mut infer = Infer::new(
                tokens,
                expression.end,
                expression_scope,
                expression_owner,
                &self.document.declarations,
                &self.document.blocks,
            );
            let result = infer.finish();
            self.document.references.extend(infer.references);
            self.document
                .editable_literals
                .extend(infer.editable_literals);
            for (index, end) in infer.consumed_meshes {
                self.document.declarations[index].deleted_at = Some(end);
            }
            result.and_then(|value| {
                let value = check_bound_value(value, expression_scope, expression.clone(), tokens)?;
                if event {
                    Ok(Value::typed(ValueType::EventHistory))
                } else {
                    Ok(value)
                }
            })
        };
        let mut incomplete = false;
        let (value_type, value) = match result {
            Ok(value) => {
                let number = if parameter {
                    self.adjusted_values
                        .get(name.text)
                        .copied()
                        .or(value.number)
                } else {
                    value.number
                };
                (value.ty, number)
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
            on_frame: false,
            owner,
            value,
            parameter,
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
                ValueType::Mesh | ValueType::Trail | ValueType::Particle | ValueType::Unknown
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
                    Scope::Particles => format!("unknown particle emitter {}", name.text),
                    Scope::Trail => format!("unknown trail '{}'", name.text),
                    _ => format!("unknown mesh '{}'", name.text),
                },
            ),
        );
    }

    fn record_value_literals(
        literals: &mut Vec<EditableLiteral>,
        tokens: &[&Token<'_>],
        scope: Scope,
    ) {
        let Some(last) = tokens.last() else { return };
        let mut infer = Infer::new(tokens, last.range.end, scope, None, &[], &[]);
        let _ = infer.finish();
        literals.extend(infer.editable_literals);
    }

    fn frame_update(&mut self, start: usize, end: usize, statement: Range<usize>, owner: usize) {
        let mut infer = Infer::new(
            &self.tokens[start..end],
            self.tokens[end - 1].range.end,
            Scope::Frame,
            Some(owner),
            &self.document.declarations,
            &self.document.blocks,
        );
        let result = infer.finish();
        self.document.references.extend(infer.references);
        self.document
            .editable_literals
            .extend(infer.editable_literals);
        match result {
            Ok(_) if self.word(start + 2, "color") || self.word(start + 2, "rate") => {}
            Ok(_) => self.issue(
                statement,
                Problem::new(
                    self.tokens[start].range.clone(),
                    "expected `self.color(...)`",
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

    fn block_header(&self, index: usize) -> Option<(usize, Scope)> {
        let (brace, scope) = match self.tokens.get(index)?.text {
            "blade" => (index + 1, Scope::Blade),
            "grip" => (index + 1, Scope::Grip),
            "particles" => (index + 1, Scope::Particles),
            "trail" => (index + 1, Scope::Trail),
            "adjust" => (index + 1, Scope::Adjust),
            _ => return None,
        };
        self.symbol(brace, '{').then_some((brace, scope))
    }

    fn block_end(&self, start: usize, limit: usize) -> (usize, bool) {
        let mut nested = 0usize;
        let mut handler = false;
        for index in start..limit {
            if nested == 1 && handler && self.starts_part_statement(index, limit) {
                nested = 0;
                handler = false;
            }
            match self.tokens[index].kind {
                TokenKind::Symbol('{') => {
                    if nested == 0 {
                        handler = self.word(index.saturating_sub(1), "onFrame")
                            && self.symbol(index.saturating_sub(2), '.');
                    }
                    nested += 1;
                }
                TokenKind::Symbol('}') if nested == 0 => return (index, true),
                TokenKind::Symbol('}') => nested -= 1,
                _ if self.block_header(index).is_some() => return (index, false),
                _ => {}
            }
        }
        (limit, false)
    }

    fn statement_end(&self, start: usize, limit: usize, scope: Scope) -> usize {
        let mut parentheses = 0usize;
        let mut braces = 0usize;
        let mut handler = false;
        for index in start + 1..limit {
            if braces == 1 && handler && self.starts_part_statement(index, limit) {
                return index;
            }
            let token = self.tokens[index];
            let declaration_name = index == start + 1
                && matches!(
                    self.tokens[start].text,
                    "let" | "param" | "event" | "delete"
                )
                && !self.let_header(index, limit);
            if braces == 0
                && ((scope == Scope::Global
                    && (self.block_header(index).is_some()
                        || matches!(token.kind, TokenKind::Metadata { .. })))
                    || (parentheses == 0 && scope == Scope::Global && self.symbol(index, '}'))
                    || (!declaration_name
                        && self.next_statement(index, limit, scope, parentheses == 0)))
            {
                return index;
            }
            match token.kind {
                TokenKind::Symbol('(') => parentheses += 1,
                TokenKind::Symbol(')') => parentheses = parentheses.saturating_sub(1),
                TokenKind::Symbol('{') => {
                    if braces == 0 {
                        handler = scope != Scope::Frame
                            && self.word(index - 1, "onFrame")
                            && self.symbol(index.saturating_sub(2), '.');
                    }
                    braces += 1;
                }
                TokenKind::Symbol('}') => braces = braces.saturating_sub(1),
                _ => {}
            }
        }
        limit
    }

    fn starts_part_statement(&self, index: usize, limit: usize) -> bool {
        self.word(index, "event") && self.let_header(index, limit)
            || self.word(index, "delete")
                && self
                    .tokens
                    .get(index + 1)
                    .is_some_and(|next| next.kind == TokenKind::Word)
            || self.word(index, "let")
                && self.let_header(index, limit)
                && ((self.tokens.get(index + 3).is_some_and(|head| {
                    matches!(head.text, "path2" | "plane" | "line" | "point" | "sphere")
                        || mesh_constructor(head.text).is_some()
                }) && self.symbol(index + 4, '('))
                    || (self.symbol(index + 4, '.')
                        && (self.word(index + 5, "extrude") || self.word(index + 5, "lathe"))
                        && self.symbol(index + 6, '(')))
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
            TokenKind::Word | TokenKind::Number | TokenKind::Color | TokenKind::Symbol(')' | '}')
        );
        let partial = at_statement_level && can_finish && (next_word || index + 1 == limit);
        match self.tokens[index].text {
            "let" | "param" if scope == Scope::Global => self.let_header(index, limit) || partial,
            "let" => self.let_header(index, limit) || partial,
            "delete"
                if matches!(
                    scope,
                    Scope::Blade | Scope::Grip | Scope::Trail | Scope::Particles
                ) =>
            {
                (next_word && !self.let_header(index + 1, limit)) || partial
            }
            "event"
                if matches!(
                    scope,
                    Scope::Blade | Scope::Grip | Scope::Trail | Scope::Particles
                ) =>
            {
                at_statement_level && (self.let_header(index, limit) || partial)
            }
            "self" if scope == Scope::Frame => self.symbol(index + 1, '.'),
            _ => false,
        }
    }

    fn let_header(&self, index: usize, limit: usize) -> bool {
        index + 2 < limit
            && (self.word(index, "let") || self.word(index, "param") || self.word(index, "event"))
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
            // Constructors exclusive to a part cannot start a global declaration.
            return !self.starts_part_statement(index, self.tokens.len());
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
                (head(1) == Some("(") && head(0).and_then(mesh_constructor).is_some())
                    || (head(1) == Some(".")
                        && matches!(head(2), Some("extrude" | "lathe"))
                        && head(3) == Some("("))
            }
            _ => false,
        },
        Scope::Particles => {
            value.ty == ValueType::Particle
                && head(0)
                    .and_then(scriptsaber_model::catalog::particle_source)
                    .is_some()
        }
        Scope::Trail => value.ty == ValueType::Trail,
        Scope::Adjust => false,
        Scope::Frame => matches!(
            value.ty,
            ValueType::Number(_) | ValueType::Color | ValueType::Event | ValueType::Bool
        ),
        Scope::Condition => value.ty == ValueType::Bool,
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
