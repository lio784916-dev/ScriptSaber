use std::collections::HashMap;

use scriptsaber_model::ParameterDefinition;

use super::{
    Diagnostic, GlobalValue, Parser,
    number::{Number, NumberBinding},
};

pub(crate) fn parameter_at(source: &str, start: usize) -> Result<ParameterDefinition, Diagnostic> {
    let mut parser = Parser::new(source, start + "param".len());
    let (name, at) = parser.identifier()?;
    parser.parameter_declaration(name, at)
}

impl<'a> Parser<'a> {
    pub(super) fn parameter(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
        overrides: &[f64],
        adjusted_values: &HashMap<&str, f64>,
        index: usize,
    ) -> Result<(&'a str, NumberBinding, ParameterDefinition), Diagnostic> {
        let (name, start) = self.identifier()?;
        if globals.contains_key(name) {
            return Err(self.error(start, format!("duplicate name `{name}`")));
        }
        if index >= 32 {
            return Err(self.error(start, "at most 32 parameters are supported"));
        }
        let parameter = self.parameter_declaration(name, start)?;
        let value = overrides
            .get(index)
            .copied()
            .filter(|v| !v.is_nan())
            .or_else(|| adjusted_values.get(name).copied())
            .unwrap_or(parameter.default);
        if !value.is_finite() || !(parameter.min..=parameter.max).contains(&value) {
            return Err(self.error(
                start,
                format!("parameter `{name}` value is outside its range"),
            ));
        }
        Ok((
            name,
            NumberBinding {
                number: Number {
                    dimension: parameter.dimension,
                    value,
                },
                span: start..start + name.len(),
            },
            parameter,
        ))
    }

    fn parameter_declaration(
        &mut self,
        name: &str,
        start: usize,
    ) -> Result<ParameterDefinition, Diagnostic> {
        self.punctuation('=')?;
        let default = self
            .number_binding(&|_| None, start..start + name.len())?
            .number;
        self.word("range")?;
        self.punctuation('(')?;
        let min = self
            .number_binding(&|_| None, start..start + name.len())?
            .number;
        self.punctuation(',')?;
        let max = self
            .number_binding(&|_| None, start..start + name.len())?
            .number;
        self.punctuation(')')?;
        self.word("step")?;
        self.punctuation('(')?;
        let step = self
            .number_binding(&|_| None, start..start + name.len())?
            .number;
        self.punctuation(')')?;
        if [min.dimension, max.dimension, step.dimension]
            .iter()
            .any(|d| *d != default.dimension)
        {
            return Err(self.error(start, "parameter dimensions must match"));
        }
        if min.value >= max.value
            || default.value < min.value
            || default.value > max.value
            || step.value <= 0.0
            || step.value > max.value - min.value
        {
            return Err(self.error(start, "invalid parameter range, default, or step"));
        }
        let mut label = name.to_owned();
        let before_label = self.offset;
        self.skip_trivia();
        if self.take_word() == "label" {
            self.punctuation('(')?;
            self.punctuation('"')?;
            let label_start = self.offset;
            self.take_while(|ch| !matches!(ch, '"' | '\\' | '\r' | '\n'));
            label = self.source[label_start..self.offset].to_owned();
            if !self.consume('"') {
                return Err(self.error(self.offset, "expected a single-line label without escapes"));
            }
            if label.trim().is_empty() {
                return Err(self.error(label_start, "parameter label cannot be empty"));
            }
            self.punctuation(')')?;
        } else {
            self.offset = before_label;
        }
        Ok(ParameterDefinition {
            name: name.to_owned(),
            label,
            dimension: default.dimension,
            default: default.value,
            min: min.value,
            max: max.value,
            step: step.value,
        })
    }
}
