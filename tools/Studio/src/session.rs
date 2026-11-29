use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use scriptsaber_core::SceneHandle;
use serde_json::{Value as Json, json};

use crate::{
    Result,
    editing::{self, Replacement},
    files, geometry, render,
};

mod authoring;
mod preview;
mod snapshot;

use preview::{Changes, Preview};

pub struct Session {
    name: String,
    source: Option<PathBuf>,
    restored_state: Option<PathBuf>,
    saved: Arc<str>,
    current: Arc<str>,
    line: usize,
    column: usize,
    preview: Preview,
    revision: u64,
    last_revision: u64,
    last_edit_id: u64,
    drag: Option<Drag>,
    undo: Vec<HistoryEdit>,
    redo: Vec<HistoryEdit>,
}

enum HistoryEdit {
    Whole {
        text: Arc<str>,
        line: usize,
        column: usize,
    },
    Ranges(Vec<Replacement>),
}

struct Drag {
    id: u64,
    handle_index: usize,
    draft: Option<Draft>,
    selection: Option<Preview>,
}

struct Draft {
    sequence: u64,
    preview: Preview,
    replacements: Vec<Replacement>,
    can_commit: bool,
}

impl Session {
    pub fn open(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("expected a file with a Unicode name")?;
        let source = files::resolve(path)?;
        let text: Arc<str> = files::read_text(&source)?.into();
        Ok(Self {
            name: name.to_owned(),
            source: Some(source),
            restored_state: None,
            saved: text.clone(),
            current: text.clone(),
            line: 1,
            column: 1,
            preview: Preview::new(text, 1),
            revision: 1,
            last_revision: 1,
            last_edit_id: 0,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
        })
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
        if text != *self.current {
            self.record_edit(HistoryEdit::Whole {
                text: text.into(),
                line: 1,
                column: 1,
            })?;
        }
        self.line = 1;
        self.column = 1;
        Ok(())
    }

    pub(super) fn apply_ranges(&mut self, base: u64, edits: Vec<Replacement>) -> Result<Json> {
        self.require_revision(base)?;
        if editing::apply(&self.current, &edits).0 != *self.current {
            self.record_edit(HistoryEdit::Ranges(edits))?;
        }
        Ok(self.active_preview().displayed_stop(self.revision))
    }

    pub fn write_steps(&self, out: &mut impl IoWrite) -> Result<()> {
        let preview = self.active_preview();
        geometry::write_stops(
            &preview.displayed.geometry.steps,
            &preview.view_metadata(self.revision),
            out,
        )
    }

    pub fn step(&mut self, requested: Option<usize>, out: &mut impl IoWrite) -> Result<()> {
        let visible = self.active_preview();
        let selected = visible.navigate(requested)?;
        let cancel = self.drag.as_ref().is_some_and(|drag| {
            selected.displayed.stop() != visible.displayed.stop()
                && !has_control(&selected, self.drag_handle(drag))
        });
        let selected = if cancel {
            self.preview.select_current(selected.displayed.stop())
        } else {
            selected
        };
        let mut view = geometry::view(
            &selected.displayed.geometry.steps,
            selected.displayed.stop(),
        );
        append_fields(&mut view, selected.view_metadata(self.revision));
        writeln!(out, "{view}")?;
        out.flush()?;
        if cancel {
            self.drag = None;
        }
        match &mut self.drag {
            Some(drag) => {
                let committed_stop = if selected.is_stale() {
                    drag.selection
                        .as_ref()
                        .map(|selection| selection.current.stop())
                } else {
                    Some(selected.current.stop())
                };
                if let Some(stop) = committed_stop {
                    drag.selection = Some(self.preview.select_current(stop));
                }
                if let Some(draft) = &mut drag.draft {
                    draft.preview = selected;
                }
            }
            None => self.preview = selected,
        }
        Ok(())
    }

    pub fn controls(&self) -> Result<Json> {
        let preview = self.active_preview();
        let controls: Vec<_> = preview
            .displayed
            .geometry
            .scene
            .section
            .iter()
            .flat_map(|section| &section.handles)
            .map(|handle| {
                let mut control = editing::control(handle);
                if preview.is_stale() {
                    control["readOnly"] = json!(true);
                }
                control
            })
            .collect();
        let mut displayed = preview.displayed_stop(self.revision);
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
        if self.preview.is_stale() {
            return Err("the displayed older revision is read-only".into());
        }
        if displayed_revision != self.revision || stop != self.preview.displayed.stop() {
            return Err("displayed revision or stop is stale".into());
        }
        let (handle_index, handle) = self
            .preview
            .displayed
            .geometry
            .scene
            .section
            .as_ref()
            .and_then(|section| {
                section
                    .handles
                    .iter()
                    .enumerate()
                    .find(|(_, handle)| is_control(handle, step, role))
            })
            .ok_or("control is unavailable at the displayed stop")?;
        if handle.coordinates.iter().all(Option::is_none) {
            return Err(editing::readonly_control_details(handle).into());
        }
        let id = self
            .last_edit_id
            .checked_add(1)
            .ok_or("edit identifiers exhausted")?;
        self.last_edit_id = id;
        self.drag = Some(Drag {
            id,
            handle_index,
            draft: None,
            selection: None,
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
        let handle = self.drag_handle(drag);
        let replacements = editing::drag_replacements(&self.current, handle, position_mm)?;
        let (text, inverse) = editing::apply(&self.current, &replacements);
        let changes = Changes {
            forward: &replacements,
            inverse: &inverse,
        };
        let revision = self.next_revision()?;
        let base = drag.selection.as_ref().unwrap_or(&self.preview);
        let preview = base.changed(
            text.into(),
            revision,
            changes,
            &self.active_preview().displayed,
        );
        let edited_path = &base.current.geometry.steps[handle.step - 1].target;
        let can_commit =
            !preview.is_stale()
                && has_control(&preview, handle)
                && preview.current.geometry.halt.as_ref().is_none_or(|halt| {
                    changes.can_commit_past_halt(&base.current, halt, edited_path)
                });
        let mut result = preview.displayed_stop(self.revision);
        result["editId"] = json!(id);
        result["sequence"] = json!(sequence);
        if !can_commit {
            result["committable"] = json!(false);
        }
        self.last_revision = revision;
        self.drag.as_mut().expect("active drag was validated").draft = Some(Draft {
            sequence,
            preview,
            replacements,
            can_commit,
        });
        Ok(result)
    }

    pub fn commit_edit(&mut self, id: u64, sequence: u64) -> Result<Json> {
        let draft = self
            .require_drag(id)?
            .draft
            .as_ref()
            .filter(|draft| draft.sequence == sequence)
            .ok_or("commit requires the latest accepted preview sequence")?;
        if !draft.can_commit {
            let diagnostic = draft
                .preview
                .current
                .geometry
                .halt
                .as_ref()
                .map(|halt| halt.diagnostic.to_string());
            return Err(diagnostic.map_or_else(
                || "latest preview cannot be committed because the control is unavailable".into(),
                |diagnostic| format!("latest preview cannot be committed: {diagnostic}").into(),
            ));
        }
        let revision = if draft.replacements.is_empty() {
            self.revision
        } else {
            self.allocate_revision()?
        };
        let drag = self.drag.take().expect("active drag was validated");
        let draft = drag.draft.expect("draft was validated");
        if let Some(selection) = drag.selection {
            self.preview = selection;
        }
        if !draft.replacements.is_empty() {
            self.record_edit_at(HistoryEdit::Ranges(draft.replacements), revision);
        }
        Ok(self.preview.displayed_stop(self.revision))
    }

    pub fn cancel_edit(&mut self, id: u64) -> Result<Json> {
        self.require_drag(id)?;
        self.cancel_drag();
        Ok(self.preview.displayed_stop(self.revision))
    }

    fn cancel_drag(&mut self) {
        if let Some(selection) = self.drag.take().and_then(|drag| drag.selection) {
            self.preview = selection;
        }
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
        Ok(self.preview.displayed_stop(self.revision))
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
        Ok(self.preview.displayed_stop(self.revision))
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
        self.cancel_drag();
        self.revision = revision;
        match edit {
            HistoryEdit::Whole { text, line, column } => {
                let old_text = self.current.clone();
                let (forward, inverse) = whole_replace(&old_text, &text);
                self.replace_current(text, revision, &forward, &inverse);
                HistoryEdit::Whole {
                    text: old_text,
                    line: std::mem::replace(&mut self.line, line),
                    column: std::mem::replace(&mut self.column, column),
                }
            }
            HistoryEdit::Ranges(edits) => {
                let cursor = cursor_offset(&self.current, self.line, self.column);
                let (text, reverse) = editing::apply(&self.current, &edits);
                let cursor = editing::move_offset(cursor, &edits, &reverse);
                (self.line, self.column) = cursor_position(&text, cursor);
                self.replace_current(text.into(), revision, &edits, &reverse);
                HistoryEdit::Ranges(reverse)
            }
        }
    }

    fn replace_current(
        &mut self,
        text: Arc<str>,
        revision: u64,
        forward: &[Replacement],
        inverse: &[Replacement],
    ) {
        self.preview = self.preview.changed(
            text.clone(),
            revision,
            Changes { forward, inverse },
            &self.preview.displayed,
        );
        self.current = text;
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
            .ok_or_else(|| format!("edit ID {id} is not active").into())
    }

    fn drag_handle(&self, drag: &Drag) -> &SceneHandle {
        &self
            .preview
            .displayed
            .geometry
            .scene
            .section
            .as_ref()
            .expect("the committed display retains the drag handle")
            .handles[drag.handle_index]
    }

    fn next_revision(&self) -> Result<u64> {
        self.last_revision
            .checked_add(1)
            .ok_or_else(|| "source revisions exhausted".into())
    }

    fn allocate_revision(&mut self) -> Result<u64> {
        self.last_revision = self.next_revision()?;
        Ok(self.last_revision)
    }

    fn draft(&self) -> Option<&Draft> {
        self.drag.as_ref().and_then(|drag| drag.draft.as_ref())
    }

    fn active_preview(&self) -> &Preview {
        if let Some(drag) = &self.drag {
            if let Some(draft) = &drag.draft {
                return &draft.preview;
            }
            if let Some(selection) = &drag.selection {
                return selection;
            }
        }
        &self.preview
    }

    fn editing_text(&self) -> (&str, u64) {
        let evaluation = &self.active_preview().current;
        (&evaluation.text, evaluation.revision)
    }

    fn editing_cursor_offset(&self) -> usize {
        let offset = cursor_offset(&self.current, self.line, self.column);
        self.draft().map_or(offset, |draft| {
            let (_, inverse) = editing::apply(&self.current, &draft.replacements);
            editing::move_offset(offset, &draft.replacements, &inverse)
        })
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
        let preview = self.active_preview();
        let png = render::png(&preview.displayed.geometry.scene)?;
        files::write_new(&path, &png)?;
        Ok(preview.displayed_stop(self.revision))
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

    pub fn status(&self) -> Json {
        let preview = self.active_preview();
        let mut status = json!({
            "name": self.name,
            "source": self.source.as_deref().map(Path::to_string_lossy),
            "dirty": self.saved != self.current,
            "cursor": {"line": self.line, "column": self.column},
            "stop": preview.displayed.stop(),
            "revision": self.revision,
            "displayedStop": preview.displayed_stop(self.revision),
        });
        append_fields(&mut status, preview.metadata(self.revision));
        status
    }
}

fn append_fields(target: &mut Json, fields: Json) {
    let Json::Object(fields) = fields else {
        unreachable!("metadata is a JSON object");
    };
    target
        .as_object_mut()
        .expect("response is a JSON object")
        .extend(fields);
}

fn has_control(preview: &Preview, selected: &SceneHandle) -> bool {
    preview
        .displayed
        .geometry
        .scene
        .section
        .as_ref()
        .is_some_and(|section| {
            section
                .handles
                .iter()
                .any(|handle| is_control(handle, selected.step, &selected.role))
        })
}

fn whole_replace(before: &str, after: &str) -> ([Replacement; 1], [Replacement; 1]) {
    let start = before
        .chars()
        .zip(after.chars())
        .take_while(|(left, right)| left == right)
        .map(|(character, _)| character.len_utf8())
        .sum::<usize>();
    let suffix = before[start..]
        .chars()
        .rev()
        .zip(after[start..].chars().rev())
        .take_while(|(left, right)| left == right)
        .map(|(character, _)| character.len_utf8())
        .sum::<usize>();
    let before_range = start..before.len() - suffix;
    let after_range = start..after.len() - suffix;
    (
        [Replacement {
            range: before_range.clone(),
            text: after[after_range.clone()].to_owned(),
        }],
        [Replacement {
            range: after_range,
            text: before[before_range].to_owned(),
        }],
    )
}

fn is_control(handle: &SceneHandle, step: usize, role: &str) -> bool {
    handle.step == step && handle.role == role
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

fn cursor_position(text: &str, mut offset: usize) -> (usize, usize) {
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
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
    fn failed_steps_preserve_the_position_and_an_incomplete_whole_edit_keeps_the_old_view() {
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
        assert_eq!(session.preview.displayed.stop(), 1);
        assert_eq!((session.line, session.column), (1, 1));

        session.replace(&replacement).unwrap();
        assert_eq!(session.preview.displayed.stop(), 1);
        assert!(session.preview.is_stale());
        assert!(session.step(None, &mut out).is_err());
        assert_eq!(out, original_output);
        session.step(Some(0), &mut out).unwrap();
        assert_eq!(session.status()["displayedStop"]["revision"], 1);
        assert_eq!(session.status()["displayedStop"]["stop"], 0);
        assert_eq!(session.status()["displayedStop"]["requestedStop"], 1);
    }

    #[test]
    fn drag_cancellation_and_interruption_keep_independent_step_navigation() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        fs::write(&source, ETCHED).unwrap();
        let mut session = Session::open(&source).unwrap();
        let mut output = Vec::new();

        session.step(Some(4), &mut output).unwrap();
        session.begin_drag(1, 1, 4, 4, "control1").unwrap();
        session.preview_drag(1, 1, [Some(-12.0), None]).unwrap();
        session.step(Some(5), &mut output).unwrap();
        assert_eq!(
            session.cancel_edit(1).unwrap(),
            json!({"revision": 1, "stop": 5})
        );

        session.step(Some(4), &mut output).unwrap();
        session.begin_drag(1, 1, 4, 4, "control1").unwrap();
        session.preview_drag(2, 1, [Some(-12.0), None]).unwrap();
        session.step(Some(5), &mut output).unwrap();
        let offset = ETCHED.find("40mm").unwrap();
        let broken = json!([{"start": offset,"end": offset + 4,"text": "0mm"}]);
        let edit = session.replace_text(1, &broken.to_string()).unwrap();
        assert_eq!(edit["currentRevision"], 4);
        assert_eq!(edit["revision"], 1);
        assert_eq!(edit["stop"], 5);
        assert!(session.commit_edit(2, 1).is_err());
        assert_eq!(
            session.controls().unwrap()["controls"][1]["positionMm"],
            json!([-15.0, 8.0])
        );
        assert_eq!(session.undo(4).unwrap(), json!({"revision": 5, "stop": 5}));
    }

    #[test]
    fn rejected_ranges_and_xy_motion_leave_the_latest_draft_commit_eligible() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        let text = format!(
            "let shared = 8mm\n{}",
            ETCHED.replace("(-15mm, 8mm)", "(-15mm, shared)")
        );
        fs::write(&source, &text).unwrap();
        let mut session = Session::open(&source).unwrap();
        session.step(Some(4), &mut Vec::new()).unwrap();
        session.begin_drag(1, 1, 4, 4, "control1").unwrap();
        session.preview_drag(1, 1, [Some(-12.0), None]).unwrap();
        let controls = session.controls().unwrap();

        let overlap = json!([
            {"start": 1, "end": 5, "text": "!"},
            {"start": 4, "end": 6, "text": "?"},
        ]);
        assert!(session.replace_text(1, &overlap.to_string()).is_err());
        assert!(session.replace_text(2, "[]").is_err());
        let error = session
            .preview_drag(1, 2, [Some(-11.0), Some(8.0)])
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("coordinate Y has no directly editable literal")
        );
        assert_eq!(session.controls().unwrap(), controls);
        assert_eq!(session.current(), text);
        assert!(session.undo(1).is_err());
        assert_eq!(
            session.commit_edit(1, 1).unwrap(),
            json!({"revision": 3, "stop": 4})
        );
        assert_eq!(session.current(), text.replacen("-15mm", "-12mm", 1));
        session.undo(3).unwrap();
        assert_eq!(session.current(), text);
    }

    #[test]
    fn a_candidate_that_breaks_the_section_cannot_be_committed() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("triangle.scriptsaber");
        let text = "blade { let shape = path2(0mm, 0mm).lineTo(5mm, 0mm).lineTo(0mm, 5mm).close() let body = shape.extrude(50mm) }";
        fs::write(&source, text).unwrap();
        let mut session = Session::open(&source).unwrap();
        session.step(Some(3), &mut Vec::new()).unwrap();
        let controls = session.controls().unwrap();
        session.begin_drag(1, 1, 3, 3, "end").unwrap();
        session.preview_drag(1, 1, [None, Some(4.0)]).unwrap();
        let invalid = session.preview_drag(1, 2, [None, Some(0.0)]).unwrap();
        assert_eq!(invalid["committable"], false);
        assert!(session.commit_edit(1, 1).is_err());
        assert!(
            session
                .commit_edit(1, 2)
                .unwrap_err()
                .to_string()
                .contains("nonzero area")
        );

        assert_eq!(session.current(), text);
        assert_eq!(
            session.cancel_edit(1).unwrap(),
            json!({"revision": 1, "stop": 3})
        );
        assert_eq!(session.controls().unwrap(), controls);
        assert!(session.undo(1).is_err());
    }

    #[test]
    fn a_repaired_control_can_commit_with_an_independent_diagnostic_beyond_it() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("triangle.scriptsaber");
        let path = "let edge = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()";
        for (rest, operation) in [
            ("delete missing", "delete"),
            ("let bad = box(1s, 1mm, 1mm)", "box"),
            (
                "let other = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()",
                "close",
            ),
            (
                "let body = edge.extrude(50mm).material(missing)",
                "material",
            ),
            (
                "let body = edge.extrude(50mm).move(z = 100000000000m)",
                "move",
            ),
        ] {
            let text = format!("blade {{ {path} {rest} }}");
            fs::write(&source, &text).unwrap();
            let mut session = Session::open(&source).unwrap();
            session.step(Some(3), &mut Vec::new()).unwrap();
            session.begin_drag(1, 1, 3, 3, "end").unwrap();
            let preview = session.preview_drag(1, 1, [None, Some(2.0)]).unwrap();
            assert_ne!(preview["committable"], false, "{rest}: {preview}");
            assert_eq!(preview["evaluationStopped"]["operation"]["name"], operation);
            let committed = session.commit_edit(1, 1).unwrap();
            assert_eq!(committed["revision"], 3);
            assert_eq!(committed["stop"], 3);
            assert_eq!(
                session.current(),
                text.replacen("lineTo(2mm, 0mm)", "lineTo(2mm, 2mm)", 1)
            );
        }
    }

    #[test]
    fn a_repair_cannot_commit_geometry_that_breaks_a_dependent_mesh() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("triangle.scriptsaber");
        let path = "let edge = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()";
        for (mesh, operation) in [
            ("edge.extrude(50mm, endScale = 0.25)", "extrude"),
            ("edge.extrude(50mm).move(y = 1mm)", "move"),
        ] {
            let text = format!("blade {{ {path} let body = {mesh} }}");
            fs::write(&source, &text).unwrap();
            let mut session = Session::open(&source).unwrap();
            session.step(Some(3), &mut Vec::new()).unwrap();
            session.begin_drag(1, 1, 3, 3, "end").unwrap();
            let preview = session.preview_drag(1, 1, [None, Some(1e-42)]).unwrap();
            assert_eq!(preview["evaluationStopped"]["operation"]["name"], operation);
            assert_eq!(preview["committable"], false, "{mesh}: {preview}");
            assert!(session.commit_edit(1, 1).is_err());
            assert_eq!(session.current(), text);
            session.preview_drag(1, 2, [None, Some(2.0)]).unwrap();
            assert_eq!(
                session.commit_edit(1, 2).unwrap(),
                json!({"revision": 4, "stop": 3})
            );
        }
    }

    #[test]
    fn a_collapsed_call_anchor_survives_until_its_name_is_typed_again() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        fs::write(&source, ETCHED).unwrap();
        let mut session = Session::open(&source).unwrap();
        session.step(Some(2), &mut Vec::new()).unwrap();
        let name = "move(z = 350mm)";
        let start = ETCHED.find(name).unwrap();
        let removed = json!([{"start": start, "end": start + name.len(), "text": ""}]);
        let result = session.replace_text(1, &removed.to_string()).unwrap();
        assert_eq!(result["stop"], 1);
        assert_eq!(result["requestedStop"], 2);
        assert!(result["stopResetReason"].is_null());

        let repaired = json!([{"start": start, "end": start, "text": "move(z = 351mm)"}]);
        let result = session.replace_text(2, &repaired.to_string()).unwrap();
        assert_eq!(result, json!({"revision": 3, "stop": 2}));
    }

    #[test]
    fn renaming_a_binding_and_an_argument_keeps_the_call_selected() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        fs::write(&source, ETCHED).unwrap();
        let mut session = Session::open(&source).unwrap();
        session.step(Some(4), &mut Vec::new()).unwrap();

        let declaration = ETCHED.find("let section").unwrap() + "let ".len();
        let use_site = ETCHED.find("section.extrude").unwrap();
        let control = ETCHED.find("-15mm").unwrap();
        let changes = json!([
            {"start": declaration, "end": declaration + "section".len(), "text": "profile"},
            {"start": use_site, "end": use_site + "section".len(), "text": "profile"},
            {"start": control, "end": control + "-15".len(), "text": "-13.5"},
        ]);
        let result = session.replace_text(1, &changes.to_string()).unwrap();
        assert_eq!(result, json!({"revision": 2, "stop": 4}));
        let step = &session.preview.displayed.geometry.steps[3];
        assert_eq!(
            (&*step.target, &*step.operation),
            ("blade.profile", "cubicTo")
        );
    }

    #[test]
    fn a_step_past_the_successful_prefix_reports_why_evaluation_stopped() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        let call = "section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
        let text = ETCHED.replacen(call, "section.", 1);
        fs::write(&source, &text).unwrap();
        let mut session = Session::open(&source).unwrap();
        let mut steps = Vec::new();
        session.write_steps(&mut steps).unwrap();
        let steps = serde_json::from_slice::<Json>(&steps).unwrap();
        let halt = &steps["evaluationStopped"];
        assert_eq!(steps["steps"].as_array().unwrap().len(), 6);
        assert_eq!(
            halt["range"]["start"],
            text.find("section.").unwrap() + "section.".len()
        );
        assert_eq!(
            (halt["line"].as_u64(), halt["column"].as_u64()),
            (Some(33), Some(24))
        );

        let mut output = Vec::new();
        session.step(Some(6), &mut output).unwrap();
        let status = session.status();
        assert_eq!(&status["evaluationStopped"], halt);
        assert_eq!(
            &serde_json::from_slice::<Json>(&output).unwrap()["evaluationStopped"],
            halt
        );

        let old_output = output.clone();
        for stop in [None, Some(7)] {
            let error = session.step(stop, &mut output).unwrap_err().to_string();
            assert!(error.contains("after geometry stop 6 on line 33, column 24"));
            assert!(error.contains(halt["message"].as_str().unwrap()));
        }
        assert_eq!(session.status(), status);
        assert_eq!(output, old_output);
    }

    #[test]
    fn a_cursor_inside_a_replacement_is_clamped_to_a_unicode_boundary() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("etched.scriptsaber");
        let text = format!("// abcd\r\n{ETCHED}");
        fs::write(&source, &text).unwrap();
        let mut session = Session::open(&source).unwrap();
        session.move_cursor(1, 5).unwrap();
        let replaced = json!([{"start": 3, "end": 7, "text": "刀c"}]);
        session.replace_text(1, &replaced.to_string()).unwrap();
        assert_eq!(session.status()["cursor"], json!({"line": 1, "column": 4}));
        assert!(session.current().starts_with("// 刀c\r\n"));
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
        assert_eq!(&*session.saved, "original");
        assert_eq!(session.current(), "edited");
    }
}
