use scriptsaber_abi::MAX_GRADIENT_STOPS;
use std::{collections::HashSet, ops::Range};

use scriptsaber_frame::ops::{binary_arithmetic, clamp};
use scriptsaber_lang::editor::{EventHistory, Token, TokenKind, subdivision_error};
use scriptsaber_model::{
    Binary, Dimension, FrameEvent, MAX_FRAME_DEPTH, ValueType,
    catalog::{Operation, ParameterForm, ParameterHint, REMOVED_MATCAP, operation},
};

use super::{
    Block, Declaration, EditableLiteral, LiteralValue, Reference, Scope, literal::enum_candidates,
    visible_in,
};

const MAX_LEVELS: usize = 64;

#[derive(Clone, Copy)]
pub(super) struct Value {
    pub ty: ValueType,
    pub number: Option<f64>,
}

impl Value {
    pub(super) fn typed(ty: ValueType) -> Self {
        Self { ty, number: None }
    }

    fn numeric(dimension: Dimension, number: Option<f64>) -> Self {
        Self {
            ty: ValueType::Number(dimension),
            number,
        }
    }
}

pub(super) struct Problem {
    pub range: Range<usize>,
    pub message: Option<String>,
    pub incomplete: bool,
}

impl Problem {
    pub fn new(range: Range<usize>, message: impl Into<String>) -> Self {
        Self {
            range,
            message: Some(message.into()),
            incomplete: false,
        }
    }

    fn cascade(range: Range<usize>) -> Self {
        Self {
            range,
            message: None,
            incomplete: false,
        }
    }
}

pub(super) struct Infer<'a, 's> {
    tokens: &'a [&'a Token<'s>],
    end: usize,
    index: usize,
    scope: Scope,
    owner: Option<usize>,
    bindings: &'a [Declaration],
    blocks: &'a [Block],
    pub references: Vec<Reference>,
    pub editable_literals: Vec<EditableLiteral>,
    pub consumed_meshes: Vec<(usize, usize)>,
}

impl<'a, 's> Infer<'a, 's> {
    pub fn new(
        tokens: &'a [&'a Token<'s>],
        end: usize,
        scope: Scope,
        owner: Option<usize>,
        bindings: &'a [Declaration],
        blocks: &'a [Block],
    ) -> Self {
        Self {
            tokens,
            end,
            index: 0,
            scope,
            owner,
            bindings,
            blocks,
            references: Vec::new(),
            editable_literals: Vec::new(),
            consumed_meshes: Vec::new(),
        }
    }

    pub fn finish(&mut self) -> Result<Value, Problem> {
        let value = self.expression(0)?;
        if self.current().is_some() {
            return Err(self.expected("expected the end of the expression"));
        }
        Ok(value)
    }

    fn expression(&mut self, depth: usize) -> Result<Value, Problem> {
        if depth >= MAX_LEVELS {
            return Err(self.expected("expression is nested too deeply"));
        }
        if self.scope.is_frame_expression() {
            return self.frame_expression(depth, 1).map(|(value, _)| value);
        }
        let mut value = self.product(depth)?;
        while let Some(operator) = self.take_operator(&['+', '-']) {
            let rhs = self.product(depth)?;
            value = arithmetic(value, operator, rhs)?;
        }
        Ok(value)
    }

    fn product(&mut self, depth: usize) -> Result<Value, Problem> {
        let operators = &['*', '/'];
        let mut value = self.postfix(depth)?;
        while let Some(operator) = self.take_operator(operators) {
            let rhs = self.postfix(depth)?;
            value = arithmetic(value, operator, rhs)?;
        }
        Ok(value)
    }

    fn frame_expression(
        &mut self,
        depth: usize,
        min_precedence: u8,
    ) -> Result<(Value, bool), Problem> {
        let mut left = self.frame_prefix(depth)?;
        let mut compared = false;
        while let Some((operator, token)) = self
            .current()
            .and_then(|token| {
                Binary::at(token.text)
                    .filter(|operator| operator.text() == token.text)
                    .map(|operator| (operator, token))
            })
            .filter(|(operator, _)| operator.precedence() >= min_precedence)
        {
            let range = token.range.clone();
            self.index += 1;
            let right_start = self.position();
            let right_depth = depth + usize::from(matches!(operator, Binary::And | Binary::Or));
            let (right, right_compared) =
                self.frame_expression(right_depth, operator.precedence() + 1)?;
            if operator.is_comparison() && (compared || right_compared) {
                return Err(Problem::new(
                    range,
                    "comparison operators cannot be chained",
                ));
            }
            let ty = operator.result_type(left.ty, right.ty).ok_or_else(|| {
                Problem::new(
                    range.clone(),
                    format!(
                        "`{}` cannot combine {} and {}",
                        operator.text(),
                        left.ty.label(),
                        right.ty.label()
                    ),
                )
            })?;
            if matches!(operator, Binary::Divide | Binary::Remainder) {
                let divisor = right
                    .number
                    .filter(|value| value.is_finite() && *value > 0.0)
                    .ok_or_else(|| {
                        Problem::new(
                            right_start..self.previous_end(),
                            "expected a positive constant divisor",
                        )
                    })?;
                let number = left
                    .number
                    .map(|value| {
                        binary_arithmetic(operator, value, divisor).ok_or_else(|| {
                            Problem::new(range, "constant arithmetic result is unrepresentable")
                        })
                    })
                    .transpose()?;
                left = Value { ty, number };
            } else {
                left = Value::typed(ty);
            }
            compared = operator.is_comparison();
        }
        Ok((left, compared))
    }

    fn frame_prefix(&mut self, depth: usize) -> Result<Value, Problem> {
        if depth > MAX_FRAME_DEPTH {
            return Err(self.expected("frame expression is nested too deeply"));
        }
        if self.consume('!') {
            let value = self.frame_prefix(depth + 1)?;
            if value.ty != ValueType::Bool {
                return Err(self.expected("`!` requires a boolean"));
            }
            return Ok(Value::typed(ValueType::Bool));
        }
        self.postfix(depth)
    }

    fn if_value(&mut self, token: &Token<'_>, depth: usize) -> Result<Value, Problem> {
        if self.expression(depth)?.ty != ValueType::Bool {
            return Err(Problem::new(
                token.range.clone(),
                "`if` requires a boolean condition",
            ));
        }
        self.punctuation('{')?;
        let yes = self.expression(depth)?;
        self.punctuation('}')?;
        let otherwise = self.word("expected `else`")?;
        if otherwise.text != "else" {
            return Err(Problem::new(otherwise.range.clone(), "expected `else`"));
        }
        self.punctuation('{')?;
        let no = self.expression(depth)?;
        self.punctuation('}')?;
        if yes.ty != no.ty {
            return Err(Problem::new(
                token.range.clone(),
                "if branches must return the same type and dimension",
            ));
        }
        Ok(Value::typed(yes.ty))
    }

    fn postfix(&mut self, depth: usize) -> Result<Value, Problem> {
        let mut value = self.atom(depth)?;
        let mut seen = HashSet::new();
        while self.consume('.') {
            let member = self.word("expected an operation after `.`")?;
            if value.ty == ValueType::Material && member.text == "matcap" {
                return Err(Problem::new(member.range.clone(), REMOVED_MATCAP));
            }
            let op = if value.ty == ValueType::EventHistory {
                EventHistory::BuiltIn
                    .property(self.scope == Scope::Condition, member.text)
                    .map_err(|error| Problem::new(member.range.clone(), error))?
            } else {
                operation(Some(value.ty), member.text).ok_or_else(|| {
                    Problem::new(
                        member.range.clone(),
                        format!("{} has no `{}` operation", value.ty.label(), member.text),
                    )
                })?
            };
            if value.ty == ValueType::Material && !seen.insert(member.text) {
                return Err(Problem::new(
                    member.range.clone(),
                    format!("duplicate '{}' property", member.text),
                ));
            }
            value = if op.callable {
                self.call(op, depth + 1, value.number)?
            } else {
                Value::typed(op.result)
            };
        }
        Ok(value)
    }

    fn atom(&mut self, depth: usize) -> Result<Value, Problem> {
        let token = self
            .current()
            .ok_or_else(|| self.expected("expected an expression"))?;
        self.index += 1;
        match token.kind {
            TokenKind::Number => self.number(token, None),
            TokenKind::Symbol('+' | '-') => {
                let number = self
                    .current()
                    .filter(|num| {
                        num.kind == TokenKind::Number && num.range.start == token.range.end
                    })
                    .ok_or_else(|| {
                        self.expected("expected a decimal number immediately after the sign")
                    })?;
                self.index += 1;
                self.number(number, Some(token))
            }
            TokenKind::Color if valid_color(token.text) => {
                let rgb = [1, 3, 5].map(|start| {
                    u8::from_str_radix(&token.text[start..start + 2], 16)
                        .expect("validated hexadecimal channel")
                });
                self.record_literal(
                    token.range.clone(),
                    ValueType::Color,
                    LiteralValue::Color(rgb),
                );
                Ok(Value::typed(ValueType::Color))
            }
            TokenKind::Color => Err(Problem::new(token.range.clone(), "expected `#RRGGBB`")),
            TokenKind::Symbol('(') => self.group(depth + 1),
            TokenKind::Word => self.named_atom(token, depth),
            _ => Err(Problem::new(token.range.clone(), "expected an expression")),
        }
    }

    fn named_atom(&mut self, token: &'a Token<'s>, depth: usize) -> Result<Value, Problem> {
        if matches!(self.scope, Scope::Adjust | Scope::Condition | Scope::Frame)
            && matches!(token.text, "true" | "false")
        {
            self.record_literal(
                token.range.clone(),
                ValueType::Bool,
                LiteralValue::Bool(token.text == "true"),
            );
            return Ok(Value::typed(ValueType::Bool));
        }
        if self.scope.is_frame_expression() {
            match token.text {
                "match" => return self.match_value(token, depth + 1),
                "if" => return self.if_value(token, depth + 1),
                "self" if self.scope == Scope::Frame => {
                    return Ok(Value::typed(
                        self.owner
                            .and_then(|owner| self.blocks[owner].receiver)
                            .unwrap_or(ValueType::Unknown),
                    ));
                }
                "saber" if self.scope == Scope::Condition => {
                    return Err(Problem::new(
                        token.range.clone(),
                        "`when` cannot read `saber.speed`",
                    ));
                }
                _ => {}
            }
        }
        if token.text == "gradient"
            && self.scope.is_frame_expression()
            && self
                .owner
                .and_then(|owner| self.blocks[owner].receiver)
                .is_some_and(|v| matches!(v, ValueType::FrameTrail | ValueType::FrameParticle))
        {
            return self.gradient(depth + 1);
        }
        if self.next_symbol('(') {
            if matches!(token.text, "copy" | "merge") {
                if !matches!(self.scope, Scope::Blade | Scope::Grip) || self.index != 1 {
                    return Err(Problem::new(
                        token.range.clone(),
                        format!(
                            "{} must start a mesh declaration in blade or grip",
                            token.text
                        ),
                    ));
                }
                return self.mesh_sources(token.text == "copy");
            }
            if token.text == "matcap" {
                return Err(Problem::new(token.range.clone(), REMOVED_MATCAP));
            }
            let op = if self.scope == Scope::Particles {
                scriptsaber_model::catalog::particle_source(token.text)
            } else {
                operation(None, token.text)
            }
            .ok_or_else(|| {
                Problem::new(
                    token.range.clone(),
                    format!("unknown operation `{}`", token.text),
                )
            })?;
            return self.call(op, depth + 1, None);
        }

        if token.text == "stock" && self.scope == Scope::Trail && self.index == 1 {
            return Ok(Value::typed(ValueType::Trail));
        }

        let namespace = match token.text {
            "texture" => {
                let member = self.tokens.get(self.index + 1).map(|token| token.text);
                matches!(member, Some("noise" | "stripes")).then_some(ValueType::TextureNamespace)
            }
            "saber" if self.scope == Scope::Frame => Some(ValueType::Saber),
            "events" if self.scope.is_frame_expression() => Some(ValueType::Events),
            "context" if !self.scope.is_frame_expression() => Some(ValueType::Context),
            _ => None,
        };
        if let Some(ty) = namespace.filter(|_| self.next_symbol('.')) {
            return Ok(Value::typed(ty));
        }

        if let Some(binding) = self.bindings.iter().rev().find(|binding| {
            binding.name == token.text
                && (!matches!(self.scope, Scope::Trail | Scope::Particles)
                    || binding.scope == Scope::Global)
                && visible_in(binding, self.owner, token.range.start, self.blocks)
        }) {
            self.references.push(Reference {
                range: token.range.clone(),
                declaration: binding.range.clone(),
            });
            return if binding.value_type == ValueType::Unknown {
                Err(Problem::cascade(token.range.clone()))
            } else if binding.value_type == ValueType::EventHistory
                && let Some(error) =
                    EventHistory::Author.access_error(self.scope == Scope::Condition)
            {
                Err(Problem::new(token.range.clone(), error))
            } else if self.scope.is_frame_expression()
                && matches!(binding.value_type, ValueType::Number(d) if !d.usable_in_frame())
            {
                Err(Problem::new(
                    token.range.clone(),
                    format!("unknown frame number '{}'", token.text),
                ))
            } else {
                Ok(Value {
                    ty: binding.value_type,
                    number: binding.value,
                })
            };
        }
        match token.text {
            "texture" => Ok(Value::typed(ValueType::TextureNamespace)),
            "u" | "v" => Ok(Value::typed(ValueType::Axis)),
            name if self.scope.is_frame_expression() && FrameEvent::from_name(name).is_some() => {
                Ok(Value::typed(ValueType::Event))
            }
            _ if namespace.is_some() => Ok(Value::typed(namespace.expect("known namespace"))),
            _ => Err(Problem::new(
                token.range.clone(),
                format!("unknown name `{}`", token.text),
            )),
        }
    }

    fn mesh_sources(&mut self, copy: bool) -> Result<Value, Problem> {
        self.punctuation('(')?;
        let mut sources = Vec::new();
        if !self.next_symbol(')') {
            loop {
                let token = self.word("expected a mesh binding name")?;
                let (index, binding) = self
                    .bindings
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, binding)| {
                        binding.name == token.text
                            && binding.owner == self.owner
                            && visible_in(binding, self.owner, token.range.start, self.blocks)
                    })
                    .filter(|(_, binding)| binding.value_type == ValueType::Mesh)
                    .ok_or_else(|| {
                        Problem::new(
                            token.range.clone(),
                            format!("unknown live mesh `{}` in this part", token.text),
                        )
                    })?;
                self.references.push(Reference {
                    range: token.range.clone(),
                    declaration: binding.range.clone(),
                });
                if copy {
                    self.punctuation(')')?;
                    return Ok(Value::typed(ValueType::Mesh));
                }
                if binding.on_frame {
                    return Err(Problem::new(
                        token.range.clone(),
                        format!("cannot merge mesh `{}` with .onFrame", token.text),
                    ));
                }
                if sources.contains(&index) {
                    return Err(Problem::new(
                        token.range.clone(),
                        format!("duplicate merge source `{}`", token.text),
                    ));
                }
                sources.push(index);
                if !self.consume(',') {
                    break;
                }
            }
        }
        if copy {
            return Err(self.expected("copy requires one mesh binding"));
        }
        if sources.len() < 2 && self.next_symbol(')') {
            return Err(self.expected("merge requires at least two mesh bindings"));
        }
        self.punctuation(')')?;
        let end = self.previous_end();
        self.consumed_meshes
            .extend(sources.into_iter().map(|index| (index, end)));
        Ok(Value::typed(ValueType::Mesh))
    }

    fn match_value(&mut self, token: &Token<'_>, depth: usize) -> Result<Value, Problem> {
        let selector = self.expression(depth)?;
        if selector.ty != ValueType::Event {
            return Err(Problem::new(
                token.range.clone(),
                "match requires an event kind",
            ));
        }
        self.punctuation('{')?;
        let mut patterns = 0;
        let mut result: Option<ValueType> = None;
        while !self.consume('}') {
            let pattern = self.word("expected an event pattern")?;
            if patterns == FrameEvent::ALL_PATTERNS {
                return Err(Problem::new(
                    pattern.range.clone(),
                    "unreachable match pattern",
                ));
            }
            if pattern.text == "_" {
                patterns = FrameEvent::ALL_PATTERNS;
            } else {
                let kind = FrameEvent::from_name(pattern.text).ok_or_else(|| {
                    Problem::new(pattern.range.clone(), "unknown match event pattern")
                })?;
                let bit = 1 << kind as u8;
                if patterns & bit != 0 {
                    return Err(Problem::new(
                        pattern.range.clone(),
                        "duplicate match pattern",
                    ));
                }
                patterns |= bit;
            }
            self.punctuation('=')?;
            self.punctuation('>')?;
            let start = self.position();
            let value = self.expression(depth)?;
            if let Some(kind) = result
                && kind != value.ty
            {
                return Err(Problem::new(
                    start..self.previous_end(),
                    format!("match arms must return {}", kind.label()),
                ));
            }
            result = Some(value.ty);
            if !self.consume(',') {
                self.punctuation('}')?;
                break;
            }
        }
        match result {
            Some(result) if patterns == FrameEvent::ALL_PATTERNS => Ok(Value::typed(result)),
            _ => Err(Problem::new(
                token.range.clone(),
                "match requires all event kinds or a final `_` arm",
            )),
        }
    }

    fn gradient(&mut self, depth: usize) -> Result<Value, Problem> {
        self.punctuation('(')?;
        let mut count = 0;
        let mut previous = None;
        loop {
            let start = self.position();
            let position = self.expression(depth)?;
            if position.ty != ValueType::Number(Dimension::Scalar) {
                return Err(Problem::new(
                    start..self.previous_end(),
                    "gradient positions must be unitless numbers",
                ));
            }
            if let Some(value) = position.number {
                scriptsaber_lang::editor::check_gradient_position(previous, value)
                    .map_err(|message| Problem::new(start..self.previous_end(), message))?;
            }
            previous = position.number;
            if self.current().is_some_and(|token| token.text == "context")
                && self
                    .tokens
                    .get(self.index + 1)
                    .is_some_and(|token| token.text == ".")
            {
                self.index += 1;
                self.punctuation('.')?;
                let member = self.word("expected `playerColor`")?;
                if member.text != "playerColor" {
                    return Err(Problem::new(member.range.clone(), "expected `playerColor`"));
                }
            } else {
                let start = self.position();
                if self.atom(depth)?.ty != ValueType::Color {
                    return Err(Problem::new(
                        start..self.previous_end(),
                        "expected a gradient stop color",
                    ));
                }
            }
            count += 1;
            if self.consume(')') {
                break;
            }
            self.punctuation(',')?;
            if self.consume(')') {
                break;
            }
        }
        if !(2..=MAX_GRADIENT_STOPS).contains(&count) {
            return Err(self.expected(format!(
                "`gradient` requires 2 to {MAX_GRADIENT_STOPS} stops"
            )));
        }
        Ok(Value::typed(ValueType::Color))
    }

    fn number(&mut self, token: &Token<'_>, sign: Option<&Token<'_>>) -> Result<Value, Problem> {
        let unit_start = token
            .text
            .find(|ch: char| ch.is_ascii_alphabetic())
            .unwrap_or(token.text.len());
        let (digits, unit) = token.text.split_at(unit_start);
        let unit = scriptsaber_model::catalog::Unit::from_suffix(unit)
            .filter(|unit| !self.scope.is_frame_expression() || unit.dimension.usable_in_frame())
            .ok_or_else(|| {
                Problem::new(
                    token.range.start + unit_start..token.range.end,
                    format!("unknown unit `{unit}`"),
                )
            })?;
        let start = sign.map_or(token.range.start, |token| token.range.start);
        let value = unit
            .convert(digits)
            .ok_or_else(|| Problem::new(start..token.range.end, "number is unrepresentable"))?;
        let value = if sign.is_some_and(|token| token.text == "-") {
            -value
        } else {
            value
        };
        self.record_literal(
            start..token.range.end,
            ValueType::Number(unit.dimension),
            LiteralValue::Number {
                value,
                unit: unit.suffix,
                integer: false,
            },
        );
        Ok(Value::numeric(unit.dimension, Some(value)))
    }

    fn record_literal(&mut self, range: Range<usize>, value_type: ValueType, value: LiteralValue) {
        self.editable_literals.push(EditableLiteral {
            range,
            value_type,
            value,
        });
    }

    fn group(&mut self, depth: usize) -> Result<Value, Problem> {
        let first = self.expression(depth)?;
        let value = if !self.scope.is_frame_expression() && self.consume(',') {
            let start = self.position();
            let second = self.expression(depth)?;
            let ty = match (first.ty, second.ty) {
                (ValueType::Number(Dimension::Length), ValueType::Number(Dimension::Length)) => {
                    ValueType::Point2
                }
                (ValueType::Color, ValueType::Color) => ValueType::ColorPair,
                _ => {
                    return Err(Problem::new(
                        start..self.previous_end(),
                        "expected two length coordinates or two colors",
                    ));
                }
            };
            Value::typed(ty)
        } else {
            first
        };
        self.punctuation(')')?;
        Ok(value)
    }

    fn call(
        &mut self,
        operation: &Operation,
        depth: usize,
        receiver: Option<f64>,
    ) -> Result<Value, Problem> {
        self.punctuation('(')?;
        let parameters = operation.parameters;
        if parameters.is_empty() {
            self.punctuation(')')?;
            return Ok(Value::typed(operation.result));
        }
        if operation.result == ValueType::Particle {
            self.mesh_arguments(operation, depth)?;
            return Ok(Value::typed(operation.result));
        }
        if parameters[0].form == ParameterForm::NamedInAnyOrder {
            self.unordered_arguments(operation, depth)?;
            return Ok(Value::typed(operation.result));
        }
        if parameters[0].form == ParameterForm::PositionalOrNamed
            || matches!(operation.name, "scale" | "extrude" | "radial" | "linear")
        {
            self.mesh_arguments(operation, depth)?;
            return Ok(Value::typed(operation.result));
        }
        let mut minimum = None;
        let mut maximum = None;
        for (index, parameter) in parameters.iter().enumerate() {
            if parameter.optional && self.next_symbol(')') {
                break;
            }
            if index != 0 {
                self.punctuation(',')?;
            }
            if parameter.form == ParameterForm::Named {
                let actual = self.word("expected a named argument")?;
                if actual.text != parameter.name {
                    return Err(Problem::new(
                        actual.range.clone(),
                        format!("expected argument `{}`", parameter.name),
                    ));
                }
                self.punctuation('=')?;
            }
            let at = self.position();
            let number = self.argument(operation, parameter, depth)?;
            if operation.name == "clamp" && number.is_none() {
                return Err(Problem::new(
                    at..self.previous_end(),
                    "clamp bounds must be unitless constants",
                ));
            }
            if matches!(operation.name, "clamp" | "range") {
                if index == 0 {
                    minimum = number;
                } else {
                    maximum = number;
                    if minimum.zip(maximum).is_some_and(|(min, max)| min > max) {
                        return Err(Problem::new(
                            at..self.previous_end(),
                            "maximum must be at least the minimum",
                        ));
                    }
                }
            }
        }
        self.punctuation(')')?;
        if operation.name == "clamp" {
            let number = receiver
                .zip(minimum.zip(maximum))
                .map(|(value, (min, max))| clamp(value, min, max));
            return Ok(Value::numeric(Dimension::Scalar, number));
        }
        Ok(Value::typed(operation.result))
    }

    fn unordered_arguments(&mut self, operation: &Operation, depth: usize) -> Result<(), Problem> {
        let mut seen = Vec::new();
        loop {
            let name = self.word("expected a named argument")?;
            let parameter = operation
                .parameters
                .iter()
                .find(|parameter| parameter.name == name.text)
                .ok_or_else(|| {
                    Problem::new(
                        name.range.clone(),
                        format!("unknown argument `{}`", name.text),
                    )
                })?;
            if seen.contains(&name.text) {
                return Err(Problem::new(
                    name.range.clone(),
                    format!("duplicate argument `{}`", name.text),
                ));
            }
            seen.push(name.text);
            self.punctuation('=')?;
            self.argument(operation, parameter, depth)?;
            if !self.consume(',') {
                break;
            }
        }
        match operation.name {
            "move" => {
                scriptsaber_model::catalog::check_move_axes(|name| seen.contains(&name), true)
                    .map_err(|message| self.expected(message))?
            }
            "rotate" if !seen.iter().any(|name| matches!(*name, "x" | "y" | "z")) => {
                return Err(self.expected("expected at least one rotation axis"));
            }
            _ => {}
        }
        self.punctuation(')')
    }

    fn mesh_arguments(&mut self, operation: &Operation, depth: usize) -> Result<(), Problem> {
        let parameters = operation.parameters;
        let mut seen = vec![false; parameters.len()];
        let mut named = false;
        let mut position = 0;
        let (mut bottom, mut top) = (0f32, 1f32);
        while !self.next_symbol(')') {
            let has_name = self
                .tokens
                .get(self.index + 1)
                .is_some_and(|token| token.text == "=");
            let at = self.position();
            let index = if has_name {
                named = true;
                let name = self.word("expected a named argument")?;
                self.punctuation('=')?;
                parameters
                    .iter()
                    .position(|param| param.name == name.text)
                    .ok_or_else(|| {
                        Problem::new(
                            name.range.clone(),
                            format!("unknown argument `{}`", name.text),
                        )
                    })?
            } else {
                if named {
                    return Err(self.expected("positional arguments must precede named arguments"));
                }
                if position == parameters.len() {
                    return Err(self.expected("too many arguments"));
                }
                position
            };
            let parameter = &parameters[index];
            let valid_form = if has_name {
                parameter.form != ParameterForm::Positional
            } else {
                matches!(
                    parameter.form,
                    ParameterForm::Positional | ParameterForm::PositionalOrNamed
                )
            };
            if !valid_form {
                let form = if has_name { "positional" } else { "named" };
                return Err(Problem::new(
                    at..self.position(),
                    format!("argument {} must be {form}", parameter.name),
                ));
            }
            if std::mem::replace(&mut seen[index], true) {
                return Err(Problem::new(
                    at..at + parameter.name.len(),
                    format!("duplicate argument `{}`", parameter.name),
                ));
            }
            if let Some(n) = self.argument(operation, parameter, depth)? {
                match parameter.name {
                    "bottom" => bottom = n as f32,
                    "top" => top = n as f32,
                    _ => {}
                }
            }
            if !self.consume(',') {
                break;
            }
            if self.next_symbol(')') {
                return Err(self.expected("expected an argument after `,`"));
            }
            position += 1;
        }
        if operation.result == ValueType::Particle && bottom >= top {
            return Err(self.expected("line requires bottom < top"));
        }
        if operation.name == "scale" && (seen.iter().all(|&present| !present) || (seen[0] && named))
        {
            return Err(self.expected("scale expects one factor or one to three named axes"));
        }
        for (parameter, &seen) in parameters.iter().zip(&seen) {
            if !parameter.optional && !seen {
                return Err(self.expected(format!("missing argument `{}`", parameter.name)));
            }
        }
        if operation.name == "linear" && !seen[1..].iter().any(|&present| present) {
            return Err(self.expected("linear requires at least one axis"));
        }
        self.punctuation(')')
    }

    fn argument(
        &mut self,
        operation: &Operation,
        parameter: &ParameterHint,
        depth: usize,
    ) -> Result<Option<f64>, Problem> {
        let start = self.position();
        let first = self.index;
        let candidates = enum_candidates(operation, parameter);
        if !candidates.is_empty() {
            let message = match parameter.value_type {
                _ if parameter.name == "space" => "expected world or local",
                _ if parameter.name == "shape" => "expected a particle shape",
                ValueType::Axis => "expected a UV axis (u or v)",
                ValueType::MirrorAxis => "expected mirror axis x, y, or z",
                ValueType::BendAxis => "expected bend axis x or y",
                ValueType::Pivot => "expected rotation pivot center",
                _ => "expected additive or alpha",
            };
            let token = if parameter.value_type == ValueType::Unknown {
                self.word("expected an enumeration value")?
            } else {
                let token = self.current().ok_or_else(|| self.expected(message))?;
                self.index += 1;
                token
            };
            let value = candidates
                .iter()
                .copied()
                .find(|candidate| *candidate == token.text)
                .ok_or_else(|| Problem::new(token.range.clone(), message))?;
            self.record_literal(
                token.range.clone(),
                parameter.value_type,
                LiteralValue::Enum { value, candidates },
            );
            return Ok(None);
        }
        if matches!(operation.result, ValueType::Trail | ValueType::Particle)
            && parameter.name == "color"
            && self.current().is_some_and(|token| token.text == "gradient")
            && self
                .tokens
                .get(first + 1)
                .is_some_and(|token| token.text == "(")
        {
            self.index += 1;
            self.gradient(depth)?;
            return Ok(None);
        }
        if operation.name == "burst" && parameter.name == "on" {
            self.particle_event()?;
            return Ok(None);
        }
        let literal_start = self.editable_literals.len();
        let value = self.expression(depth)?;
        let range = start..self.previous_end();
        if !parameter.accepts(value.ty) {
            return Err(Problem::new(
                range,
                format!(
                    "`{}` expects {}",
                    parameter.name,
                    parameter.value_type.label()
                ),
            ));
        }
        let tokens = &self.tokens[first..self.index];
        if parameter.value_type == ValueType::Material
            && !matches!(tokens, [token] if token.kind == TokenKind::Word)
        {
            return Err(Problem::new(
                range,
                format!("expected a named {}", parameter.value_type.label()),
            ));
        }
        if !self.scope.is_frame_expression()
            && parameter.value_type == ValueType::Color
            && !valid_color_argument(operation, tokens)
        {
            return Err(Problem::new(
                range,
                "expected a color literal or a named color",
            ));
        }
        let accepts_numeric_expression = self.scope.is_frame_expression()
            || accepts_static_expression(operation, parameter, tokens);
        if matches!(value.ty, ValueType::Number(_))
            && !accepts_numeric_expression
            && !numeric_literal(tokens)
        {
            return Err(Problem::new(
                range,
                format!("`{}` requires a numeric literal", parameter.name),
            ));
        }
        if parameter.is_subdivision()
            && value
                .number
                .is_some_and(|number| !parameter.accepts_subdivision(number))
        {
            return Err(Problem::new(range, subdivision_error(parameter)));
        }
        let decimal_max = match (operation.name, parameter.name) {
            ("emission", "emission") => Some(scriptsaber_model::MAX_EMISSION),
            ("extrude", "endScale") => Some(1),
            _ => None,
        };
        if let Some(max) = decimal_max {
            let digits = tokens[0].text;
            let (integer, fraction) = digits.split_once('.').unwrap_or((digits, ""));
            if !scriptsaber_lang::editor::decimal_at_most(integer, fraction, max) {
                return Err(Problem::new(
                    range,
                    format!("`{}` requires a decimal at most {max}", parameter.name),
                ));
            }
        }
        if let (Some(bounds), Some(number)) = (parameter.range, value.number)
            && !bounds.contains(number)
        {
            return Err(Problem::new(
                range,
                format!("`{}` is outside its allowed range", parameter.name),
            ));
        }
        if operation.result == ValueType::Particle
            && matches!(parameter.name, "seed" | "count")
            && value
                .number
                .is_none_or(|v| !scriptsaber_model::catalog::valid_particle_integer(v))
        {
            return Err(Problem::new(range, "expected integer"));
        }
        if operation.result != ValueType::Particle
            && matches!(parameter.name, "seed" | "repeat")
            && !matches!(tokens, [token] if token.text.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return Err(Problem::new(
                range,
                format!("'{}' requires an unsigned integer", parameter.name),
            ));
        }
        if let (ValueType::Number(Dimension::Length), Some(value)) =
            (parameter.value_type, value.number)
            && !(operation.name == "move" && parameter.name == "radius")
            && operation.name != "linear"
        {
            let meters = value as f32;
            if !meters.is_finite() || (meters == 0.0 && value != 0.0) {
                return Err(Problem::new(range, "length is unrepresentable in meters"));
            }
            let centered = operation.name == "box"
                || (parameter.form == ParameterForm::PositionalOrNamed
                    && parameter.name == "length");
            if centered && !scriptsaber_model::valid_dimension(meters, true) {
                return Err(Problem::new(range, "size is unrepresentable"));
            }
        }
        if (parameter.is_subdivision()
            || operation.result == ValueType::Particle && parameter.name == "count"
            || matches!(parameter.name, "seed" | "repeat"))
            && let [literal] = &mut self.editable_literals[literal_start..]
            && literal.range == range
            && let LiteralValue::Number { integer, .. } = &mut literal.value
        {
            *integer = true;
        }
        Ok(value.number)
    }

    fn particle_event(&mut self) -> Result<(), Problem> {
        let event = self.word("expected event")?;
        if event.text == "events" {
            self.punctuation('.')?;
            let kind = self.word("expected event")?;
            if FrameEvent::from_name(kind.text).is_none_or(|e| e == FrameEvent::None) {
                return Err(Problem::new(kind.range.clone(), "expected built-in event"));
            }
            return Ok(());
        }
        let binding = self
            .bindings
            .iter()
            .rev()
            .find(|binding| {
                binding.name == event.text
                    && binding.scope == Scope::Particles
                    && binding.value_type == ValueType::EventHistory
                    && visible_in(binding, self.owner, event.range.start, self.blocks)
            })
            .ok_or_else(|| Problem::new(event.range.clone(), "unknown particle event"))?;
        self.references.push(Reference {
            range: event.range.clone(),
            declaration: binding.range.clone(),
        });
        Ok(())
    }

    fn previous_end(&self) -> usize {
        self.tokens[self.index - 1].range.end
    }

    fn current(&self) -> Option<&'a Token<'s>> {
        self.tokens.get(self.index).copied()
    }

    fn position(&self) -> usize {
        self.current().map_or(self.end, |token| token.range.start)
    }

    fn expected(&self, message: impl Into<String>) -> Problem {
        let mut problem = Problem::new(
            self.current()
                .map_or(self.end..self.end, |token| token.range.clone()),
            message,
        );
        problem.incomplete = self.current().is_none();
        problem
    }

    fn next_symbol(&self, symbol: char) -> bool {
        self.current()
            .is_some_and(|token| token.kind == TokenKind::Symbol(symbol))
    }

    fn consume(&mut self, symbol: char) -> bool {
        if self.next_symbol(symbol) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn punctuation(&mut self, symbol: char) -> Result<(), Problem> {
        if self.consume(symbol) {
            Ok(())
        } else {
            Err(self.expected(format!("expected `{symbol}`")))
        }
    }

    fn word(&mut self, message: &'static str) -> Result<&'a Token<'s>, Problem> {
        let token = self
            .current()
            .filter(|token| token.kind == TokenKind::Word)
            .ok_or_else(|| self.expected(message))?;
        self.index += 1;
        Ok(token)
    }

    fn take_operator(&mut self, operators: &[char]) -> Option<&'a Token<'s>> {
        let token = self.current().filter(
            |token| matches!(token.kind, TokenKind::Symbol(symbol) if operators.contains(&symbol)),
        )?;
        self.index += 1;
        Some(token)
    }
}

fn valid_color(hex: &str) -> bool {
    hex.len() == 7 && hex.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

pub(super) fn accepts_static_expression(
    operation: &Operation,
    parameter: &ParameterHint,
    tokens: &[&Token<'_>],
) -> bool {
    operation.result == ValueType::Particle
        || parameter.is_subdivision()
        || (operation.name == "move" && matches!(parameter.name, "radius" | "angle"))
        || matches!(
            operation.name,
            "path2"
                | "lineTo"
                | "cubicTo"
                | "plane"
                | "line"
                | "rotate"
                | "bend"
                | "twist"
                | "inflate"
                | "radial"
                | "linear"
                | "scale"
                | "metallic"
                | "roughness"
                | "fresnel"
                | "bloom"
        )
        || parameter.form == ParameterForm::PositionalOrNamed
            && tokens
                .first()
                .is_none_or(|first| first.kind == TokenKind::Word)
}

fn numeric_literal(tokens: &[&Token<'_>]) -> bool {
    match tokens {
        [number] => number.kind == TokenKind::Number,
        [sign, number] => {
            matches!(sign.kind, TokenKind::Symbol('+' | '-')) && number.kind == TokenKind::Number
        }
        _ => false,
    }
}

fn valid_color_argument(operation: &Operation, tokens: &[&Token<'_>]) -> bool {
    match tokens {
        [token] => matches!(token.kind, TokenKind::Word | TokenKind::Color),
        [receiver, dot, member]
            if receiver.text == "context" && dot.text == "." && member.text == "playerColor" =>
        {
            matches!(
                operation.receiver,
                Some(ValueType::Material | ValueType::Mesh)
            ) || operation.result == ValueType::Particle
                || (operation.receiver.is_none() && matches!(operation.name, "plane" | "line"))
        }
        _ => false,
    }
}

fn arithmetic(left: Value, operator: &Token<'_>, right: Value) -> Result<Value, Problem> {
    let problem = |message: String| Problem::new(operator.range.clone(), message);
    let (ValueType::Number(a), ValueType::Number(b)) = (left.ty, right.ty) else {
        return Err(problem("arithmetic requires two numbers".into()));
    };
    let dimension = match operator.text {
        "+" | "-" => (a == b).then_some(a),
        "*" => a.multiply(b),
        "/" => a.divide(b),
        _ => unreachable!("only arithmetic operators reach inference"),
    }
    .ok_or_else(|| {
        problem(format!(
            "cannot use `{}` with {} and {}",
            operator.text,
            a.label(),
            b.label()
        ))
    })?;
    if operator.text == "/" && right.number == Some(0.0) {
        return Err(problem("division requires a nonzero divisor".into()));
    }
    let number = left
        .number
        .zip(right.number)
        .map(|(a, b)| match operator.text {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => a / b,
            _ => unreachable!("only arithmetic operators reach inference"),
        });
    if number.is_some_and(|value| !value.is_finite()) {
        return Err(problem("arithmetic result is unrepresentable".into()));
    }
    Ok(Value::numeric(dimension, number))
}
