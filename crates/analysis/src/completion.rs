//! Context-sensitive completions and argument hints for authoring source.

use scriptsaber_lang::editor::EventHistory as HistoryOrigin;

use std::ops::Range;

use scriptsaber_model::{
    Binary, Dimension, ValueType,
    ValueType::{
        ClosedPath2, Color, ColorTexture, Context, Event, EventHistory, Events, FrameMesh,
        FrameParticle, FrameTrail, Material, Mesh, Noise, NormalTexture, Number, Particle, Path2,
        TextureNamespace, Trail,
    },
    catalog::{OPERATIONS, Operation, ParameterForm, ParameterHint, mesh_constructor, operation},
};

use scriptsaber_lang::editor::{Token, TokenKind, recover_adjustment_entry};
use scriptsaber_model::catalog::ADJUSTMENT_FIELDS;

use super::{Analysis, Scope};

/// A completion that inserts text into the source document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionCandidate {
    pub label: String,
    pub insert_text: String,
    /// Half-open UTF-8 range in the analyzed source to replace with `insert_text`.
    pub replacement: Range<usize>,
    pub kind: CompletionKind,
    pub value_type: ValueType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Operation,
    Binding,
    Parameter,
    Value,
    Unit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Completion {
    pub candidates: Vec<CompletionCandidate>,
    pub signature: Option<SignatureHelp>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignatureHelp {
    pub operation: &'static str,
    pub parameters: &'static [ParameterHint],
    /// Zero-based index in `parameters`, if the containing argument can be identified.
    pub active_parameter: Option<usize>,
}

impl Analysis<'_> {
    /// Returns suggestions and the enclosing call's argument hints at a UTF-8 byte offset.
    pub fn complete(&self, offset: usize) -> Completion {
        let Some(scope) = self.scope_at(offset) else {
            return Completion::default();
        };
        let nearby = self
            .tokens
            .partition_point(|token| token.range.end < offset);
        let touches_cursor = || {
            self.tokens[nearby..]
                .iter()
                .take_while(|token| token.range.start <= offset)
        };
        if touches_cursor()
            .any(|token| token.kind == TokenKind::Comment && token.range.start < offset)
        {
            return Completion::default();
        }
        if scope == Scope::Adjust {
            return self.complete_adjustment(offset);
        }

        let start = self.statement_start(offset);
        let edited = touches_cursor().find(|token| {
            matches!(token.kind, TokenKind::Word | TokenKind::Number) && start <= token.range.start
        });
        let replacement = edited.map_or(offset..offset, |token| token.range.clone());
        let prefix = &self.source()[replacement.start..offset];
        let first = self
            .tokens
            .partition_point(|token| token.range.start < start);
        let tokens: Vec<_> = self.tokens[first..]
            .iter()
            .take_while(|token| token.range.end <= replacement.start)
            .filter(|token| token.kind != TokenKind::Comment)
            .collect();
        let mut candidates = Candidates {
            replacement,
            prefix,
            results: Vec::new(),
        };
        let call = self.active_call(&tokens, scope);
        let active_parameter = call
            .as_ref()
            .and_then(|call| call.active_parameter(&tokens, prefix));
        let signature = call.as_ref().map(|call| SignatureHelp {
            operation: call.operation.name,
            parameters: call.operation.parameters,
            active_parameter,
        });

        if scope == Scope::Global && tokens.is_empty() {
            candidates.push(
                "particles",
                "particles { }",
                CompletionKind::Operation,
                ValueType::Unknown,
            );
            candidates.push(
                "adjust",
                "adjust { }",
                CompletionKind::Operation,
                ValueType::Unknown,
            );
        } else if tokens.last().is_some_and(|token| token.text == ".") {
            let receiver = if scope == Scope::Particles
                && tokens
                    .iter()
                    .rev()
                    .nth(1)
                    .is_some_and(|t| t.text == "events")
            {
                Events
            } else {
                self.receiver_type(&tokens, tokens.len() - 1)
            };
            self.member_candidates(scope, receiver, &mut candidates);
            if matches!(
                (scope, receiver),
                (Scope::Blade | Scope::Grip, Mesh)
                    | (Scope::Trail, Trail)
                    | (Scope::Particles, Particle)
            ) && tokens
                .iter()
                .rev()
                .nth(1)
                .is_none_or(|token| token.text != "stock")
            {
                candidates.push(
                    "onFrame",
                    "onFrame { }",
                    CompletionKind::Operation,
                    receiver,
                );
            }
        } else if matches!(
            scope,
            Scope::Blade | Scope::Grip | Scope::Trail | Scope::Particles
        ) && matches!(tokens.as_slice(), [word] if word.text == "delete")
        {
            let expected = if scope == Scope::Particles {
                Particle
            } else if scope == Scope::Trail {
                Trail
            } else {
                Mesh
            };
            for declaration in self.visible_declarations(candidates.replacement.start) {
                if declaration.scope == scope && declaration.value_type == expected {
                    candidates.push(
                        &declaration.name,
                        &declaration.name,
                        CompletionKind::Binding,
                        expected,
                    );
                }
            }
        } else if let Some(call) = &call {
            self.argument_candidates(
                call,
                active_parameter,
                &tokens,
                edited,
                offset,
                &mut candidates,
            );
        } else if tokens.is_empty()
            && matches!(
                scope,
                Scope::Blade | Scope::Grip | Scope::Trail | Scope::Particles
            )
        {
            candidates.push("event", "event ", CompletionKind::Operation, EventHistory);
        } else if matches!(tokens.as_slice(), [keyword, _, equals] if keyword.text == "event" && equals.text == "=")
            && matches!(
                scope,
                Scope::Blade | Scope::Grip | Scope::Trail | Scope::Particles
            )
        {
            candidates.push(
                "when",
                "when ",
                CompletionKind::Operation,
                ValueType::Unknown,
            );
        } else if scope.is_frame_expression() {
            if scope == Scope::Frame && tokens.is_empty() {
                candidates.push("self", "self", CompletionKind::Value, ValueType::Unknown);
            }
            let expression_slot = tokens.last().is_some_and(|token| {
                matches!(token.text, "=" | "when" | "(" | "!" | "{")
                    || Binary::at(token.text).is_some_and(|op| op.text() == token.text)
            });
            if expression_slot {
                candidates.push("events", "events", CompletionKind::Value, Events);
                for word in ["if", "match"] {
                    candidates.push(word, word, CompletionKind::Operation, ValueType::Unknown);
                }
                for value in ["true", "false"] {
                    candidates.push(value, value, CompletionKind::Value, ValueType::Bool);
                }
                if scope == Scope::Frame {
                    candidates.push(
                        "saber.speed",
                        "saber.speed",
                        CompletionKind::Value,
                        Number(Dimension::Speed),
                    );
                    candidates.push("mix", "mix", CompletionKind::Operation, Color);
                }
                for declaration in self.visible_declarations(offset) {
                    let ty = declaration.value_type;
                    if matches!(ty, Number(d) if d.usable_in_frame())
                        || matches!(ty, Color | Event | ValueType::Bool)
                        || (ty == EventHistory
                            && HistoryOrigin::Author
                                .access_error(scope == Scope::Condition)
                                .is_none())
                    {
                        candidates.push(
                            &declaration.name,
                            &declaration.name,
                            CompletionKind::Binding,
                            ty,
                        );
                    }
                }
            }
        } else if matches!(tokens.as_slice(), [keyword, _, equals] if keyword.text == "let" && equals.text == "=")
        {
            for operation in (if scope == Scope::Particles {
                scriptsaber_model::catalog::PARTICLE_SOURCES
            } else {
                OPERATIONS
            })
            .iter()
            .filter(|operation| {
                is_constructor(operation.name, scope) && operation.receiver.is_none()
            }) {
                candidates.push(
                    operation.name,
                    operation.name,
                    CompletionKind::Operation,
                    operation.result,
                );
            }
            if scope == Scope::Global {
                candidates.push(
                    "texture",
                    "texture",
                    CompletionKind::Value,
                    TextureNamespace,
                );
            }
            if scope == Scope::Trail {
                candidates.push("stock", "stock", CompletionKind::Value, Trail);
            }
            for declaration in self.visible_declarations(candidates.replacement.start) {
                let valid = match scope {
                    Scope::Global => matches!(
                        declaration.value_type,
                        Noise | ColorTexture | NormalTexture | Number(_)
                    ),
                    Scope::Blade | Scope::Grip => {
                        matches!(declaration.value_type, Path2 | ClosedPath2 | Number(_))
                    }
                    Scope::Trail | Scope::Particles | Scope::Adjust => false,
                    Scope::Frame | Scope::Condition => false,
                };
                if valid {
                    candidates.push(
                        &declaration.name,
                        &declaration.name,
                        CompletionKind::Binding,
                        declaration.value_type,
                    );
                }
            }
        }
        candidates.results.sort_by(|a, b| a.label.cmp(&b.label));
        Completion {
            candidates: candidates.results,
            signature,
        }
    }

    fn complete_adjustment(&self, offset: usize) -> Completion {
        let tokens = self
            .statement_at(offset)
            .map_or_else(Vec::new, |statement| {
                let start = self
                    .tokens
                    .partition_point(|token| token.range.start < statement.start);
                self.tokens[start..]
                    .iter()
                    .take_while(|token| token.range.start < statement.end)
                    .filter(|token| token.kind != TokenKind::Comment)
                    .collect()
            });
        let parameter = tokens.first().is_some_and(|token| token.text == "param")
            && tokens.get(1).is_some_and(|token| token.text == ".");
        let key_end = if parameter {
            2 + usize::from(
                tokens
                    .get(2)
                    .is_some_and(|token| token.kind == TokenKind::Word),
            )
        } else {
            1
        };
        let equals = tokens.get(key_end).filter(|token| token.text == "=");
        if equals.is_some_and(|token| token.range.end <= offset) {
            let values = &tokens[key_end + 1..];
            if values.last().is_some_and(|last| {
                offset > last.range.end
                    && recover_adjustment_entry(self.source, tokens[0].range.start..last.range.end)
                        .is_ok()
            }) {
                return self.adjustment_keys(offset..offset, "", false);
            }
            let edited = values
                .iter()
                .find(|token| token.range.start <= offset && offset <= token.range.end);
            let replacement = edited.map_or(offset..offset, |token| token.range.clone());
            let mut candidates = Candidates {
                prefix: &self.source[replacement.start..offset],
                replacement,
                results: Vec::new(),
            };
            if tokens[0].text == "showTrail" {
                for value in ["false", "true"] {
                    candidates.push(value, value, CompletionKind::Value, ValueType::Bool);
                }
            } else if parameter
                && key_end == 3
                && let Some(token) = edited.filter(|token| token.kind == TokenKind::Number)
                && let Some(declaration) = self
                    .declarations
                    .iter()
                    .find(|declaration| declaration.parameter && declaration.name == tokens[2].text)
                && let Number(dimension) = declaration.value_type
            {
                candidates.units(token, offset, dimension);
            }
            return Completion {
                candidates: candidates.results,
                signature: None,
            };
        }

        let key_tokens = &tokens[..key_end.min(tokens.len())];
        if let (Some(first), Some(last)) = (key_tokens.first(), key_tokens.last()) {
            if offset > last.range.end && !self.source[last.range.end..offset].trim().is_empty() {
                return self.adjustment_keys(offset..offset, "", false);
            }
            let prefix: String = key_tokens
                .iter()
                .take_while(|token| token.range.start < offset)
                .map(|token| &self.source[token.range.start..offset.min(token.range.end)])
                .collect();
            self.adjustment_keys(
                first.range.start..last.range.end.max(offset),
                &prefix,
                equals.is_some(),
            )
        } else {
            self.adjustment_keys(offset..offset, "", false)
        }
    }

    fn adjustment_keys(
        &self,
        replacement: Range<usize>,
        prefix: &str,
        has_equals: bool,
    ) -> Completion {
        let mut candidates = Candidates {
            prefix,
            replacement,
            results: Vec::new(),
        };
        let suffix = if has_equals { "" } else { " = " };
        for (name, key) in ADJUSTMENT_FIELDS {
            candidates.push(
                name,
                &format!("{name}{suffix}"),
                CompletionKind::Parameter,
                key.value_type(),
            );
        }
        for declaration in self.declarations.iter().filter(|binding| binding.parameter) {
            let name = format!("param.{}", declaration.name);
            candidates.push(
                &name,
                &format!("{name}{suffix}"),
                CompletionKind::Parameter,
                declaration.value_type,
            );
        }
        candidates.results.sort_by(|a, b| a.label.cmp(&b.label));
        Completion {
            candidates: candidates.results,
            signature: None,
        }
    }

    fn member_candidates(
        &self,
        scope: Scope,
        receiver: ValueType,
        candidates: &mut Candidates<'_>,
    ) {
        for operation in OPERATIONS.iter().filter(|operation| {
            operation.receiver == Some(receiver)
                && (scope != Scope::Particles
                    || receiver != Events
                    || operation.result == EventHistory)
                && (receiver != Context || !scope.is_frame_expression())
                && (receiver != EventHistory
                    || HistoryOrigin::BuiltIn
                        .property(scope == Scope::Condition, operation.name)
                        .is_ok())
        }) {
            candidates.push(
                operation.name,
                operation.name,
                CompletionKind::Operation,
                operation.result,
            );
        }
    }

    fn active_call(&self, tokens: &[&Token<'_>], scope: Scope) -> Option<ActiveCall> {
        let mut opens = Vec::<OpenArguments>::new();
        for (index, token) in tokens.iter().enumerate() {
            match token.text {
                "(" => opens.push(OpenArguments {
                    open: index,
                    starts: vec![index + 1],
                }),
                ")" => {
                    opens.pop();
                }
                "," => {
                    if let Some(open) = opens.last_mut() {
                        open.starts.push(index + 1);
                    }
                }
                _ => {}
            }
        }
        for arguments in opens.into_iter().rev() {
            let Some(index) = arguments.open.checked_sub(1) else {
                continue;
            };
            let name = tokens[index];
            if name.kind != TokenKind::Word {
                continue;
            }
            let method = index >= 2 && tokens[index - 1].text == ".";
            let operation = if method {
                let receiver = self.receiver_type(tokens, index - 1);
                operation(Some(receiver), name.text)
            } else if is_constructor(name.text, scope)
                || (name.text == "mix" && scope.is_frame_expression())
            {
                if scope == Scope::Particles {
                    scriptsaber_model::catalog::particle_source(name.text)
                } else {
                    operation(None, name.text)
                }
            } else {
                None
            };
            if let Some(operation) = operation.filter(|operation| operation.callable) {
                return Some(ActiveCall {
                    operation,
                    starts: arguments.starts,
                });
            }
        }
        None
    }

    fn receiver_type(&self, tokens: &[&Token<'_>], dot: usize) -> ValueType {
        let Some(mut start) = term_start(tokens, dot) else {
            return ValueType::Unknown;
        };
        while start >= 2 && tokens[start - 1].text == "." {
            let Some(previous) = term_start(tokens, start - 1) else {
                return ValueType::Unknown;
            };
            start = previous;
        }
        self.expression_type(&tokens[start..dot], tokens[dot].range.start)
    }

    fn argument_candidates(
        &self,
        call: &ActiveCall,
        active_parameter: Option<usize>,
        tokens: &[&Token<'_>],
        edited: Option<&Token<'_>>,
        offset: usize,
        candidates: &mut Candidates<'_>,
    ) {
        let argument = &tokens[call.argument_start()..];
        if argument.is_empty() && call.named_arguments() {
            for (index, parameter) in call.operation.parameters.iter().enumerate() {
                if call.can_suggest_name(tokens, index) {
                    self.parameter_candidate(parameter, candidates);
                }
            }
        }
        let Some(parameter) = active_parameter.map(|index| &call.operation.parameters[index])
        else {
            return;
        };
        let value = match parameter.form {
            form if form != ParameterForm::Positional
                && argument.get(1).is_some_and(|token| token.text == "=") =>
            {
                &argument[2..]
            }
            ParameterForm::Positional
            | ParameterForm::PositionalRest
            | ParameterForm::PositionalOrNamed => argument,
            ParameterForm::Named if argument.is_empty() && !call.named_arguments() => {
                self.parameter_candidate(parameter, candidates);
                return;
            }
            _ => return,
        };
        let expected_type = if value.first().is_some_and(|token| token.text == "(") {
            parameter.component_type().unwrap_or(parameter.value_type)
        } else {
            parameter.value_type
        };
        if let (Number(dimension), Some(token)) = (expected_type, edited)
            && token.kind == TokenKind::Number
        {
            candidates.units(token, offset, dimension);
            return;
        }
        let binding_slot = value
            .last()
            .is_none_or(|token| matches!(token.text, "(" | "," | "+" | "-" | "*" | "/"));
        if !binding_slot {
            return;
        }
        let trail = matches!(call.operation.result, Trail | Particle);
        if expected_type == EventHistory {
            candidates.push("events", "events", CompletionKind::Value, Events);
            for d in self
                .visible_declarations(offset)
                .filter(|d| d.value_type == EventHistory)
            {
                candidates.push(&d.name, &d.name, CompletionKind::Binding, EventHistory);
            }
            return;
        }
        let values = super::literal::enum_candidates(call.operation, parameter);
        for value in values {
            candidates.push(value, value, CompletionKind::Value, expected_type);
        }
        if trail && parameter.name == "blend" {
            return;
        }
        if trail && expected_type == Color {
            candidates.push("gradient", "gradient", CompletionKind::Operation, Color);
        }
        if expected_type == Color
            && matches!(
                call.operation.receiver,
                Some(FrameMesh | FrameTrail | FrameParticle)
            )
        {
            candidates.push("if", "if", CompletionKind::Operation, Color);
            candidates.push("mix", "mix", CompletionKind::Operation, Color);
            if matches!(call.operation.receiver, Some(FrameTrail | FrameParticle)) {
                candidates.push("gradient", "gradient", CompletionKind::Operation, Color);
            }
        }
        if expected_type == Mesh && matches!(call.operation.name, "merge" | "copy") {
            let used = &call.starts[..call.starts.len() - 1];
            for declaration in self.visible_declarations(candidates.replacement.start) {
                if declaration.value_type == Mesh
                    && (call.operation.name == "copy" || !declaration.on_frame)
                    && !used.iter().any(|&index| {
                        tokens
                            .get(index)
                            .is_some_and(|token| token.text == declaration.name)
                    })
                {
                    candidates.push(
                        &declaration.name,
                        &declaration.name,
                        CompletionKind::Binding,
                        Mesh,
                    );
                }
            }
            return;
        }
        if expected_type == Color
            && ((matches!(call.operation.receiver, Some(Material | Mesh))
                && call.operation.name == "color")
                || (matches!(call.operation.name, "plane" | "line") && parameter.name == "color"))
        {
            candidates.push(
                "context.playerColor",
                "context.playerColor",
                CompletionKind::Value,
                Color,
            );
        }
        for declaration in self.visible_bindings(candidates.replacement.start, trail) {
            let value_type = declaration.value_type;
            let allowed = !matches!(value_type, Number(_))
                || super::expression::accepts_static_expression(call.operation, parameter, value)
                || match call.operation.name {
                    "mix" => matches!(value_type, Number(d) if d.usable_in_frame()),
                    "clamp" => {
                        declaration.value.is_some()
                            && matches!(value_type, Number(d) if d.usable_in_frame())
                    }
                    _ => false,
                };
            if allowed && (value_type == expected_type || parameter.accepts(value_type)) {
                candidates.push(
                    &declaration.name,
                    &declaration.name,
                    CompletionKind::Binding,
                    value_type,
                );
            }
        }
    }

    fn parameter_candidate(&self, parameter: &ParameterHint, candidates: &mut Candidates<'_>) {
        let after = self
            .tokens
            .partition_point(|token| token.range.start < candidates.replacement.end);
        let next = self.tokens[after..]
            .iter()
            .find(|token| token.kind != TokenKind::Comment);
        let insert_text = if next.is_some_and(|token| token.text == "=") {
            parameter.name.to_owned()
        } else {
            format!("{} = ", parameter.name)
        };
        candidates.push(
            parameter.name,
            &insert_text,
            CompletionKind::Parameter,
            parameter.value_type,
        );
    }
}

fn is_constructor(name: &str, scope: Scope) -> bool {
    match scope {
        Scope::Global => name == "material",
        Scope::Blade | Scope::Grip => name == "path2" || mesh_constructor(name).is_some(),
        Scope::Particles => scriptsaber_model::catalog::particle_source(name).is_some(),
        Scope::Trail => matches!(name, "plane" | "line"),
        Scope::Adjust | Scope::Frame | Scope::Condition => false,
    }
}

fn term_start(tokens: &[&Token<'_>], end: usize) -> Option<usize> {
    let last = end.checked_sub(1)?;
    match tokens[last].kind {
        TokenKind::Word | TokenKind::Number | TokenKind::Color => Some(last),
        TokenKind::Symbol(')') => {
            let mut depth = 1;
            for index in (0..last).rev() {
                match tokens[index].text {
                    ")" => depth += 1,
                    "(" => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    return Some(
                        index
                            .checked_sub(1)
                            .filter(|&word| tokens[word].kind == TokenKind::Word)
                            .unwrap_or(index),
                    );
                }
            }
            None
        }
        _ => None,
    }
}

struct OpenArguments {
    open: usize,
    starts: Vec<usize>,
}

struct ActiveCall {
    operation: &'static Operation,
    starts: Vec<usize>,
}

impl ActiveCall {
    fn positional_or_named(&self) -> bool {
        self.operation
            .parameters
            .first()
            .is_some_and(|parameter| parameter.form == ParameterForm::PositionalOrNamed)
    }

    fn unordered(&self) -> bool {
        self.operation
            .parameters
            .first()
            .is_some_and(|parameter| parameter.form == ParameterForm::NamedInAnyOrder)
    }

    fn named_arguments(&self) -> bool {
        self.unordered()
            || self.positional_or_named()
            || matches!(self.operation.name, "scale" | "extrude")
            || (self.starts.len() > 1 && matches!(self.operation.name, "radial" | "linear"))
    }

    fn can_suggest_name(&self, tokens: &[&Token<'_>], index: usize) -> bool {
        let parameter = &self.operation.parameters[index];
        if matches!(
            parameter.form,
            ParameterForm::Positional | ParameterForm::PositionalRest
        ) {
            return false;
        }
        let previous = self.starts[..self.starts.len() - 1]
            .iter()
            .enumerate()
            .filter_map(|(position, &start)| self.argument_parameter(tokens, position, start))
            .map(|index| self.operation.parameters[index].name);
        for name in previous {
            if name == parameter.name || (self.operation.name == "scale" && name == "factor") {
                return false;
            }
            if self.operation.name == "move"
                && scriptsaber_model::catalog::check_move_axes(
                    |key| key == name || key == parameter.name,
                    false,
                )
                .is_err()
            {
                return false;
            }
        }
        true
    }

    fn argument_start(&self) -> usize {
        self.starts[self.starts.len() - 1]
    }

    fn active_parameter(&self, tokens: &[&Token<'_>], prefix: &str) -> Option<usize> {
        let position = self.starts.len() - 1;
        let start = self.argument_start();
        if self.named_arguments() && tokens.len() == start {
            if !prefix.is_empty() {
                let mut matches =
                    self.operation
                        .parameters
                        .iter()
                        .enumerate()
                        .filter(|(index, parameter)| {
                            parameter.name.starts_with(prefix)
                                && self.can_suggest_name(tokens, *index)
                        });
                if let Some((index, _)) = matches.next()
                    && matches.next().is_none()
                {
                    return Some(index);
                }
            }
            if self.unordered() {
                return None;
            }
        }
        self.argument_parameter(tokens, position, start)
    }

    fn argument_parameter(
        &self,
        tokens: &[&Token<'_>],
        position: usize,
        start: usize,
    ) -> Option<usize> {
        let is_named = |start: usize| tokens.get(start + 1).is_some_and(|token| token.text == "=");
        if self.operation.name == "merge" {
            return Some(position.min(self.operation.parameters.len() - 1));
        }
        if self.unordered() || (self.named_arguments() && is_named(start)) {
            let name = tokens.get(start)?.text;
            return self.operation.parameters.iter().position(|parameter| {
                parameter.name == name && parameter.form != ParameterForm::Positional
            });
        }
        if self.named_arguments() && self.starts[..position].iter().any(|&start| is_named(start)) {
            return None;
        }
        let parameter = self.operation.parameters.get(position)?;
        (!self.named_arguments()
            || matches!(
                parameter.form,
                ParameterForm::Positional | ParameterForm::PositionalOrNamed
            ))
        .then_some(position)
    }
}

struct Candidates<'a> {
    replacement: Range<usize>,
    prefix: &'a str,
    results: Vec<CompletionCandidate>,
}

impl Candidates<'_> {
    fn push(
        &mut self,
        label: &str,
        insert_text: &str,
        kind: CompletionKind,
        value_type: ValueType,
    ) {
        if label.starts_with(self.prefix) {
            self.results.push(CompletionCandidate {
                label: label.to_owned(),
                insert_text: insert_text.to_owned(),
                replacement: self.replacement.clone(),
                kind,
                value_type,
            });
        }
    }

    fn units(&mut self, token: &Token<'_>, offset: usize, dimension: Dimension) {
        let digits = token
            .text
            .find(|ch: char| ch.is_ascii_alphabetic())
            .unwrap_or(token.text.len());
        let start = token.range.start + digits;
        if offset < start {
            return;
        }
        let units = scriptsaber_model::catalog::Unit::ALL
            .iter()
            .filter(|unit| unit.dimension == dimension && !unit.suffix.is_empty())
            .map(|unit| unit.suffix);
        let prefix = &token.text[digits..offset - token.range.start];
        for unit in units.filter(|unit| unit.starts_with(prefix)) {
            self.results.push(CompletionCandidate {
                label: unit.to_owned(),
                insert_text: unit.to_owned(),
                replacement: start..token.range.end,
                kind: CompletionKind::Unit,
                value_type: Number(dimension),
            });
        }
    }
}
