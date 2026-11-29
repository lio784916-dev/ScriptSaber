use std::fmt::Write;
use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};

use scriptsaber_core::{GeometryStep, SceneHandle, geometry_scene, geometry_steps};
use serde_json::{Value as Json, json};
use toml::{Table, Value};

use crate::{
    Result,
    editing::{self, Draft, Drag, Replacement},
    files, geometry, render,
};

const FORMAT: &str = "scriptsaber-studio-state";
const EDIT_STATE_VERSION: i64 = 1;
const EXECUTION_STATE_VERSION: i64 = 2;

pub struct Session {
    name: String,
    source: Option<PathBuf>,
    restored_state: Option<PathBuf>,
    saved: String,
    current: String,
    line: usize,
    column: usize,
    stop: usize,
    geometry: Option<Vec<GeometryStep>>,
    revision: u64,
    last_revision: u64,
    last_edit_id: u64,
    drag: Option<Drag>,
    undo: Vec<HistoryEdit>,
    redo: Vec<HistoryEdit>,
}

enum HistoryEdit {
    Whole {
        text: String,
        line: usize,
        column: usize,
        stop: usize,
    },
    Drag(Vec<Replacement>),
}

impl Session {
    pub fn open(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("expected a file with a Unicode name")?;
        let source = files::resolve(path)?;
        let text = files::read_text(&source)?;
        Ok(Self {
            name: name.to_owned(),
            source: Some(source),
            restored_state: None,
            saved: text.clone(),
            current: text,
            line: 1,
            column: 1,
            stop: 0,
            geometry: None,
            revision: 1,
            last_revision: 1,
            last_edit_id: 0,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn restore(state_path: &Path, source_path: Option<&Path>) -> Result<Self> {
        let state_path = files::resolve(state_path)?;
        let text = files::read_text(&state_path)?;
        let state: Table = text.strip_prefix('\u{feff}').unwrap_or(&text).parse()?;
        let version = state.get("version").and_then(Value::as_integer);
        let format = state.get("format").and_then(Value::as_str);
        let version = version
            .filter(|_| format == Some(FORMAT))
            .ok_or("state requires the ScriptSaber Studio format and an integer version")?;
        let fields: &[_] = match version {
            EDIT_STATE_VERSION => &["format", "version", "document", "sources", "cursor"],
            EXECUTION_STATE_VERSION => &[
                "format",
                "version",
                "document",
                "sources",
                "cursor",
                "execution",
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
        let (saved_ref, saved) = referenced_source(document, sources, "saved")?;
        let (current_ref, current) = referenced_source(document, sources, "current")?;
        require_known_fields(sources, &[saved_ref, current_ref], "[sources]")?;

        let source = source_path.map(files::resolve).transpose()?;
        if let Some(source) = &source
            && files::same_file(source, &state_path)?
        {
            return Err("the source file and state file must be different".into());
        }
        let mut session = Self {
            name: name.to_owned(),
            source,
            restored_state: Some(state_path),
            saved: saved.to_owned(),
            current: current.to_owned(),
            line: 1,
            column: 1,
            stop: 0,
            geometry: None,
            revision: 1,
            last_revision: 1,
            last_edit_id: 0,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
        };
        let line = cursor.get("line").and_then(Value::as_integer).unwrap_or(0);
        let column = cursor
            .get("column")
            .and_then(Value::as_integer)
            .unwrap_or(0);
        session.move_cursor(line, column)?;
        if version == EXECUTION_STATE_VERSION {
            let execution = table(&state, "execution")?;
            require_known_fields(execution, &["stop"], "[execution]")?;
            let stop = execution
                .get("stop")
                .and_then(Value::as_integer)
                .and_then(|stop| usize::try_from(stop).ok())
                .filter(|&stop| stop > 0)
                .ok_or("state requires a positive integer execution.stop")?;
            let total = session.geometry()?.len();
            if stop > total {
                return Err(
                    format!("state execution.stop {stop} exceeds {total} geometry stops").into(),
                );
            }
            session.stop = stop;
        }
        Ok(session)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn current(&self) -> &str {
        &self.current
    }

    pub fn move_cursor(&mut self, line: i64, column: i64) -> Result<()> {
        let current_line = usize::try_from(line)
            .ok()
            .and_then(|line| line.checked_sub(1))
            .and_then(|index| document_lines(&self.current).nth(index))
            .ok_or_else(|| {
                format!(
                    "cursor line must be an integer from 1 through {}",
                    document_lines(&self.current).count()
                )
            })?;
        let current_line = if line == 1 {
            current_line
                .strip_prefix('\u{feff}')
                .unwrap_or(current_line)
        } else {
            current_line
        };
        let last_column = current_line.chars().count() + 1;
        let column = usize::try_from(column)
            .ok()
            .filter(|column| (1..=last_column).contains(column))
            .ok_or_else(|| {
                format!("cursor column must be an integer from 1 through {last_column}")
            })?;
        self.line = line as usize;
        self.column = column;
        Ok(())
    }

    pub fn replace(&mut self, path: &Path) -> Result<()> {
        let text = files::read_text(path)?;
        if text != self.current {
            self.record_edit(HistoryEdit::Whole {
                text,
                line: 1,
                column: 1,
                stop: 0,
            })?;
        }
        self.line = 1;
        self.column = 1;
        Ok(())
    }

    fn geometry(&mut self) -> Result<&[GeometryStep]> {
        if self.geometry.is_none() {
            self.geometry = Some(geometry_steps(self.current.as_bytes())?);
        }
        Ok(self.geometry.as_deref().expect("geometry was loaded"))
    }

    pub fn write_steps(&mut self, out: &mut impl IoWrite) -> Result<()> {
        if let Some(draft) = self.draft() {
            geometry::write_stops(&geometry_steps(draft.text.as_bytes())?, out)
        } else {
            geometry::write_stops(self.geometry()?, out)
        }
    }

    pub fn step(&mut self, requested: Option<usize>, out: &mut impl IoWrite) -> Result<()> {
        let current_stop = self.stop;
        let draft_steps = self
            .draft()
            .map(|draft| geometry_steps(draft.text.as_bytes()))
            .transpose()?;
        let total = match &draft_steps {
            Some(steps) => steps.len(),
            None => self.geometry()?.len(),
        };
        let stop = match requested {
            Some(stop) if stop > total => {
                return Err(format!("geometry stop must be from 0 through {total}").into());
            }
            Some(stop) => stop,
            None if current_stop == total => {
                return Err(format!("already at the final geometry stop ({total})").into());
            }
            None => current_stop + 1,
        };
        let cancel = if let Some(drag) = &self.drag
            && stop != current_stop
        {
            let scene = geometry_scene(self.displayed_text().as_bytes(), stop)?;
            !scene.section.is_some_and(|section| {
                section
                    .handles
                    .iter()
                    .any(|handle| is_control(handle, drag.handle.step, &drag.handle.role))
            })
        } else {
            false
        };
        let steps = match (cancel, &draft_steps) {
            (false, Some(steps)) => steps,
            _ => self.geometry()?,
        };
        writeln!(out, "{}", geometry::view(steps, stop))?;
        out.flush()?;
        if cancel {
            self.drag = None;
        }
        self.stop = stop;
        Ok(())
    }

    pub fn controls(&self) -> Result<Json> {
        let text = self.displayed_text();
        let scene = geometry_scene(text.as_bytes(), self.stop)?;
        let mut controls = Vec::new();
        if let Some(section) = &scene.section {
            for handle in &section.handles {
                controls.push(editing::control(text, handle)?);
            }
        }
        let mut displayed = self.displayed_stop();
        displayed["controls"] = json!(controls);
        Ok(displayed)
    }

    pub fn begin_drag(
        &mut self,
        base_revision: u64,
        displayed_revision: u64,
        stop: usize,
        step: usize,
        role: &str,
    ) -> Result<Json> {
        self.require_revision(base_revision)?;
        if self.drag.is_some() {
            return Err("an edit is already active".into());
        }
        if displayed_revision != self.revision || stop != self.stop {
            return Err("displayed revision or stop is stale".into());
        }
        let scene = geometry_scene(self.current.as_bytes(), stop)?;
        let handle = scene
            .section
            .and_then(|section| {
                section
                    .handles
                    .into_iter()
                    .find(|handle| is_control(handle, step, role))
            })
            .ok_or("control is unavailable at the displayed stop")?;
        if handle.coordinates.iter().all(Option::is_none) {
            return Err("control has no directly editable literal".into());
        }
        let id = self
            .last_edit_id
            .checked_add(1)
            .ok_or("edit identifiers exhausted")?;
        self.last_edit_id = id;
        self.drag = Some(Drag {
            id,
            handle,
            draft: None,
        });
        Ok(json!({ "editId": id }))
    }

    pub fn preview_drag(
        &mut self,
        id: u64,
        sequence: u64,
        position_mm: [Option<f64>; 2],
    ) -> Result<Json> {
        let drag = self.require_drag(id)?;
        if drag
            .draft
            .as_ref()
            .is_some_and(|draft| sequence <= draft.sequence)
        {
            return Err("preview sequence must be newer than the latest accepted preview".into());
        }
        let replacements = editing::drag_replacements(&self.current, &drag.handle, position_mm)?;
        let (text, _) = editing::apply(&self.current, &replacements);
        geometry_scene(text.as_bytes(), self.stop)?;
        let revision = self.allocate_revision()?;
        self.drag.as_mut().expect("active drag was validated").draft = Some(Draft {
            sequence,
            revision,
            text,
            replacements,
        });
        Ok(json!({ "revision": revision, "stop": self.stop, "editId": id, "sequence": sequence }))
    }

    pub fn commit_edit(&mut self, id: u64, sequence: u64) -> Result<Json> {
        let draft = self
            .require_drag(id)?
            .draft
            .as_ref()
            .filter(|draft| draft.sequence == sequence)
            .ok_or("commit requires the latest accepted preview sequence")?;
        if draft.replacements.is_empty() {
            self.drag = None;
        } else {
            let revision = self.allocate_revision()?;
            let draft = self
                .drag
                .take()
                .and_then(|drag| drag.draft)
                .expect("draft was validated");
            self.record_edit_at(HistoryEdit::Drag(draft.replacements), revision);
        }
        Ok(self.displayed_stop())
    }

    pub fn cancel_edit(&mut self, id: u64) -> Result<Json> {
        self.require_drag(id)?;
        self.drag = None;
        Ok(self.displayed_stop())
    }

    pub fn undo(&mut self, base_revision: u64) -> Result<Json> {
        self.require_revision(base_revision)?;
        if self.undo.is_empty() {
            return Err("no edit to undo".into());
        }
        let revision = self.allocate_revision()?;
        let edit = self.undo.pop().expect("undo history was checked");
        let reverse = self.apply_edit(edit, revision);
        self.redo.push(reverse);
        Ok(self.displayed_stop())
    }

    pub fn redo(&mut self, base_revision: u64) -> Result<Json> {
        self.require_revision(base_revision)?;
        if self.redo.is_empty() {
            return Err("no edit to redo".into());
        }
        let revision = self.allocate_revision()?;
        let edit = self.redo.pop().expect("redo history was checked");
        let reverse = self.apply_edit(edit, revision);
        self.undo.push(reverse);
        Ok(self.displayed_stop())
    }

    fn record_edit(&mut self, edit: HistoryEdit) -> Result<()> {
        let revision = self.allocate_revision()?;
        self.record_edit_at(edit, revision);
        Ok(())
    }

    fn record_edit_at(&mut self, edit: HistoryEdit, revision: u64) {
        let reverse = self.apply_edit(edit, revision);
        self.undo.push(reverse);
        self.redo.clear();
    }

    fn apply_edit(&mut self, edit: HistoryEdit, revision: u64) -> HistoryEdit {
        self.drag = None;
        self.revision = revision;
        self.geometry = None;
        match edit {
            HistoryEdit::Whole {
                text,
                line,
                column,
                stop,
            } => HistoryEdit::Whole {
                text: std::mem::replace(&mut self.current, text),
                line: std::mem::replace(&mut self.line, line),
                column: std::mem::replace(&mut self.column, column),
                stop: std::mem::replace(&mut self.stop, stop),
            },
            HistoryEdit::Drag(edits) => {
                let cursor = cursor_offset(&self.current, self.line, self.column);
                let (text, reverse) = editing::apply(&self.current, &edits);
                let cursor = editing::move_offset(cursor, &edits, &reverse);
                (self.line, self.column) = cursor_position(&text, cursor);
                self.current = text;
                HistoryEdit::Drag(reverse)
            }
        }
    }

    fn require_revision(&self, expected: u64) -> Result<()> {
        if self.revision != expected {
            return Err(format!(
                "base revision {expected} is stale (current revision {})",
                self.revision
            )
            .into());
        }
        Ok(())
    }

    fn require_drag(&self, id: u64) -> Result<&Drag> {
        self.drag
            .as_ref()
            .filter(|drag| drag.id == id)
            .ok_or_else(|| format!("edit {id} is not active").into())
    }

    fn allocate_revision(&mut self) -> Result<u64> {
        self.last_revision = self
            .last_revision
            .checked_add(1)
            .ok_or("source revisions exhausted")?;
        Ok(self.last_revision)
    }

    fn draft(&self) -> Option<&Draft> {
        self.drag.as_ref().and_then(|drag| drag.draft.as_ref())
    }

    fn displayed_text(&self) -> &str {
        self.draft().map_or(&self.current, |draft| &draft.text)
    }

    fn displayed_stop(&self) -> Json {
        let revision = self.draft().map_or(self.revision, |draft| draft.revision);
        json!({ "revision": revision, "stop": self.stop })
    }

    pub fn render(&self, path: &Path) -> Result<Json> {
        let path = files::resolve(path)?;
        for protected in [&self.source, &self.restored_state].into_iter().flatten() {
            if files::same_file(protected, &path)? {
                return Err(
                    "the PNG file must be different from the source and session files".into(),
                );
            }
        }
        let scene = geometry_scene(self.displayed_text().as_bytes(), self.stop)?;
        let png = render::png(&scene)?;
        files::write_new(&path, &png)?;
        Ok(self.displayed_stop())
    }

    pub fn save(&mut self) -> Result<()> {
        let source = self
            .source
            .as_deref()
            .ok_or("restore with --source FILE to choose where save writes")?;
        files::write_text(source, &self.current)?;
        self.saved.clone_from(&self.current);
        Ok(())
    }

    pub fn dump(&self, path: &Path) -> Result<()> {
        let path = files::resolve(path)?;
        if let Some(source) = &self.source
            && files::same_file(source, &path)?
        {
            return Err("the state file must be different from the source file".into());
        }
        files::write_text(&path, &self.snapshot()?)?;
        Ok(())
    }

    pub fn snapshot(&self) -> Result<String> {
        if self.drag.is_some() {
            return Err("commit or cancel the active edit before dumping the session".into());
        }
        let dirty = self.saved != self.current;
        let current_ref = if dirty { "source_2" } else { "source_1" };
        let version = if self.stop == 0 {
            EDIT_STATE_VERSION
        } else {
            EXECUTION_STATE_VERSION
        };
        let mut out = format!(
            "format = \"{FORMAT}\"\nversion = {version}\n\n\
             [document]\nname = {}\nsaved = \"source_1\"\ncurrent = \"{current_ref}\"\n\n\
             [cursor]\nline = {}\ncolumn = {}\n\n",
            toml_string(&self.name),
            self.line,
            self.column,
        );
        if self.stop != 0 {
            writeln!(out, "[execution]\nstop = {}\n", self.stop).expect("write to String");
        }
        out.push_str("[sources]\nsource_1 = ");
        append_toml_body(&mut out, &self.saved);
        if dirty {
            out.push_str("source_2 = ");
            append_toml_body(&mut out, &self.current);
        }
        Ok(out)
    }

    pub fn status(&self) -> Json {
        json!({
            "name": self.name,
            "source": self.source.as_deref().map(Path::to_string_lossy),
            "dirty": self.saved != self.current,
            "cursor": {"line": self.line, "column": self.column},
            "stop": self.stop,
            "revision": self.revision,
            "displayedStop": self.displayed_stop(),
        })
    }
}

fn is_control(handle: &SceneHandle, step: usize, role: &str) -> bool {
    handle.step == step && handle.role == role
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

fn referenced_source<'a>(
    document: &'a Table,
    sources: &'a Table,
    field: &str,
) -> Result<(&'a str, &'a str)> {
    let resolved = || {
        let name = document.get(field)?.as_str()?;
        Some((name, sources.get(name)?.as_str()?))
    };
    resolved()
        .ok_or_else(|| format!("document.{field} must reference a string in [sources]").into())
}

fn document_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut remaining = Some(text);
    std::iter::from_fn(move || {
        let text = remaining.take()?;
        if let Some(end) = text.find(['\r', '\n']) {
            let (line, rest) = text.split_at(end);
            remaining = Some(rest.strip_prefix("\r\n").unwrap_or(&rest[1..]));
            Some(line)
        } else {
            Some(text)
        }
    })
}

fn cursor_offset(text: &str, line: usize, column: usize) -> usize {
    let mut start = 0;
    for previous in document_lines(text).take(line - 1) {
        start += previous.len();
        start += if text[start..].starts_with("\r\n") {
            2
        } else {
            1
        };
    }
    if line == 1 && text.starts_with('\u{feff}') {
        start += '\u{feff}'.len_utf8();
    }
    start
        + text[start..]
            .chars()
            .take(column - 1)
            .map(char::len_utf8)
            .sum::<usize>()
}

fn cursor_position(text: &str, offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for (index, prefix) in document_lines(&text[..offset]).enumerate() {
        line = index + 1;
        let content = if line == 1 {
            prefix.strip_prefix('\u{feff}').unwrap_or(prefix)
        } else {
            prefix
        };
        column = content.chars().count() + 1;
    }
    (line, column)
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const ETCHED: &str = include_str!("../../../examples/design/etched-saber.scriptsaber");

    #[test]
    fn stale_commands_and_failed_changes_preserve_the_active_drag() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        let replacement = folder.path().join("replace.scriptsaber");
        let state = folder.path().join("session.toml");
        fs::write(&source, ETCHED).unwrap();
        fs::write(&replacement, "replacement body").unwrap();
        let mut session = Session::open(&source).unwrap();

        session.step(Some(4), &mut Vec::new()).unwrap();
        assert!(session.begin_drag(0, 1, 4, 4, "control1").is_err());
        assert!(session.begin_drag(1, 1, 5, 4, "control1").is_err());
        assert!(session.begin_drag(1, 2, 4, 4, "control1").is_err());
        let begin = session.begin_drag(1, 1, 4, 4, "control1").unwrap();
        assert_eq!(begin["editId"], 1);
        let preview = session.preview_drag(1, 2, [Some(-12.0), None]).unwrap();
        let controls = session.controls().unwrap();
        assert!(session.begin_drag(1, 1, 4, 4, "control2").is_err());
        assert!(session.preview_drag(1, 1, [Some(-14.0), None]).is_err());
        assert!(session.preview_drag(1, 3, [Some(f64::NAN), None]).is_err());
        assert!(session.commit_edit(1, 1).is_err());
        assert!(session.cancel_edit(2).is_err());
        assert!(session.undo(1).is_err());
        assert!(session.redo(1).is_err());
        assert!(session.replace(&folder.path().join("missing")).is_err());
        assert!(session.snapshot().is_err());
        assert!(session.dump(&state).is_err());
        assert!(!state.exists());
        assert_eq!(session.controls().unwrap(), controls);
        assert_eq!(
            session.status()["displayedStop"]["revision"],
            preview["revision"]
        );

        session.step(Some(3), &mut Vec::new()).unwrap();
        assert_eq!(
            session.status()["displayedStop"],
            json!({"revision": 1, "stop": 3})
        );
        assert!(session.commit_edit(1, 2).is_err());

        session.step(Some(4), &mut Vec::new()).unwrap();
        let begin = session.begin_drag(1, 1, 4, 4, "control1").unwrap();
        assert_eq!(begin["editId"], 2);
        session.preview_drag(2, 1, [Some(-12.0), None]).unwrap();
        session.replace(&replacement).unwrap();
        assert!(session.commit_edit(2, 1).is_err());
        assert_eq!(session.current(), "replacement body");
        assert_eq!(session.undo(4).unwrap(), json!({"revision": 5, "stop": 4}));
        assert_eq!(session.current(), ETCHED);
    }

    #[test]
    fn drag_history_tracks_the_live_cursor_and_noop_keeps_redo() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        fs::write(&source, ETCHED).unwrap();
        let mut session = Session::open(&source).unwrap();
        let column = ETCHED.lines().nth(28).unwrap().find("control2").unwrap() + 1;
        session.move_cursor(29, column as i64).unwrap();
        session.step(Some(4), &mut Vec::new()).unwrap();
        session.begin_drag(1, 1, 4, 4, "control1").unwrap();
        session.preview_drag(1, 1, [Some(-12.5), None]).unwrap();
        session.commit_edit(1, 1).unwrap();
        assert_eq!((session.line, session.column), (29, column + 2));
        session.step(Some(5), &mut Vec::new()).unwrap();
        assert_eq!(session.undo(3).unwrap(), json!({"revision": 4, "stop": 5}));
        assert_eq!((session.line, session.column), (29, column));
        assert_eq!(session.current(), ETCHED);

        session.begin_drag(4, 4, 5, 4, "control1").unwrap();
        session.preview_drag(2, 1, [Some(-15.0), None]).unwrap();
        assert_eq!(
            session.commit_edit(2, 1).unwrap(),
            json!({"revision": 4, "stop": 5})
        );
        assert_eq!(session.redo(4).unwrap(), json!({"revision": 6, "stop": 5}));
        assert!(session.current().contains("control1 = (-12.5mm, 8mm)"));
        assert_eq!((session.line, session.column), (29, column + 2));
    }

    #[test]
    fn failed_steps_preserve_the_position_and_changed_text_resets_it() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("working.scriptsaber");
        let replacement = folder.path().join("replacement.scriptsaber");
        fs::write(
            &source,
            include_str!("../../../examples/green-prism.scriptsaber"),
        )
        .unwrap();
        fs::write(&replacement, "blade {\n    delete missing\n}\n").unwrap();
        let mut session = Session::open(&source).unwrap();
        let mut out = Vec::new();
        session.step(None, &mut out).unwrap();
        session.move_cursor(3, 2).unwrap();
        let selected = session.snapshot().unwrap();
        let original_output = out.clone();
        assert!(session.step(None, &mut out).is_err());
        assert!(session.step(Some(99), &mut out).is_err());
        assert!(session.replace(&folder.path().join("absent")).is_err());
        assert_eq!(session.snapshot().unwrap(), selected);
        assert_eq!(out, original_output);

        session.replace(&source).unwrap();
        assert_eq!(session.stop, 1);
        assert_eq!((session.line, session.column), (1, 1));

        session.replace(&replacement).unwrap();
        assert_eq!(session.stop, 0);
        let edited = session.snapshot().unwrap();
        let expected = scriptsaber_core::open(session.current.as_bytes()).unwrap_err();
        for position in [Some(0), None] {
            let diagnostic = session.step(position, &mut out).unwrap_err();
            assert_eq!(
                diagnostic.downcast_ref::<scriptsaber_core::Diagnostic>(),
                Some(&expected)
            );
        }
        assert_eq!(session.snapshot().unwrap(), edited);
        assert_eq!(out, original_output);
    }

    #[test]
    fn failed_write_leaves_files_and_both_buffers_intact() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("working.scriptsaber");
        let replacement = folder.path().join("replacement.scriptsaber");
        let dump = folder.path().join("state.toml");
        fs::write(&source, "original").unwrap();
        fs::write(&replacement, "edited").unwrap();
        fs::write(&dump, "old state").unwrap();
        let mut session = Session::open(&source).unwrap();
        session.replace(&replacement).unwrap();

        let paths = [&source, &dump];
        let modes = paths.map(|path| fs::metadata(path).unwrap().permissions());
        for (path, mode) in paths.into_iter().zip(&modes) {
            let mut readonly = mode.clone();
            readonly.set_readonly(true);
            fs::set_permissions(path, readonly).unwrap();
        }
        let save = session.save();
        let write_dump = session.dump(&dump);
        for (path, mode) in paths.into_iter().zip(modes) {
            fs::set_permissions(path, mode).unwrap();
        }

        for result in [save, write_dump] {
            let error = result.unwrap_err();
            assert_eq!(
                error.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        }
        assert_eq!(fs::read_to_string(source).unwrap(), "original");
        assert_eq!(fs::read_to_string(dump).unwrap(), "old state");
        assert_eq!(session.saved, "original");
        assert_eq!(session.current, "edited");
    }
}
