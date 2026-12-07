use std::ops::Range;

use scriptsaber_core::{CoordinateProvenance, SceneHandle};
use serde_json::{Value, json};

use crate::authoring::{Result, geometry};

pub struct Replacement {
    pub(crate) range: Range<usize>,
    pub(crate) text: String,
}

pub fn parse_replacements(source: &str, input: &str) -> Result<Vec<Replacement>> {
    let input: Value = serde_json::from_str(input)
        .map_err(|error| format!("invalid replacement JSON ({error})"))?;
    let entries = input
        .as_array()
        .ok_or("replacements must be a JSON array")?;
    let mut replacements = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let replacement = || {
            let entry = entry.as_object().filter(|entry| entry.len() == 3)?;
            let start = usize::try_from(entry.get("start")?.as_u64()?).ok()?;
            let end = usize::try_from(entry.get("end")?.as_u64()?).ok()?;
            let text = entry.get("text")?.as_str()?;
            Some((start, end, text))
        };
        let (start, end, text) = replacement().ok_or_else(|| {
            format!("replacement {index} requires integer start and end and a string text")
        })?;
        if start > end || end > source.len() {
            return Err(
                format!("replacement {index} range {start}..{end} is out of bounds").into(),
            );
        }
        if !source.is_char_boundary(start) || !source.is_char_boundary(end) {
            return Err(format!(
                "replacement {index} range {start}..{end} splits a UTF-8 character"
            )
            .into());
        }
        replacements.push(Replacement {
            range: start..end,
            text: text.to_owned(),
        });
    }
    // Insertions at a boundary precede the replacement starting there.
    replacements.sort_unstable_by_key(|edit| (edit.range.start, edit.range.end));
    for pair in replacements.windows(2) {
        let left = &pair[0].range;
        let right = &pair[1].range;
        if left.is_empty() && right.is_empty() && left.start == right.start {
            return Err(format!("multiple insertions at byte {} are ambiguous", left.start).into());
        }
        if left.end > right.start {
            return Err(format!(
                "replacement ranges {}..{} and {}..{} overlap",
                left.start, left.end, right.start, right.end,
            )
            .into());
        }
    }
    replacements.retain(|edit| source[edit.range.clone()] != edit.text);
    Ok(replacements)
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

pub fn readonly_control_details(handle: &SceneHandle) -> String {
    format!(
        "control has no directly editable literal ({}, {})",
        coordinate_details('X', &handle.provenance[0]),
        coordinate_details('Y', &handle.provenance[1]),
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
) -> Result<Vec<Replacement>> {
    let mut edits = Vec::with_capacity(position_mm.len());
    for (axis, (position, label)) in position_mm.into_iter().zip(['X', 'Y']).enumerate() {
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
    use scriptsaber_core::{CoordinateReference, EditableCoordinate};

    #[test]
    fn ranges_use_original_utf8_coordinates_and_sort_boundary_insertions() {
        let source = "\u{feff}猫\r\nab";
        let edits = parse_replacements(
            source,
            r#"[
                {"start": 8, "end": 9, "text": "A"},
                {"start": 6, "end": 8, "text": "\n"},
                {"start": 8, "end": 8, "text": "!"},
                {"start": 3, "end": 6, "text": "犬"}
            ]"#,
        )
        .unwrap();
        let (changed, reverse) = apply(source, &edits);
        assert_eq!(changed, "\u{feff}犬\n!Ab");
        assert_eq!(apply(&changed, &reverse).0, source);
    }

    #[test]
    fn invalid_and_ambiguous_ranges_are_rejected_before_removing_noops() {
        let source = "\u{feff}猫\r\n";
        for (input, expected) in [
            ("{", "invalid replacement JSON"),
            ("{}", "must be a JSON array"),
            (
                r#"[{"start": -1, "end": 3, "text": ""}]"#,
                "requires integer start and end and a string text",
            ),
            (
                r#"[{"start": 3, "end": 6, "text": 0}]"#,
                "requires integer start and end and a string text",
            ),
            (r#"[{"start": 1, "end": 3, "text": ""}]"#, "UTF-8 character"),
            (r#"[{"start": 3, "end": 4, "text": ""}]"#, "UTF-8 character"),
            (r#"[{"start": 8, "end": 9, "text": ""}]"#, "out of bounds"),
            (r#"[{"start": 6, "end": 3, "text": ""}]"#, "out of bounds"),
            (
                r#"[{"start": 6, "end": 8, "text": ""},{"start": 7, "end": 7, "text": "x"}]"#,
                "overlap",
            ),
            (
                r#"[{"start": 6, "end": 8, "text": ""},{"start": 6, "end": 8, "text": "\r\n"}]"#,
                "overlap",
            ),
            (
                r#"[{"start": 6, "end": 6, "text": ""},{"start": 6, "end": 6, "text": "x"}]"#,
                "ambiguous",
            ),
        ] {
            let Err(error) = parse_replacements(source, input) else {
                panic!("invalid replacement succeeded: {input}");
            };
            assert!(error.to_string().contains(expected), "{input}: {error}");
        }
        assert!(
            parse_replacements(source, r#"[{"start": 3, "end": 6, "text": "猫"}]"#)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn reverse_preserves_the_order_of_adjacent_deletions() {
        let source = "\u{feff}猫\r\n";
        let edits = parse_replacements(
            source,
            r#"[{"start": 6, "end": 8, "text": ""},{"start": 3, "end": 6, "text": ""}]"#,
        )
        .unwrap();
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
            let error = drag_replacements(source, &handle, [Some(-12.0), Some(y)])
                .err()
                .unwrap();
            assert!(error.to_string().contains("Y expression bytes 18..26"));
            assert!(error.to_string().contains("binding bytes 0..8"));
        }

        let edits = drag_replacements(source, &handle, [Some(-12.0), None]).unwrap();
        assert_eq!(apply(source, &edits).0, "shared_y: (-12mm, shared_y)");
    }
}
