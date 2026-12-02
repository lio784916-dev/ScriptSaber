use std::{collections::HashSet, ops::Range};

use super::{
    Declaration, Dimension, Reference, Scope, ValueType,
    completion::{Operation, ParameterForm, ParameterHint, operation},
    token::{Token, TokenKind},
    visible,
};

const MAX_LEVELS: usize = 64;

#[derive(Clone, Copy)]
pub(super) struct Value {
    pub ty: ValueType,
    pub number: Option<f64>,
}

impl Value {
    fn typed(ty: ValueType) -> Self {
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
    allow_open_path: bool,
    pub references: Vec<Reference>,
}

impl<'a, 's> Infer<'a, 's> {
    pub fn new(
        tokens: &'a [&'a Token<'s>],
        end: usize,
        scope: Scope,
        owner: Option<usize>,
        bindings: &'a [Declaration],
    ) -> Self {
        Self {
            tokens,
            end,
            index: 0,
            scope,
            owner,
            bindings,
            allow_open_path: false,
            references: Vec::new(),
        }
    }

    pub fn allow_open_path(mut self) -> Self {
        self.allow_open_path = true;
        self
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
        let mut value = self.product(depth)?;
        while self.scope != Scope::Frame
            && let Some(operator) = self.take_operator(&['+', '-'])
        {
            let rhs = self.product(depth)?;
            value = arithmetic(value, operator, rhs, self.scope)?;
        }
        Ok(value)
    }

    fn product(&mut self, depth: usize) -> Result<Value, Problem> {
        let operators: &[_] = if self.scope == Scope::Frame {
            &['/']
        } else {
            &['*', '/']
        };
        let mut value = self.postfix(depth)?;
        while let Some(operator) = self.take_operator(operators) {
            let rhs = self.postfix(depth)?;
            value = arithmetic(value, operator, rhs, self.scope)?;
        }
        Ok(value)
    }

    fn postfix(&mut self, depth: usize) -> Result<Value, Problem> {
        let mut value = self.atom(depth)?;
        let mut seen = HashSet::new();
        while self.consume('.') {
            let member = self.word("expected an operation after `.`")?;
            if matches!(
                value.ty,
                ValueType::BladeGroup | ValueType::GripGroup | ValueType::TrailGroup
            ) {
                value = if value.ty == ValueType::TrailGroup {
                    self.frame_trail(member)?
                } else {
                    self.frame_mesh(value.ty, member)?
                };
                continue;
            }
            let op = operation(Some(value.ty), member.text).ok_or_else(|| {
                Problem::new(
                    member.range.clone(),
                    format!("{} has no `{}` operation", value.ty.label(), member.text),
                )
            })?;
            if ((value.ty == ValueType::Material)
                || (value.ty == ValueType::MatCap && member.text == "color"))
                && !seen.insert(member.text)
            {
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
            TokenKind::Color if valid_color(token.text) => Ok(Value::typed(ValueType::Color)),
            TokenKind::Color => Err(Problem::new(token.range.clone(), "expected `#RRGGBB`")),
            TokenKind::Symbol('(') => self.group(depth + 1),
            TokenKind::Word => self.named_atom(token, depth),
            _ => Err(Problem::new(token.range.clone(), "expected an expression")),
        }
    }

    fn named_atom(&mut self, token: &'a Token<'s>, depth: usize) -> Result<Value, Problem> {
        if self.next_symbol('(') {
            let op = operation(None, token.text).ok_or_else(|| {
                Problem::new(
                    token.range.clone(),
                    format!("unknown operation `{}`", token.text),
                )
            })?;
            return self.call(op, depth + 1, None);
        }

        if token.text == "stock" && self.scope == Scope::Trail {
            return Ok(Value::typed(ValueType::Trail));
        }

        if token.text == "gradient" && self.scope == Scope::Trail && self.consume('(') {
            let mut depth = 1usize;
            while let Some(next) = self.current() {
                self.index += 1;
                if next.kind == TokenKind::Symbol('(') {
                    depth += 1;
                } else if next.kind == TokenKind::Symbol(')') {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(Value::typed(ValueType::Color));
                    }
                }
            }
            return Err(self.expected("expected a closing parenthesis"));
        }

        let namespace = match token.text {
            "texture" => {
                let member = self.tokens.get(self.index + 1).map(|token| token.text);
                matches!(member, Some("noise" | "stripes")).then_some(ValueType::TextureNamespace)
            }
            "saber" if self.scope == Scope::Frame => Some(ValueType::Saber),
            "context" if self.scope != Scope::Frame => Some(ValueType::Context),
            "blade" if self.scope == Scope::Frame => Some(ValueType::BladeGroup),
            "grip" if self.scope == Scope::Frame => Some(ValueType::GripGroup),
            "trail" if self.scope == Scope::Frame => Some(ValueType::TrailGroup),
            _ => None,
        };
        if let Some(ty) = namespace.filter(|ty| {
            self.next_symbol('.')
                && !(matches!(ty, ValueType::BladeGroup | ValueType::GripGroup)
                    && self
                        .tokens
                        .get(self.index + 1)
                        .is_some_and(|token| token.text == "clamp")
                    && self
                        .tokens
                        .get(self.index + 2)
                        .is_some_and(|token| token.text == "("))
        }) {
            return Ok(Value::typed(ty));
        }

        if let Some(binding) = self.bindings.iter().rev().find(|binding| {
            binding.name == token.text && visible(binding, self.owner, token.range.start)
        }) {
            self.references.push(Reference {
                range: token.range.clone(),
                declaration: binding.range.clone(),
            });
            return if binding.value_type == ValueType::Unknown
                || binding.value_type == ValueType::Path2 && !self.allow_open_path
            {
                Err(Problem::cascade(token.range.clone()))
            } else if self.scope == Scope::Frame
                && binding.scope == Scope::Global
                && matches!(binding.value_type, ValueType::Number(_))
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
            _ if namespace.is_some() => Ok(Value::typed(namespace.expect("known namespace"))),
            _ => Err(Problem::new(
                token.range.clone(),
                format!("unknown name `{}`", token.text),
            )),
        }
    }

    fn frame_mesh(&mut self, group: ValueType, token: &Token<'_>) -> Result<Value, Problem> {
        let scope = if group == ValueType::BladeGroup {
            Scope::Blade
        } else {
            Scope::Grip
        };
        let Some(binding) = self.bindings.iter().rev().find(|binding| {
            binding.scope == scope
                && binding.name == token.text
                && binding.expression.end <= token.range.start
                && binding.deleted_at.is_none_or(|end| end > token.range.start)
        }) else {
            return Err(Problem::new(
                token.range.clone(),
                format!("unknown frame mesh `{}`", token.text),
            ));
        };
        self.references.push(Reference {
            range: token.range.clone(),
            declaration: binding.range.clone(),
        });
        match binding.value_type {
            ValueType::Mesh => Ok(Value::typed(ValueType::FrameMesh)),
            ValueType::Unknown => Err(Problem::cascade(token.range.clone())),
            _ => Err(Problem::new(
                token.range.clone(),
                format!("`{}` is not a mesh", token.text),
            )),
        }
    }

    fn frame_trail(&mut self, token: &Token<'_>) -> Result<Value, Problem> {
        let Some(binding) = self.bindings.iter().rev().find(|binding| {
            binding.scope == Scope::Trail
                && binding.name == token.text
                && binding.expression.end <= token.range.start
                && binding.deleted_at.is_none_or(|end| end > token.range.start)
        }) else {
            return Err(Problem::new(
                token.range.clone(),
                format!("unknown frame trail `{}`", token.text),
            ));
        };
        self.references.push(Reference {
            range: token.range.clone(),
            declaration: binding.range.clone(),
        });
        match binding.value_type {
            ValueType::Trail => Ok(Value::typed(ValueType::FrameTrail)),
            ValueType::Unknown => Err(Problem::cascade(token.range.clone())),
            _ => Err(Problem::new(
                token.range.clone(),
                format!("`{}` is not a trail", token.text),
            )),
        }
    }

    fn number(&self, token: &Token<'_>, sign: Option<&Token<'_>>) -> Result<Value, Problem> {
        let unit_start = token
            .text
            .find(|ch: char| ch.is_ascii_alphabetic())
            .unwrap_or(token.text.len());
        let (digits, unit) = token.text.split_at(unit_start);
        let (dimension, units_per_base_unit) = match unit {
            "" => (Dimension::Scalar, 1.0),
            "mm" => (Dimension::Length, 1000.0),
            "cm" => (Dimension::Length, 100.0),
            "m" => (Dimension::Length, 1.0),
            "s" => (Dimension::Time, 1.0),
            "ms" => (Dimension::Time, 1000.0),
            "deg" if self.scope != Scope::Frame => (Dimension::Angle, 1.0),
            _ => {
                return Err(Problem::new(
                    token.range.start + unit_start..token.range.end,
                    format!("unknown unit `{unit}`"),
                ));
            }
        };
        let start = sign.map_or(token.range.start, |token| token.range.start);
        let value = digits.parse::<f64>().unwrap_or(f64::INFINITY) / units_per_base_unit;
        if !value.is_finite() || (value == 0.0 && digits.bytes().any(|b| matches!(b, b'1'..=b'9')))
        {
            return Err(Problem::new(
                start..token.range.end,
                "number is unrepresentable",
            ));
        }
        let value = if sign.is_some_and(|token| token.text == "-") {
            -value
        } else {
            value
        };
        Ok(Value::numeric(dimension, Some(value)))
    }

    fn group(&mut self, depth: usize) -> Result<Value, Problem> {
        let first = self.expression(depth)?;
        let value = if self.consume(',') {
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
        if parameters[0].form == ParameterForm::NamedInAnyOrder {
            self.unordered_arguments(operation, depth)?;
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
                .map(|(value, (min, max))| value.clamp(min, max));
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
                return self.punctuation(')');
            }
        }
    }

    fn argument(
        &mut self,
        operation: &Operation,
        parameter: &ParameterHint,
        depth: usize,
    ) -> Result<Option<f64>, Problem> {
        let start = self.position();
        let first = self.index;
        if parameter.value_type == ValueType::Axis {
            if self
                .current()
                .is_some_and(|token| matches!(token.text, "u" | "v"))
            {
                self.index += 1;
                return Ok(None);
            }
            return Err(self.expected("expected a UV axis (u or v)"));
        }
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
        if matches!(
            parameter.value_type,
            ValueType::Material | ValueType::MatCap
        ) && !matches!(tokens, [token] if token.kind == TokenKind::Word)
        {
            return Err(Problem::new(
                range,
                format!("expected a named {}", parameter.value_type.label()),
            ));
        }
        if parameter.value_type == ValueType::Color && !valid_color_argument(operation, tokens) {
            return Err(Problem::new(
                range,
                "expected a color literal or a named color",
            ));
        }
        if matches!(value.ty, ValueType::Number(_))
            && self.scope != Scope::Frame
            && !matches!(
                operation.name,
                "path2" | "lineTo" | "cubicTo" | "plane" | "line"
            )
            && !numeric_literal(tokens)
        {
            return Err(Problem::new(
                range,
                format!("`{}` requires a numeric literal", parameter.name),
            ));
        }
        if let (Some(bounds), Some(number)) = (parameter.range, value.number) {
            let below = bounds
                .min
                .is_some_and(|min| number < min || (number == min && !bounds.min_inclusive));
            let above = bounds
                .max
                .is_some_and(|max| number > max || (number == max && !bounds.max_inclusive));
            if below || above {
                return Err(Problem::new(
                    range,
                    format!("`{}` is outside its allowed range", parameter.name),
                ));
            }
        }
        if matches!(parameter.name, "seed" | "repeat")
            && !matches!(tokens, [token] if token.text.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return Err(Problem::new(
                range,
                format!("'{}' requires an unsigned integer", parameter.name),
            ));
        }
        if let (ValueType::Number(Dimension::Length), Some(value)) =
            (parameter.value_type, value.number)
        {
            let meters = value as f32;
            if !meters.is_finite() || (meters == 0.0 && value != 0.0) {
                return Err(Problem::new(range, "length is unrepresentable in meters"));
            }
            let centered = (operation.name == "box")
                || (operation.name == "cylinder" && parameter.name == "length");
            if centered && !crate::valid_dimension(meters, true) {
                return Err(Problem::new(range, "size is unrepresentable"));
            }
        }
        Ok(value.number)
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
            ) || (operation.receiver.is_none() && matches!(operation.name, "plane" | "line"))
        }
        [head, parenthesis, ..] => {
            operation.receiver == Some(ValueType::FrameMesh)
                && head.text == "mix"
                && parenthesis.text == "("
        }
        _ => false,
    }
}

fn arithmetic(
    left: Value,
    operator: &Token<'_>,
    right: Value,
    scope: Scope,
) -> Result<Value, Problem> {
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
    if operator.text == "/"
        && scope == Scope::Frame
        && !right.number.is_some_and(|value| value > 0.0)
    {
        return Err(problem(
            "division requires a positive constant divisor".into(),
        ));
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
