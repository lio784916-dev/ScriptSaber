use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use crate::analysis::top_level_words;
use scriptsaber_model::{BladeColor, Dimension, ParameterDefinition, SaberAdjustments, ValueType};

use super::{Diagnostic, Parser, number::Number, parameter_at, without_trivia};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum AdjustmentKey<'a> {
    Thickness,
    Length,
    TrailLength,
    TrailOpacity,
    TrailColor,
    ShowTrail,
    Parameter(&'a str),
}

pub(crate) const ADJUSTMENT_FIELDS: &[(&str, AdjustmentKey<'static>)] = &[
    ("thickness", AdjustmentKey::Thickness),
    ("length", AdjustmentKey::Length),
    ("trailLength", AdjustmentKey::TrailLength),
    ("trailOpacity", AdjustmentKey::TrailOpacity),
    ("trailColor", AdjustmentKey::TrailColor),
    ("showTrail", AdjustmentKey::ShowTrail),
];

impl AdjustmentKey<'_> {
    pub(crate) fn value_type(self) -> ValueType {
        match self {
            Self::TrailColor => ValueType::Color,
            Self::ShowTrail => ValueType::Bool,
            Self::Parameter(_) => ValueType::Unknown,
            _ => ValueType::Number(Dimension::Scalar),
        }
    }
}

pub(crate) struct NumericAdjustment {
    number: Number,
    span: Range<usize>,
}

impl NumericAdjustment {
    fn validate(
        &self,
        source: &str,
        key: &str,
        dimension: Dimension,
        min: f64,
        max: f64,
    ) -> Result<f64, Diagnostic> {
        if self.number.dimension != dimension {
            return Err(Diagnostic::with_span(
                source,
                self.span.clone(),
                format!("`{key}` requires a {}", dimension.label()),
            ));
        }
        if !(min..=max).contains(&self.number.value) {
            return Err(Diagnostic::with_span(
                source,
                self.span.clone(),
                format!("`{key}` must be in the range {min}..={max}"),
            ));
        }
        Ok(self.number.value)
    }
}

pub(crate) struct ParameterAdjustment<'a> {
    pub(crate) name: &'a str,
    pub(crate) name_span: Range<usize>,
    value: NumericAdjustment,
}

impl ParameterAdjustment<'_> {
    pub(crate) fn resolve(
        &self,
        source: &str,
        parameter: Option<&ParameterDefinition>,
    ) -> Result<f64, Diagnostic> {
        let parameter = parameter.ok_or_else(|| {
            Diagnostic::with_span(
                source,
                self.name_span.clone(),
                format!("unknown parameter `{}`", self.name),
            )
        })?;
        self.value.validate(
            source,
            &format!("param.{}", self.name),
            parameter.dimension,
            parameter.min,
            parameter.max,
        )
    }
}

#[derive(Default)]
pub(super) struct AdjustmentBlock<'a> {
    pub(super) end: usize,
    pub(super) adjustments: SaberAdjustments,
    pub(super) parameter_values: HashMap<&'a str, f64>,
}

/// Finds and resolves the adjustment block before source-ordered evaluation.
/// The main pass encounters any block error at the block's original position.
pub(super) fn prepare_adjustments(
    source: &str,
) -> Option<(usize, Result<AdjustmentBlock<'_>, Diagnostic>)> {
    if !source.contains("adjust") {
        return None;
    }
    let start = top_level_words(source).find_map(|(word, start)| {
        (word == "adjust" && without_trivia(&source[start + word.len()..]).starts_with('{'))
            .then_some(start)
    })?;
    let mut parser = Parser::new(source, start + "adjust".len());
    Some((start, parser.adjustment_block()))
}

pub(crate) fn adjusted_parameter_values(source: &str) -> HashMap<&str, f64> {
    match prepare_adjustments(source) {
        Some((_, Ok(block))) => block.parameter_values,
        _ => HashMap::new(),
    }
}

pub(crate) fn recover_adjustment_entry(
    source: &str,
    range: Range<usize>,
) -> Result<Option<ParameterAdjustment<'_>>, Diagnostic> {
    let mut parser = Parser::new(&source[..range.end], range.start);
    let (key, span) = parser.adjustment_key()?;
    let parameter = parser.adjustment_value(key, span, &mut SaberAdjustments::default())?;
    parser.skip_trivia();
    if !parser.rest().is_empty() {
        return Err(parser.error(parser.offset, "expected the end of the adjustment value"));
    }
    Ok(parameter)
}

impl<'a> Parser<'a> {
    pub(super) fn adjustment_block(&mut self) -> Result<AdjustmentBlock<'a>, Diagnostic> {
        self.punctuation('{')?;
        let mut block = AdjustmentBlock::default();
        let mut keys = HashSet::new();
        let mut parameters = Vec::new();
        self.skip_trivia();
        while !self.consume('}') {
            if self.rest().is_empty() {
                return Err(self.error(self.offset, "expected `}`"));
            }
            let (key, span) = self.adjustment_key()?;
            if !keys.insert(key) {
                return Err(Diagnostic::with_span(
                    self.source,
                    span,
                    "duplicate adjustment key",
                ));
            }
            if let Some(parameter) = self.adjustment_value(key, span, &mut block.adjustments)? {
                parameters.push(parameter);
            }
            let end = self.offset;
            self.skip_trivia();
            if self.offset == end && !self.rest().starts_with('}') && !self.rest().is_empty() {
                return Err(self.error(end, "expected whitespace between adjustment entries"));
            }
        }
        block.end = self.offset;
        if !parameters.is_empty() {
            let mut declarations = HashMap::new();
            for (word, start) in top_level_words(self.source) {
                if word != "param" {
                    continue;
                }
                let mut declaration = Parser::new(self.source, start + word.len());
                if let Ok((name, _)) = declaration.identifier()
                    && without_trivia(declaration.rest()).starts_with('=')
                {
                    declarations.entry(name).or_insert(start);
                }
            }
            for parameter in parameters {
                let declaration = declarations
                    .get(parameter.name)
                    .and_then(|&start| parameter_at(self.source, start).ok());
                let value = parameter.resolve(self.source, declaration.as_ref())?;
                block.parameter_values.insert(parameter.name, value);
            }
        }
        Ok(block)
    }

    fn adjustment_key(&mut self) -> Result<(AdjustmentKey<'a>, Range<usize>), Diagnostic> {
        let (word, start) = self.identifier()?;
        let key = if word == "param" {
            self.punctuation('.')?;
            AdjustmentKey::Parameter(self.identifier()?.0)
        } else if let Some((_, key)) = ADJUSTMENT_FIELDS.iter().find(|(name, _)| *name == word) {
            *key
        } else {
            return Err(self.error(start, format!("unknown adjustment key `{word}`")));
        };
        Ok((key, start..self.offset))
    }

    fn adjustment_value(
        &mut self,
        key: AdjustmentKey<'a>,
        span: Range<usize>,
        adjustments: &mut SaberAdjustments,
    ) -> Result<Option<ParameterAdjustment<'a>>, Diagnostic> {
        self.punctuation('=')?;
        self.skip_trivia();
        let start = self.offset;
        match key {
            AdjustmentKey::TrailColor => {
                let message = "expected an sRGB color in `#RRGGBB` form";
                if !self.rest().starts_with('#') {
                    return Err(self.error(start, message));
                }
                let BladeColor::FixedSrgb(color) = self.color()? else {
                    unreachable!("a hexadecimal literal is a fixed color");
                };
                adjustments.trail_color = Some(color);
            }
            AdjustmentKey::ShowTrail => {
                adjustments.show_trail = match self.take_word() {
                    "true" => true,
                    "false" => false,
                    _ => return Err(self.error(start, "expected `true` or `false`")),
                };
            }
            _ => {
                let parsed = self.number_expression(&|_| None)?;
                let value = NumericAdjustment {
                    number: parsed.number,
                    span: parsed.provenance.expression_span,
                };
                if let AdjustmentKey::Parameter(name) = key {
                    return Ok(Some(ParameterAdjustment {
                        name,
                        name_span: span.end - name.len()..span.end,
                        value,
                    }));
                }
                let (field, min) = match key {
                    AdjustmentKey::Thickness => (&mut adjustments.thickness, 0.5),
                    AdjustmentKey::Length => (&mut adjustments.length, 0.5),
                    AdjustmentKey::TrailLength => (&mut adjustments.trail_length, 0.5),
                    AdjustmentKey::TrailOpacity => (&mut adjustments.trail_opacity, 0.0),
                    _ => unreachable!("only scalar adjustment keys remain"),
                };
                *field =
                    value.validate(self.source, &self.source[span], Dimension::Scalar, min, 2.0)?
                        as f32;
            }
        }
        Ok(None)
    }
}
