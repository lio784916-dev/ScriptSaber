use std::ops::Range;

use scriptsaber_lang::{CoordinateProvenance, SceneHandle};
use serde_json::{Value, json};

use crate::authoring::{Result, geometry};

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
mod tests {
    use super::*;
    use scriptsaber_lang::{CoordinateReference, EditableCoordinate};

    #[test]
    fn ranges_use_original_utf8_coordinates_across_boundary_insertions() {
        let source = "\u{feff}猫\r\nab";
        let edits = [
            Replacement {
                range: 3..6,
                text: "犬".into(),
            },
            Replacement {
                range: 6..8,
                text: "\n".into(),
            },
            Replacement {
                range: 8..8,
                text: "!".into(),
            },
            Replacement {
                range: 8..9,
                text: "A".into(),
            },
        ];
        let (changed, reverse) = apply(source, &edits);
        assert_eq!(changed, "\u{feff}犬\n!Ab");
        assert_eq!(apply(&changed, &reverse).0, source);
    }

    #[test]
    fn reverse_preserves_the_order_of_adjacent_deletions() {
        let source = "\u{feff}猫\r\n";
        let edits = [
            Replacement {
                range: 3..6,
                text: String::new(),
            },
            Replacement {
                range: 6..8,
                text: String::new(),
            },
        ];
        let (changed, reverse) = apply(source, &edits);
        assert_eq!(changed, "\u{feff}");
        assert_eq!(apply(&changed, &reverse).0, source);
    }

    #[test]
    fn an_unavailable_requested_axis_rejects_the_entire_motion() {
        let source = "shared_y: (-15mm, shared_y)";
        let handle = SceneHandle {
            step: 4,
            role: "control1".to_owned(),
            position_m: [-0.015, 0.008],
            coordinates: [Some(11..14), None],
            argument_span: 10..27,
            role_span: None,
            provenance: [
                CoordinateProvenance {
                    expression_span: 11..16,
                    editable: Some(EditableCoordinate {
                        number_span: 11..14,
                        unit: "mm",
                    }),
                    references: Vec::new(),
                },
                CoordinateProvenance {
                    expression_span: 18..26,
                    editable: None,
                    references: vec![CoordinateReference {
                        reference_span: 18..26,
                        binding_span: 0..8,
                    }],
                },
            ],
        };
        for y in [7.0, 8.0] {
            let error = drag_replacements(source, &handle, [Some(-12.0), Some(y)], ['X', 'Y'])
                .err()
                .unwrap();
            assert!(error.to_string().contains("Y expression bytes 18..26"));
            assert!(error.to_string().contains("binding bytes 0..8"));
        }

        let edits = drag_replacements(source, &handle, [Some(-12.0), None], ['X', 'Y']).unwrap();
        assert_eq!(apply(source, &edits).0, "shared_y: (-12mm, shared_y)");
    }
}
