use std::{collections::HashSet, fmt::Write, ops::Range, sync::Arc};

use scriptsaber_core::Diagnostic;
use toml::{Table, Value};

use crate::{Camera, Result, SaberView, ViewSettings};

use super::{
    Session,
    preview::{Anchor, Evaluation, Preview, Resolution, StopRequest, StopReset},
};

const FORMAT: &str = "scriptsaber-studio-state";
const EDIT_STATE_VERSION: i64 = 1;
const EXECUTION_STATE_VERSION: i64 = 2;
const SHARED_STATE_VERSION: i64 = 3;
const VIEW_STATE_VERSION: i64 = 4;

impl Session {
    pub fn restore(text: &str) -> Result<Self> {
        let state: Table = text.strip_prefix('\u{feff}').unwrap_or(text).parse()?;
        let version = state.get("version").and_then(Value::as_integer);
        let format = state.get("format").and_then(Value::as_str);
        let version = version
            .filter(|_| format == Some(FORMAT))
            .ok_or("state requires the ScriptSaber Studio format and an integer version")?;
        let fields: &[_] = match version {
            EDIT_STATE_VERSION => &["format", "version", "document", "sources", "cursor"],
            EXECUTION_STATE_VERSION | SHARED_STATE_VERSION => &[
                "format",
                "version",
                "document",
                "sources",
                "cursor",
                "execution",
            ],
            VIEW_STATE_VERSION => &[
                "format",
                "version",
                "document",
                "sources",
                "cursor",
                "execution",
                "view",
            ],
            _ => return Err(format!("unsupported state version: {version}").into()),
        };
        require_known_fields(&state, fields, "state")?;

        let document = table(&state, "document")?;
        let sources = table(&state, "sources")?;
        let cursor = table(&state, "cursor")?;
        require_known_fields(document, &["name", "saved", "current"], "[document]")?;
        require_known_fields(cursor, &["line", "column"], "[cursor]")?;
        let name = document
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .ok_or("state requires a document name")?;
        let saved_ref = referenced_source(document, sources, "document", "saved")?;
        let current_ref = referenced_source(document, sources, "document", "current")?;
        let view = if version == VIEW_STATE_VERSION {
            restore_view(table(&state, "view")?)?
        } else {
            ViewSettings::default()
        };

        let current: Arc<str> = current_ref.text.into();
        let revision = 1;
        let preview = Preview::new(current.clone(), revision);
        let (preview, last_revision) =
            if matches!(version, SHARED_STATE_VERSION | VIEW_STATE_VERSION) {
                let execution = table(&state, "execution")?;
                restore_shared_preview(execution, sources, saved_ref, current_ref, preview.current)?
            } else {
                require_known_fields(sources, &[saved_ref.key, current_ref.key], "[sources]")?;
                let preview = if version == EXECUTION_STATE_VERSION {
                    restore_execution_preview(table(&state, "execution")?, preview)?
                } else {
                    preview
                };
                (preview, revision)
            };
        let mut session = Self {
            name: name.to_owned(),
            document_id: revision,
            saved: saved_ref.text.into(),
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
        let version = if self.view == ViewSettings::default() {
            match &preview.request {
                StopRequest::Zero(None) => EDIT_STATE_VERSION,
                StopRequest::Operation(anchor)
                    if preview.current.geometry.halt.is_none()
                        && anchor.origin.revision == preview.current.revision =>
                {
                    EXECUTION_STATE_VERSION
                }
                _ => SHARED_STATE_VERSION,
            }
        } else {
            VIEW_STATE_VERSION
        };
        let mut sources = Vec::new();
        let saved_ref = remember_source(&mut sources, &self.saved);
        let current_ref = remember_source(&mut sources, &self.current);
        let mut out = format!(
            "format = \"{FORMAT}\"\nversion = {version}\n\n\
             [document]\nname = {}\nsaved = \"source_{saved_ref}\"\ncurrent = \"source_{current_ref}\"\n\n\
             [cursor]\nline = {}\ncolumn = {}\n\n",
            toml_string(&self.name),
            self.line,
            self.column,
        );
        if version == EXECUTION_STATE_VERSION {
            writeln!(out, "[execution]\nstop = {displayed_stop}\n").expect("write to String");
        }
        if matches!(version, SHARED_STATE_VERSION | VIEW_STATE_VERSION) {
            let displayed_ref = remember_source(&mut sources, &preview.displayed.text);
            writeln!(
                out,
                "[execution]\ndisplayed_source = \"source_{displayed_ref}\"\ndisplayed_stop = {displayed_stop}",
            )
            .expect("write to String");
            match &preview.request {
                StopRequest::Zero(Some(reset)) => {
                    writeln!(out, "reset_reason = \"{}\"", reset.reason())
                        .expect("write to String");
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
        }
        if version == VIEW_STATE_VERSION {
            write_view(&mut out, self.view);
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
    writeln!(out, "[view]\nframe_enabled = {}\n", view.frame_enabled).expect("write to String");
    let camera = view.camera;
    writeln!(
        out,
        "[view.camera]\ntarget_m = {:?}\nyaw_deg = {:?}\npitch_deg = {:?}\nroll_deg = {:?}\ndistance_m = {:?}\n",
        camera.target_m, camera.yaw_deg, camera.pitch_deg, camera.roll_deg, camera.distance_m,
    )
    .expect("write to String");
    for (side, saber) in [("left", view.left), ("right", view.right)] {
        writeln!(
            out,
            "[view.{side}]\nvisible = {}\nposition_m = {:?}\nrotation_deg = {:?}\nspeed_mps = {:?}\n",
            saber.visible, saber.position_m, saber.rotation_deg, saber.speed_mps,
        )
        .expect("write to String");
    }
}

fn restore_view(view: &Table) -> Result<ViewSettings> {
    require_known_fields(
        view,
        &["frame_enabled", "camera", "left", "right"],
        "[view]",
    )?;
    let camera = table(view, "camera")?;
    require_known_fields(
        camera,
        &["target_m", "yaw_deg", "pitch_deg", "roll_deg", "distance_m"],
        "[view.camera]",
    )?;
    let settings = ViewSettings {
        camera: Camera {
            target_m: numeric_vector(camera, "target_m", "view.camera")?,
            yaw_deg: numeric_field(camera, "yaw_deg", "view.camera")?,
            pitch_deg: numeric_field(camera, "pitch_deg", "view.camera")?,
            roll_deg: numeric_field(camera, "roll_deg", "view.camera")?,
            distance_m: numeric_field(camera, "distance_m", "view.camera")?,
        },
        left: restore_saber(table(view, "left")?, "view.left")?,
        right: restore_saber(table(view, "right")?, "view.right")?,
        frame_enabled: bool_field(view, "frame_enabled", "view")?,
    };
    settings.validate()?;
    Ok(settings)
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

fn restore_execution_preview(execution: &Table, preview: Preview) -> Result<Preview> {
    require_known_fields(execution, &["stop"], "[execution]")?;
    let stop = execution
        .get("stop")
        .and_then(Value::as_integer)
        .and_then(|stop| usize::try_from(stop).ok())
        .filter(|&stop| stop > 0)
        .ok_or("state requires a positive integer execution.stop")?;
    if let Some(halt) = &preview.current.geometry.halt {
        let diagnostic = &halt.diagnostic;
        return Err(Diagnostic {
            message: diagnostic.message.clone(),
            byte_offset: diagnostic.byte_offset,
            line: diagnostic.line,
            column: diagnostic.column,
        }
        .into());
    }
    let total = preview.current.geometry.steps.len();
    if stop > total {
        return Err(format!("state execution.stop {stop} exceeds {total} geometry stops").into());
    }
    Ok(preview.select_current(stop))
}

fn restore_shared_preview(
    execution: &Table,
    sources: &Table,
    saved_ref: Source<'_>,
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
    let mut keys = vec![saved_ref.key, current_ref.key, displayed_ref.key];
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
        current.at(current.geometry.steps.len())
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
    resolved()
        .ok_or_else(|| format!("{section}.{field} must reference a string in [sources]").into())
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
