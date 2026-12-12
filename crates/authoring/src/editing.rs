use std::ops::Range;

use scriptsaber_lang::{CoordinateProvenance, SceneHandle};
use serde_json::{Value, json};

use crate::{Result, geometry};

pub struct Replacement {
    pub(crate) range: Range<usize>,
    pub(crate) text: String,
}

#[derive(Clone, Copy)]
enum LengthUnit {
    Millimeter,
    Centimeter,
    Meter,
}

impl LengthUnit {
    fn parse(unit: &str) -> Result<Self> {
        match unit {
            "mm" => Ok(Self::Millimeter),
            "cm" => Ok(Self::Centimeter),
            "m" => Ok(Self::Meter),
            _ => Err("control coordinate has no length unit".into()),
        }
    }

    fn per_meter(self) -> f64 {
        match self {
            Self::Millimeter => 1000.0,
            Self::Centimeter => 100.0,
            Self::Meter => 1.0,
        }
    }
}

pub fn control(handle: &SceneHandle) -> Value {
    let coordinates = handle.provenance.each_ref().map(|origin| {
        origin.editable.as_ref().map(|literal| {
            json!({
                "start": literal.number_span.start,
                "end": literal.number_span.end,
                "unit": literal.unit,
            })
        })
    });
    let provenance: [_; 2] = std::array::from_fn(|axis| {
        let origin = &handle.provenance[axis];
        let references: Vec<_> = origin
            .references
            .iter()
            .map(|reference| {
                json!({
                    "reference": geometry::span(&reference.reference_span),
                    "binding": geometry::span(&reference.binding_span),
                })
            })
            .collect();
        json!({
            "expression": geometry::span(&origin.expression_span),
            "editable": coordinates[axis],
            "references": references,
        })
    });
    json!({
        "step": handle.step,
        "role": handle.role,
        "positionMm": handle.position_m.map(|value| geometry::display_measurement(value, 1000.0)),
        "coordinates": coordinates,
        "argument": geometry::span(&handle.argument_span),
        "roleSpan": handle.role_span.as_ref().map(geometry::span),
        "provenance": provenance,
    })
}

pub fn readonly_control_details(handle: &SceneHandle, [first, second]: [char; 2]) -> String {
    format!(
        "control has no directly editable literal ({}, {})",
        coordinate_details(first, &handle.provenance[0]),
        coordinate_details(second, &handle.provenance[1]),
    )
}

fn coordinate_details(axis: char, origin: &CoordinateProvenance) -> String {
    let span = &origin.expression_span;
    let mut details = format!("{axis} expression bytes {}..{}", span.start, span.end);
    for reference in &origin.references {
        let reference_span = &reference.reference_span;
        let binding = &reference.binding_span;
        details.push_str(&format!(
            ", reference bytes {}..{} points to binding bytes {}..{}",
            reference_span.start, reference_span.end, binding.start, binding.end,
        ));
    }
    details
}

pub fn drag_replacements(
    source: &str,
    handle: &SceneHandle,
    position_mm: [Option<f64>; 2],
    axes: [char; 2],
) -> Result<Vec<Replacement>> {
    let mut edits = Vec::with_capacity(position_mm.len());
    for (axis, (position, label)) in position_mm.into_iter().zip(axes).enumerate() {
        let Some(mm) = position else { continue };
        let origin = &handle.provenance[axis];
        let literal = origin.editable.as_ref().ok_or_else(|| {
            format!(
                "control coordinate {label} has no directly editable literal ({})",
                coordinate_details(label, origin),
            )
        })?;
        let meters = (mm / 1000.0) as f32;
        if !meters.is_finite() || (meters == 0.0 && mm != 0.0) {
            return Err(
                format!("control coordinate {label} must be representable in meters").into(),
            );
        }
        if meters == handle.position_m[axis] {
            continue;
        }
        let range = literal.number_span.clone();
        let unit = LengthUnit::parse(literal.unit)?;
        let value = mm / (1000.0 / unit.per_meter());
        let text = format_number(&source[range.clone()], unit, value, meters);
        edits.push(Replacement { range, text });
    }
    edits.sort_unstable_by_key(|edit| edit.range.start);
    Ok(edits)
}

fn format_number(original: &str, unit: LengthUnit, value: f64, meters: f32) -> String {
    let digits = original.trim_start_matches(['+', '-']);
    let (integer, decimal_places) = digits
        .split_once('.')
        .map_or((digits, 0), |(integer, fraction)| (integer, fraction.len()));
    let absolute = value.abs();
    // 64 fractional digits distinguish even the smallest f32 coordinate in meters.
    let precision = decimal_places.min(64);
    let rounded = format!("{absolute:.precision$}");
    let mut digits = if rounded
        .parse::<f64>()
        .is_ok_and(|rounded| (rounded / unit.per_meter()) as f32 == meters.abs())
    {
        let mut rounded = rounded;
        rounded.extend(std::iter::repeat_n('0', decimal_places - precision));
        rounded
    } else {
        absolute.to_string()
    };
    if integer.starts_with('0') {
        let width = digits
            .split_once('.')
            .map_or(digits.len(), |(left, _)| left.len());
        if width < integer.len() {
            digits.insert_str(0, &"0".repeat(integer.len() - width));
        }
    }
    if value.is_sign_negative() {
        digits.insert(0, '-');
    } else if original.starts_with('+') {
        digits.insert(0, '+');
    }
    digits
}

pub fn apply(source: &str, edits: &[Replacement]) -> (String, Vec<Replacement>) {
    let mut changed = String::with_capacity(source.len());
    let mut reverse = Vec::with_capacity(edits.len());
    let mut end = 0;
    for edit in edits {
        changed.push_str(&source[end..edit.range.start]);
        let start = changed.len();
        changed.push_str(&edit.text);
        reverse.push(Replacement {
            range: start..changed.len(),
            text: source[edit.range.clone()].to_owned(),
        });
        end = edit.range.end;
    }
    changed.push_str(&source[end..]);
    (changed, reverse)
}

pub fn move_offset(offset: usize, edits: &[Replacement], reverse: &[Replacement]) -> usize {
    let mut moved = offset;
    for (edit, inverse) in edits.iter().zip(reverse) {
        if offset < edit.range.start {
            break;
        }
        if offset < edit.range.end {
            return inverse.range.start + (offset - edit.range.start).min(inverse.range.len());
        }
        moved = inverse.range.end + (offset - edit.range.end);
    }
    moved
}

#[cfg(test)]
#[path = "../tests/internal/editing.rs"]
mod tests;
