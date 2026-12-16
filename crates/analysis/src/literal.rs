use std::ops::Range;

use scriptsaber_model::{
    ValueType,
    catalog::{Operation, ParameterHint},
};

/// Parsed value of an editable literal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LiteralValue {
    /// Numeric value in the analysis units (degrees for angles).
    Number {
        value: f64,
        /// Original suffix, empty for a unitless literal.
        unit: &'static str,
        /// Whether the argument requires an integer.
        integer: bool,
    },
    /// Red, green and blue channels from a source HEX literal.
    Color([u8; 3]),
    Bool(bool),
    Enum {
        value: &'static str,
        candidates: &'static [&'static str],
    },
}

/// One editable value in this source version.
#[derive(Clone, Debug, PartialEq)]
pub struct EditableLiteral {
    /// Zero-based, half-open UTF-8 byte range, including any numeric sign and suffix.
    pub range: Range<usize>,
    pub value_type: ValueType,
    pub value: LiteralValue,
}

pub(super) fn enum_candidates(
    operation: &Operation,
    parameter: &ParameterHint,
) -> &'static [&'static str] {
    match parameter.value_type {
        _ if operation.result == ValueType::Particle => {
            scriptsaber_model::catalog::particle_choices(parameter.name)
        }
        _ if operation.result == ValueType::Trail && parameter.name == "blend" => {
            &["additive", "alpha"]
        }
        ValueType::Axis => &["u", "v"],
        ValueType::Pivot => &["center"],
        ty => ty.transform_axes(),
    }
}
