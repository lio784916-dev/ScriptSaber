use std::ops::Range;

use scriptsaber_model::Dimension;

use super::{CoordinateProvenance, CoordinateReference, Diagnostic, EditableCoordinate, Parser};

const MAX_NESTING: usize = 32;

#[derive(Clone, Copy)]
pub(super) struct Number {
    pub(super) dimension: Dimension,
    pub(super) value: f64,
}

pub(super) struct NumberBinding {
    pub(super) number: Number,
    pub(super) span: Range<usize>,
}

pub(super) type ResolveNumber<'scope> = dyn Fn(&str) -> Option<&'scope NumberBinding> + 'scope;

pub(super) struct ParsedNumber {
    pub(super) number: Number,
    pub(super) provenance: CoordinateProvenance,
}

impl Parser<'_> {
    pub(super) fn number_binding(
        &mut self,
        resolve: &ResolveNumber<'_>,
        span: Range<usize>,
    ) -> Result<NumberBinding, Diagnostic> {
        let parsed = self.number_expression(resolve)?;
        if !parsed.number.value.is_finite() {
            return Err(self.error(
                parsed.provenance.expression_span.start,
                "numeric expression is unrepresentable",
            ));
        }
        Ok(NumberBinding {
            number: parsed.number,
            span,
        })
    }

    pub(super) fn starts_number(&self, resolve: &ResolveNumber<'_>) -> bool {
        self.rest()
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'('))
            || resolve(
                self.rest()
                    .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                    .next()
                    .expect("split always yields at least one item"),
            )
            .is_some()
    }

    pub(super) fn number_expression(
        &mut self,
        resolve: &ResolveNumber<'_>,
    ) -> Result<ParsedNumber, Diagnostic> {
        self.number_binary(resolve, 0, 0)
    }

    fn number_binary(
        &mut self,
        resolve: &ResolveNumber<'_>,
        depth: usize,
        min_precedence: u8,
    ) -> Result<ParsedNumber, Diagnostic> {
        let mut left = self.number_atom(resolve, depth)?;
        loop {
            let end = self.offset;
            self.skip_trivia();
            let start = self.offset;
            let operator = match self.rest().as_bytes().first() {
                Some(b'+') => Operator::Add,
                Some(b'-') => Operator::Subtract,
                Some(b'*') => Operator::Multiply,
                Some(b'/') => Operator::Divide,
                _ => {
                    self.offset = end;
                    return Ok(left);
                }
            };
            let precedence = operator.precedence();
            if precedence < min_precedence {
                self.offset = end;
                return Ok(left);
            }
            self.offset += 1;
            let previous = self.begin_suboperation(start, &self.source[start..self.offset]);
            let right = self.number_binary(resolve, depth, precedence + 1)?;
            left.number = operator
                .evaluate(left.number, right.number)
                .map_err(|failure| {
                    self.error(
                        start,
                        match failure {
                            InvalidOperation::IncompatibleDimensions => format!(
                                "cannot {} {} and {}",
                                operator.label(),
                                left.number.dimension.label(),
                                right.number.dimension.label(),
                            ),
                            InvalidOperation::ZeroDivisor => "division by zero".into(),
                            InvalidOperation::Unrepresentable => {
                                "numeric expression is unrepresentable".into()
                            }
                        },
                    )
                })?;
            left.provenance.expression_span.end = self.offset;
            left.provenance.editable = None;
            left.provenance
                .references
                .extend(right.provenance.references);
            self.restore_operation(previous);
        }
    }

    fn number_atom(
        &mut self,
        resolve: &ResolveNumber<'_>,
        depth: usize,
    ) -> Result<ParsedNumber, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        if self.consume('(') {
            if depth == MAX_NESTING {
                return Err(self.error(
                    start,
                    format!("numeric expressions support at most {MAX_NESTING} levels of nesting"),
                ));
            }
            let mut inner = self.number_binary(resolve, depth + 1, 0)?;
            self.punctuation(')')?;
            inner.provenance.expression_span = start..self.offset;
            inner.provenance.editable = None;
            return Ok(inner);
        }
        if self
            .rest()
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-'))
        {
            return self.number_literal(start);
        }
        let (name, _) = self.identifier()?;
        let binding =
            resolve(name).ok_or_else(|| self.error(start, format!("unknown number `{name}`")))?;
        let span = start..self.offset;
        Ok(ParsedNumber {
            number: binding.number,
            provenance: CoordinateProvenance {
                expression_span: span.clone(),
                editable: None,
                references: vec![CoordinateReference {
                    reference_span: span,
                    binding_span: binding.span.clone(),
                }],
            },
        })
    }

    fn number_literal(&mut self, start: usize) -> Result<ParsedNumber, Diagnostic> {
        if !self.consume('-') {
            self.consume('+');
        }
        if self.decimal_digits().is_none() {
            return Err(self.error(start, "expected a decimal dimension"));
        }
        let unit_start = self.offset;
        let (dimension, units_per_base, unit) = match self.take_while(|ch| ch.is_ascii_alphabetic())
        {
            "" => (Dimension::Scalar, 1.0, None),
            "mm" => (Dimension::Length, 1000.0, Some("mm")),
            "cm" => (Dimension::Length, 100.0, Some("cm")),
            "m" => (Dimension::Length, 1.0, Some("m")),
            "deg" => (Dimension::Angle, 1.0, None),
            "s" => (Dimension::Time, 1.0, None),
            "ms" => (Dimension::Time, 1000.0, None),
            _ => {
                return Err(self.error(
                    unit_start,
                    "expected a unit (`mm`, `cm`, `m`, `deg`, `s`, or `ms`)",
                ));
            }
        };
        let value = self.source[start..unit_start]
            .parse::<f64>()
            .map_err(|_| self.error(start, "invalid decimal dimension"))?
            / units_per_base;
        Ok(ParsedNumber {
            number: Number { dimension, value },
            provenance: CoordinateProvenance {
                expression_span: start..self.offset,
                editable: unit.map(|unit| EditableCoordinate {
                    number_span: start..unit_start,
                    unit,
                }),
                references: Vec::new(),
            },
        })
    }
}

#[derive(Clone, Copy)]
enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

enum InvalidOperation {
    IncompatibleDimensions,
    ZeroDivisor,
    Unrepresentable,
}

impl Operator {
    fn precedence(self) -> u8 {
        match self {
            Self::Add | Self::Subtract => 0,
            Self::Multiply | Self::Divide => 1,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::Multiply => "multiply",
            Self::Divide => "divide",
        }
    }

    fn evaluate(self, lhs: Number, rhs: Number) -> Result<Number, InvalidOperation> {
        let dimension = match self {
            Self::Add | Self::Subtract => (lhs.dimension == rhs.dimension).then_some(lhs.dimension),
            Self::Multiply => lhs.dimension.multiply(rhs.dimension),
            Self::Divide => lhs.dimension.divide(rhs.dimension),
        }
        .ok_or(InvalidOperation::IncompatibleDimensions)?;
        let value = match self {
            Self::Add => lhs.value + rhs.value,
            Self::Subtract => lhs.value - rhs.value,
            Self::Multiply => lhs.value * rhs.value,
            Self::Divide if rhs.value == 0.0 => return Err(InvalidOperation::ZeroDivisor),
            Self::Divide => lhs.value / rhs.value,
        };
        if !value.is_finite() {
            return Err(InvalidOperation::Unrepresentable);
        }
        Ok(Number { dimension, value })
    }
}
