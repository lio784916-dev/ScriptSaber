use std::{collections::HashMap, fmt::Write, ops::Range};

use scriptsaber_core::analysis::analyze;
use scriptsaber_model::{Dimension, SaberAdjustments, SaberDefinition};
use serde_json::value::RawValue;

use crate::catalog::Work;

pub(crate) fn valid_parent_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn parent_id(definition: &SaberDefinition) -> Option<String> {
    let meta = metadata_fields(definition.metadata_json()?).ok()?;
    serde_json::from_str(meta.get("adjustedFrom")?.get()).ok()
}

fn metadata_fields(json: &str) -> Result<HashMap<String, &RawValue>, serde_json::Error> {
    serde_json::from_str(json)
}

/// Returns no derived source when deleting it preserves the requested defaults.
pub(crate) fn source(
    base: &Work,
    parent: &Work,
    values: SaberAdjustments,
    parameters: &[f64],
) -> Result<Option<String>, serde_json::Error> {
    let mut block = String::new();
    for (key, value) in [
        ("thickness", values.thickness),
        ("length", values.length),
        ("trailLength", values.trail_length),
        ("trailOpacity", values.trail_opacity),
    ] {
        if value != 1.0 {
            writeln!(block, "    {key} = {value}").expect("write to String");
        }
    }
    if let Some([r, g, b]) = values.trail_color {
        writeln!(block, "    trailColor = #{r:02X}{g:02X}{b:02X}").expect("write to String");
    }
    if !values.show_trail {
        block.push_str("    showTrail = false\n");
    }
    for (parameter, &value) in base.definition.parameters().iter().zip(parameters) {
        if value != parameter.default {
            let unit = match parameter.dimension {
                Dimension::Scalar => "",
                Dimension::Length => "m",
                Dimension::Angle => "deg",
                Dimension::Time => "s",
                Dimension::Speed => "m / 1s",
            };
            writeln!(block, "    param.{} = {value}{unit}", parameter.name)
                .expect("write to String");
        }
    }
    if block.is_empty()
        && values == parent.definition.adjustments()
        && parameters == parent.definition.parameter_values()
    {
        return Ok(None);
    }

    let original = std::str::from_utf8(&base.source).expect("validated UTF-8 source");
    let original = original.strip_prefix('\u{feff}').unwrap_or(original);
    let mut source = original.to_owned();
    let metadata = base.definition.metadata_json().and_then(|json| {
        analyze(original)
            .metadata_ranges()
            .next()
            .map(|range| (range, json))
    });
    let adjustment = adjustment_range(original, metadata.as_ref().map(|(range, _)| range.clone()));
    let quoted_parent = serde_json::to_string(&parent.content_id)?;
    let (metadata_range, replacement) = if let Some((range, json)) = metadata {
        let fields = metadata_fields(json)?;
        let start = range.end - json.len();
        if let Some(value) = fields.get("adjustedFrom") {
            let value = value.get();
            let start = start + (value.as_ptr() as usize - json.as_ptr() as usize);
            (start..start + value.len(), quoted_parent)
        } else {
            let close = range.end - 1;
            let comma = if fields.is_empty() { "" } else { "," };
            (
                close..close,
                format!("{comma}\"adjustedFrom\": {quoted_parent}"),
            )
        }
    } else {
        (
            0..0,
            format!("meta {{\"adjustedFrom\": {quoted_parent}}}\n\n"),
        )
    };
    let mut edits = vec![(metadata_range, replacement)];
    if let Some(range) = adjustment {
        edits.push((range, String::new()));
    }
    // Apply from the end of the file to keep both original byte ranges valid.
    edits.sort_by_key(|(range, _)| std::cmp::Reverse((range.start, range.end)));
    for (range, replacement) in edits {
        source.replace_range(range, &replacement);
    }
    source.truncate(source.trim_end().len());
    write!(source, "\n\nadjust {{\n{block}}}\n").expect("write to String");
    Ok(Some(source))
}

/// The input is already valid DSL. Skip JSON, comments and nested blocks when
/// locating the optional top-level adjustment block.
fn adjustment_range(source: &str, metadata: Option<Range<usize>>) -> Option<Range<usize>> {
    let mut offset = 0;
    let mut depth = 0;
    let mut start = None;
    while let Some(byte) = source.as_bytes().get(offset) {
        let rest = &source.as_bytes()[offset..];
        if let Some(range) = metadata.as_ref().filter(|range| range.start == offset) {
            offset = range.end;
        } else if rest.starts_with(b"//") {
            offset += rest
                .iter()
                .position(|b| matches!(b, b'\n' | b'\r'))
                .unwrap_or(rest.len());
        } else if byte.is_ascii_alphabetic() || *byte == b'_' {
            let end = offset
                + rest
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                    .count();
            if depth == 0 {
                start = (&source[offset..end] == "adjust").then_some(offset);
            }
            offset = end;
        } else {
            match byte {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0
                        && let Some(start) = start
                    {
                        return Some(start..offset + 1);
                    }
                }
                b'"' => {
                    offset += 1;
                    while source.as_bytes()[offset] != b'"' {
                        offset += if source.as_bytes()[offset] == b'\\' {
                            2
                        } else {
                            1
                        };
                    }
                }
                _ => {}
            }
            offset += 1;
        }
    }
    None
}
