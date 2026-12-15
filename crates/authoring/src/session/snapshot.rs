use std::{collections::HashSet, fmt::Write, ops::Range, sync::Arc};

use toml::{Table, Value};

use crate::{Result, SaberView, Swing, ViewSettings};

use super::{
    Session,
    events::EventTimeline,
    preview::{Anchor, Evaluation, Preview, Resolution, StopRequest, StopReset},
};

const FORMAT: &str = "scriptsaber-studio-state";
const VERSION: i64 = 11;

impl Session {
    pub fn restore(text: &str) -> Result<Self> {
        let state: Table = text.strip_prefix('\u{feff}').unwrap_or(text).parse()?;
        let version = state.get("version").and_then(Value::as_integer);
        let format = state.get("format").and_then(Value::as_str);
        let version = version
            .filter(|_| format == Some(FORMAT))
            .ok_or("state requires the ScriptSaber Studio format and an integer version")?;
        if version != VERSION {
            return Err(format!("unsupported state version: {version}").into());
        }
        require_known_fields(
            &state,
            &[
                "format",
                "version",
                "document",
                "sources",
                "cursor",
                "execution",
                "view",
                "playback",
                "events",
            ],
            "state",
        )?;

        let document = table(&state, "document")?;
        let sources = table(&state, "sources")?;
        let cursor = table(&state, "cursor")?;
        require_known_fields(
            document,
            &["name", "saved", "base", "current"],
            "[document]",
        )?;
        require_known_fields(cursor, &["line", "column"], "[cursor]")?;
        let name = document
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .ok_or("state requires a document name")?;
        let saved_ref = referenced_source(document, sources, "document", "saved")?;
        let base_ref = if document.contains_key("base") {
            referenced_source(document, sources, "document", "base")?
        } else {
            saved_ref
        };
        let current_ref = referenced_source(document, sources, "document", "current")?;
        let view = if state.contains_key("view") {
            restore_view(table(&state, "view")?)?
        } else {
            ViewSettings::default()
        };

        let events = match state.get("events") {
            Some(Value::String(value)) => EventTimeline::parse(value)?,
            Some(_) => return Err("state events must be a JSON array in a string".into()),
            None => EventTimeline::default(),
        };
        let preview_time_s = if state.contains_key("playback") {
            let playback = table(&state, "playback")?;
            require_known_fields(playback, &["time_s"], "[playback]")?;
            let time_s = numeric_field(playback, "time_s", "playback")?;
            if !time_s.is_finite() || time_s < 0.0 {
                return Err("playback time must be finite and nonnegative".into());
            }
            time_s
        } else {
            0.0
        };
        let current: Arc<str> = current_ref.text.into();
        let revision = 1;
        let execution = table(&state, "execution")?;
        let evaluation = Evaluation::new(current.clone(), revision, 0);
        let (preview, last_revision) = restore_preview(
            execution,
            sources,
            saved_ref,
            base_ref,
            current_ref,
            evaluation,
        )?;
        let saved: Arc<str> = saved_ref.text.into();
        let base = if base_ref.key == saved_ref.key {
            saved.clone()
        } else {
            base_ref.text.into()
        };
        let mut session = Self {
            name: name.to_owned(),
            document_id: revision,
            saved,
            base,
            current,
            line: 1,
            column: 1,
            preview,
            revision,
            last_revision,
            last_edit_id: 0,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            view,
            events,
            preview_time_s,
        };
        let line = cursor.get("line").and_then(Value::as_integer).unwrap_or(0);
        let column = cursor
            .get("column")
            .and_then(Value::as_integer)
            .unwrap_or(0);
        session.move_cursor(line, column)?;
        Ok(session)
    }

    pub fn snapshot(&self) -> Result<String> {
        if self.drag.is_some() {
            return Err("commit or cancel the active edit before dumping the session".into());
        }
        let preview = &self.preview;
        let displayed_stop = preview.displayed.stop();
        let mut sources = Vec::new();
        let saved_ref = remember_source(&mut sources, &self.saved);
        let base_line = if self.base != self.saved {
            let base_ref = remember_source(&mut sources, &self.base);
            format!("base = \"source_{base_ref}\"\n")
        } else {
            String::new()
        };
        let current_ref = remember_source(&mut sources, &self.current);
        let mut out = format!(
            "format = \"{FORMAT}\"\nversion = {VERSION}\n\n\
             {events}[document]\nname = {}\nsaved = \"source_{saved_ref}\"\n{base_line}current = \"source_{current_ref}\"\n\n\
             [cursor]\nline = {}\ncolumn = {}\n\n",
            toml_string(&self.name),
            self.line,
            self.column,
            events = if self.events.is_empty() {
                String::new()
            } else {
                format!(
                    "events = {}\n\n",
                    toml_string(&self.events.json().to_string())
                )
            },
        );
        let displayed_ref = remember_source(&mut sources, &preview.displayed.text);
        writeln!(
            out,
            "[execution]\ndisplayed_source = \"source_{displayed_ref}\"\ndisplayed_stop = {displayed_stop}",
        )
        .expect("write to String");
        match &preview.request {
            StopRequest::Zero(Some(reset)) => {
                writeln!(out, "reset_reason = \"{}\"", reset.reason()).expect("write to String");
            }
            StopRequest::Operation(anchor) => {
                let origin = &anchor.origin;
                let origin_ref = remember_source(&mut sources, &origin.text);
                writeln!(
                    out,
                    "\n[execution.requested]\nsource = \"source_{origin_ref}\"\nstop = {}\noperation = {}\ntarget = {}\n\
                     name_range = [{}, {}]\ncall_range = [{}, {}]",
                    origin.stop,
                    toml_string(&origin.operation),
                    toml_string(&origin.target),
                    anchor.name_span.start,
                    anchor.name_span.end,
                    anchor.call_span.start,
                    anchor.call_span.end,
                )
                .expect("write to String");
            }
            StopRequest::Zero(None) => {}
        }
        out.push('\n');
        if self.view != ViewSettings::default() {
            write_view(&mut out, self.view);
        }
        if self.preview_time_s != 0.0 {
            writeln!(out, "[playback]\ntime_s = {:?}\n", self.preview_time_s,)
                .expect("write to String");
        }
        out.push_str("[sources]\n");
        for (index, text) in sources.into_iter().enumerate() {
            write!(out, "source_{} = ", index + 1).expect("write to String");
            append_toml_body(&mut out, text);
        }
        Ok(out)
    }
}

fn write_view(out: &mut String, view: ViewSettings) {
    for (side, saber) in [("left", view.left), ("right", view.right)] {
        writeln!(
            out,
            "[view.{side}]\nvisible = {}\nposition_m = {:?}\nrotation_deg = {:?}\nspeed_mps = {:?}\n",
            saber.visible, saber.position_m, saber.rotation_deg, saber.speed_mps,
        )
        .expect("write to String");
    }
    if let Swing::Playing(cycle) = view.swing {
        writeln!(
            out,
            "[view.swing_playback]\nbpm = {:?}\nphase = {:?}\n",
            cycle.bpm(),
            cycle.phase(),
        )
        .expect("write to String");
    }
}

fn restore_view(view: &Table) -> Result<ViewSettings> {
    require_known_fields(view, &["left", "right", "swing_playback"], "[view]")?;
    let settings = ViewSettings {
        left: restore_saber(table(view, "left")?, "view.left")?,
        right: restore_saber(table(view, "right")?, "view.right")?,
        swing: if view.contains_key("swing_playback") {
            restore_swing(table(view, "swing_playback")?)?
        } else {
            Swing::Stopped
        },
    };
    settings.validate()?;
    Ok(settings)
}

fn restore_swing(swing: &Table) -> Result<Swing> {
    require_known_fields(swing, &["bpm", "phase"], "[view.swing_playback]")?;
    Swing::playing(
        numeric_field(swing, "bpm", "view.swing_playback")?,
        numeric_field(swing, "phase", "view.swing_playback")?,
    )
}

fn restore_saber(saber: &Table, section: &str) -> Result<SaberView> {
    require_known_fields(
        saber,
        &["visible", "position_m", "rotation_deg", "speed_mps"],
        section,
    )?;
    Ok(SaberView {
        visible: bool_field(saber, "visible", section)?,
        position_m: numeric_vector(saber, "position_m", section)?,
        rotation_deg: numeric_vector(saber, "rotation_deg", section)?,
        speed_mps: numeric_field(saber, "speed_mps", section)? as f32,
    })
}

fn bool_field(table: &Table, field: &str, section: &str) -> Result<bool> {
    table
        .get(field)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("state requires a boolean {section}.{field}").into())
}

fn numeric_field(table: &Table, field: &str, section: &str) -> Result<f64> {
    table
        .get(field)
        .and_then(numeric_value)
        .ok_or_else(|| format!("state requires a number for {section}.{field}").into())
}

fn numeric_vector(table: &Table, field: &str, section: &str) -> Result<[f64; 3]> {
    let vector = table
        .get(field)
        .and_then(Value::as_array)
        .and_then(|value| {
            let [x, y, z] = value.as_slice() else {
                return None;
            };
            Some([numeric_value(x)?, numeric_value(y)?, numeric_value(z)?])
        });
    vector.ok_or_else(|| format!("state requires three numbers for {section}.{field}").into())
}

fn numeric_value(value: &Value) -> Option<f64> {
    value
        .as_float()
        .or_else(|| value.as_integer().map(|integer| integer as f64))
}

fn restore_preview(
    execution: &Table,
    sources: &Table,
    saved_ref: Source<'_>,
    base_ref: Source<'_>,
    current_ref: Source<'_>,
    current: Evaluation,
) -> Result<(Preview, u64)> {
    require_known_fields(
        execution,
        &[
            "displayed_source",
            "displayed_stop",
            "reset_reason",
            "requested",
        ],
        "[execution]",
    )?;
    let displayed_ref = referenced_source(execution, sources, "execution", "displayed_source")?;
    let displayed_stop = execution
        .get("displayed_stop")
        .and_then(nonnegative_integer)
        .ok_or("state requires a nonnegative integer execution.displayed_stop")?;
    let reset = execution.get("reset_reason").map(parse_reset).transpose()?;
    let requested = execution
        .get("requested")
        .map(|request| {
            request
                .as_table()
                .ok_or("state requires an [execution.requested] table")
        })
        .transpose()?;
    if reset.is_some() && requested.is_some() {
        return Err("execution.reset_reason requires a zero stop request".into());
    }

    let origin_ref = requested
        .map(|request| referenced_source(request, sources, "execution.requested", "source"))
        .transpose()?;
    let mut keys = vec![
        saved_ref.key,
        base_ref.key,
        current_ref.key,
        displayed_ref.key,
    ];
    keys.extend(origin_ref.map(|origin| origin.key));
    require_known_fields(sources, &keys, "[sources]")?;
    let mut bodies = HashSet::new();
    if sources
        .values()
        .filter_map(Value::as_str)
        .any(|text| !bodies.insert(text))
    {
        return Err("duplicate source text must share one reference in [sources]".into());
    }

    let mut last_revision = current.revision;
    let previous_display = if displayed_ref.key != current_ref.key {
        last_revision += 1;
        let previous = Evaluation::new(displayed_ref.text.into(), last_revision, displayed_stop);
        if previous.geometry.steps.is_empty() {
            return Err("execution.displayed_source has no completed geometry stops".into());
        }
        if previous.stop() != displayed_stop {
            return Err(
                "execution.displayed_stop exceeds the displayed source's geometry stops".into(),
            );
        }
        Some(previous)
    } else {
        None
    };

    let (current, request) = if let Some((requested, origin_ref)) = requested.zip(origin_ref) {
        let origin = if origin_ref.key == current_ref.key {
            current.clone()
        } else if let Some(previous) = &previous_display
            && origin_ref.key == displayed_ref.key
        {
            previous.clone()
        } else {
            last_revision += 1;
            Evaluation::new(origin_ref.text.into(), last_revision, 0)
        };
        restore_operation(requested, current, &origin)?
    } else {
        (current, StopRequest::Zero(reset))
    };

    let needs_previous = current.stop() == 0 && matches!(request, StopRequest::Operation(_));
    let displayed = match previous_display {
        Some(previous) if needs_previous => previous,
        None if !needs_previous && displayed_stop == current.stop() => current.clone(),
        None if !needs_previous => {
            return Err(
                "execution.displayed_stop does not match the current source's restored stop".into(),
            );
        }
        _ => return Err("execution.displayed_source is inconsistent with the stop request".into()),
    };
    Ok((
        Preview {
            current,
            displayed,
            request,
        },
        last_revision,
    ))
}

fn restore_operation(
    requested: &Table,
    current: Evaluation,
    origin: &Evaluation,
) -> Result<(Evaluation, StopRequest)> {
    require_known_fields(
        requested,
        &[
            "source",
            "stop",
            "operation",
            "target",
            "name_range",
            "call_range",
        ],
        "[execution.requested]",
    )?;
    let stop = requested
        .get("stop")
        .and_then(nonnegative_integer)
        .filter(|&stop| (1..=origin.geometry.steps.len()).contains(&stop))
        .ok_or("execution.requested.stop must reference a completed stop in its source")?;
    let mut anchor = Anchor::new(origin, stop);
    if requested.get("operation").and_then(Value::as_str) != Some(&anchor.origin.operation)
        || requested.get("target").and_then(Value::as_str) != Some(&anchor.origin.target)
    {
        return Err("execution.requested operation and target must match its source stop".into());
    }
    let name_span = source_range(requested, "name_range", &current.text)?;
    let call_span = source_range(requested, "call_range", &current.text)?;
    if name_span.start < call_span.start || name_span.end > call_span.end {
        return Err("execution.requested.name_range must be within call_range".into());
    }
    let current = if origin.revision == current.revision {
        if name_span != anchor.name_span || call_span != anchor.call_span {
            return Err("execution.requested ranges do not match the current source stop".into());
        }
        current.at(stop)
    } else {
        anchor.name_span = name_span;
        anchor.call_span = call_span;
        if !matches!(anchor.resolve(&current), Resolution::Pending) {
            return Err("execution.requested is no longer pending in the current source".into());
        }
        current.at(anchor.reached_while_pending(&current))
    };
    Ok((current, StopRequest::Operation(anchor)))
}

fn parse_reset(value: &Value) -> Result<StopReset> {
    [StopReset::Missing, StopReset::Ambiguous]
        .into_iter()
        .find(|reset| value.as_str() == Some(reset.reason()))
        .ok_or_else(|| {
            "execution.reset_reason must be missing-operation or ambiguous-operation".into()
        })
}

fn source_range(requested: &Table, field: &str, text: &str) -> Result<Range<usize>> {
    let range = || {
        let [start, end] = requested.get(field)?.as_array()?.as_slice() else {
            return None;
        };
        let start = nonnegative_integer(start)?;
        let end = nonnegative_integer(end)?;
        (start <= end && text.is_char_boundary(start) && text.is_char_boundary(end))
            .then_some(start..end)
    };
    range().ok_or_else(|| {
        format!(
            "execution.requested.{field} must be an ordered UTF-8 byte range in the current source"
        )
        .into()
    })
}

fn nonnegative_integer(value: &Value) -> Option<usize> {
    usize::try_from(value.as_integer()?).ok()
}

#[derive(Clone, Copy)]
struct Source<'a> {
    key: &'a str,
    text: &'a str,
}

fn referenced_source<'a>(
    table: &'a Table,
    sources: &'a Table,
    section: &str,
    field: &str,
) -> Result<Source<'a>> {
    let resolved = || {
        let key = table.get(field)?.as_str()?;
        Some(Source {
            key,
            text: sources.get(key)?.as_str()?,
        })
    };
    let source = resolved()
        .ok_or_else(|| format!("{section}.{field} must reference a string in [sources]"))?;
    super::validate_source(source.text)?;
    Ok(source)
}

fn remember_source<'a>(sources: &mut Vec<&'a str>, text: &'a str) -> usize {
    if let Some(index) = sources.iter().position(|&source| source == text) {
        return index + 1;
    }
    sources.push(text);
    sources.len()
}

fn table<'a>(state: &'a Table, name: &str) -> Result<&'a Table> {
    state
        .get(name)
        .and_then(Value::as_table)
        .ok_or_else(|| format!("state requires a [{name}] table").into())
}

fn require_known_fields(table: &Table, known: &[&str], section: &str) -> Result<()> {
    let mut unknown: Vec<_> = table
        .keys()
        .filter(|key| !known.contains(&key.as_str()))
        .collect();
    if !unknown.is_empty() {
        unknown.sort_unstable();
        let names = unknown
            .into_iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!("unsupported fields in {section}: {names}").into());
    }
    Ok(())
}

fn toml_string(text: &str) -> String {
    // JSON and TOML basic strings share these escapes. TOML also forbids raw DEL.
    serde_json::to_string(text)
        .expect("serializing a string to JSON cannot fail")
        .replace('\u{7f}', "\\u007f")
}

fn append_toml_body(out: &mut String, text: &str) {
    let needs_escape = text.contains("'''")
        || text
            .bytes()
            .any(|byte| matches!(byte, 0..=8 | 11..=31 | 127));
    if needs_escape {
        out.push_str("\"\"\"\n");
        for (index, line) in text.split('\n').enumerate() {
            if index != 0 {
                out.push('\n');
            }
            let quoted = toml_string(line);
            out.push_str(&quoted[1..quoted.len() - 1]);
        }
        out.push_str("\"\"\"\n");
    } else {
        // TOML removes the first newline after the opening delimiter.
        writeln!(out, "'''\n{text}'''").expect("writing to a string cannot fail");
    }
}
