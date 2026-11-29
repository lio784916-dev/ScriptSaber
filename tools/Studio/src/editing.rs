use std::ops::Range;

use scriptsaber_core::SceneHandle;
use serde_json::{Value, json};

use crate::{Result, geometry};

pub struct Drag {
    pub id: u64,
    pub handle: SceneHandle,
    pub draft: Option<Draft>,
}

pub struct Draft {
    pub sequence: u64,
    pub revision: u64,
    pub text: String,
    pub replacements: Vec<Replacement>,
}

pub struct Replacement {
    range: Range<usize>,
    text: String,
}

#[derive(Clone, Copy)]
enum LengthUnit {
    Millimeter,
    Centimeter,
    Meter,
}

impl LengthUnit {
    fn at(source: &str, end: usize) -> Result<Self> {
        let suffix = &source[end..];
        if suffix.starts_with("mm") {
            Ok(Self::Millimeter)
        } else if suffix.starts_with("cm") {
            Ok(Self::Centimeter)
        } else if suffix.starts_with('m') {
            Ok(Self::Meter)
        } else {
            Err("control coordinate has no length unit".into())
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Millimeter => "mm",
            Self::Centimeter => "cm",
            Self::Meter => "m",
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

pub fn control(source: &str, handle: &SceneHandle) -> Result<Value> {
    let mut coordinates = [Value::Null, Value::Null];
    for (axis, range) in handle.coordinates.iter().enumerate() {
        if let Some(range) = range {
            coordinates[axis] = json!({
                "start": range.start,
                "end": range.end,
                "unit": LengthUnit::at(source, range.end)?.name(),
            });
        }
    }
    Ok(json!({
        "step": handle.step,
        "role": handle.role,
        "positionMm": handle.position_m.map(|value| geometry::display_measurement(value, 1000.0)),
        "coordinates": coordinates,
    }))
}

pub fn drag_replacements(
    source: &str,
    handle: &SceneHandle,
    position_mm: [Option<f64>; 2],
) -> Result<Vec<Replacement>> {
    let mut edits = Vec::with_capacity(position_mm.len());
    for (axis, (position, label)) in position_mm.into_iter().zip(['X', 'Y']).enumerate() {
        let Some(mm) = position else { continue };
        let meters = (mm / 1000.0) as f32;
        if !meters.is_finite() || (meters == 0.0 && mm != 0.0) {
            return Err(
                format!("control coordinate {label} must be representable in meters").into(),
            );
        }
        if meters == handle.position_m[axis] {
            continue;
        }
        let range = handle.coordinates[axis].clone().ok_or_else(|| {
            format!("control coordinate {label} has no directly editable literal")
        })?;
        let unit = LengthUnit::at(source, range.end)?;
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
mod tests {
    use super::*;

    #[test]
    fn an_unavailable_requested_axis_rejects_the_entire_motion() {
        let source = "(-15mm, shared_y)";
        let handle = SceneHandle {
            step: 4,
            role: "control1".to_owned(),
            position_m: [-0.015, 0.008],
            coordinates: [Some(1..4), None],
        };
        let error = drag_replacements(source, &handle, [Some(-12.0), Some(7.0)])
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "control coordinate Y has no directly editable literal"
        );

        let edits = drag_replacements(source, &handle, [Some(-12.0), None]).unwrap();
        assert_eq!(apply(source, &edits).0, "(-12mm, shared_y)");
    }
}
