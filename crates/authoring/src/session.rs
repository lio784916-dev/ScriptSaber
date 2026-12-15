use std::sync::Arc;

use scriptsaber_lang::{
    Diagnostic, GeometryChange, GeometryScene, GeometryStep, PartialGeometry, SceneHandle,
    SceneMaterial,
};
use scriptsaber_model::TextureValue;
use serde_json::{Value as Json, json};

use crate::{
    Result, ViewSettings,
    editing::{self, Replacement},
    geometry::{self, Steps},
};

mod authoring;
mod events;
mod examples;
mod preview;
mod scene;
mod snapshot;

pub use authoring::diagnostic_value;
pub use examples::{Example, NEW_SOURCE_TEMPLATE, builtin_examples};
use preview::{Changes, Preview};
pub use scene::blade_length;
pub use scene::{
    RenderHand, RenderMesh, RenderScene, RenderTrail, SceneHalt, SceneOperation, SceneSource,
    TrailVertex,
};

pub struct Session {
    name: String,
    document_id: u64,
    saved: Arc<str>,
    base: Arc<str>,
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
    view: ViewSettings,
    events: events::EventTimeline,
    /// The clock for event notifications and frame evaluation.
    preview_time_s: f64,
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
    axes: [char; 2],
    draft: Option<Draft>,
    selection: Option<Preview>,
}

struct Draft {
    sequence: u64,
    preview: Preview,
    replacements: Vec<Replacement>,
    inverse: Vec<Replacement>,
    can_commit: bool,
}

impl Session {
    pub fn new(name: impl Into<String>, text: impl Into<Arc<str>>) -> Result<Self> {
        let name = name.into();
        validate_document_name(&name)?;
        let text = text.into();
        validate_source(&text)?;
        Ok(Self::from_source(name, text, 1))
    }

    /// Open a different document with fresh source and document IDs, preserving the base poses.
    pub fn open_source(
        &mut self,
        name: impl Into<String>,
        text: impl Into<Arc<str>>,
    ) -> Result<()> {
        let name = name.into();
        validate_document_name(&name)?;
        let text = text.into();
        validate_source(&text)?;
        let document = Self::from_source(name, text, self.next_revision()?);
        self.replace_document(document);
        Ok(())
    }

    fn from_source(name: String, text: Arc<str>, revision: u64) -> Self {
        Self {
            name,
            document_id: revision,
            saved: text.clone(),
            base: text.clone(),
            current: text.clone(),
            line: 1,
            column: 1,
            preview: Preview::new(text, revision),
            revision,
            last_revision: revision,
            last_edit_id: 0,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            view: ViewSettings::default(),
            events: events::EventTimeline::default(),
            preview_time_s: 0.0,
        }
    }

    fn replace_document(&mut self, mut document: Self) {
        document.last_edit_id = self.last_edit_id;
        document.view = ViewSettings {
            swing: Default::default(),
            ..self.view
        };
        document.events = std::mem::take(&mut self.events);
        document.preview_time_s = self.preview_time_s;
        *self = document;
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Identifies the current document within this session across edits and undo.
    pub fn document_id(&self) -> u64 {
        self.document_id
    }

    pub fn view_settings(&self) -> &ViewSettings {
        &self.view
    }

    pub fn set_view_settings(&mut self, view: ViewSettings) -> Result<()> {
        view.validate()?;
        self.view = view;
        Ok(())
    }

    pub fn preview_time_s(&self) -> f64 {
        self.preview_time_s
    }

    pub fn advance_preview(&mut self, dt: f64, swing: super::Swing) -> bool {
        self.preview_time_s += dt;
        let swing_changed = self.view.swing != swing;
        self.view.swing = swing;
        swing_changed
            || (dt > 0.0
                && !self.events.is_empty()
                && self.active_preview().displayed.geometry.frame.is_some())
    }

    pub fn current(&self) -> &str {
        &self.current
    }

    /// The revision's text to pass to a host save operation.
    pub fn current_source(&self) -> Arc<str> {
        self.current.clone()
    }

    /// Record the text after the host has successfully saved it.
    pub fn mark_saved(&mut self, text: Arc<str>) {
        self.saved = text.clone();
        self.base = text;
    }

    /// Record the parent source used as the optimistic concurrency base.
    pub fn set_base(&mut self, text: Arc<str>) {
        self.base = text;
    }

    /// Update the document name after a host has saved it to a new file.
    pub fn rename_document(&mut self, name: impl Into<String>) -> Result<()> {
        let name = name.into();
        validate_document_name(&name)?;
        self.name = name;
        Ok(())
    }

    pub fn move_cursor(&mut self, line: i64, column: i64) -> Result<()> {
        let (line, column) = checked_cursor(&self.current, line, column)?;
        self.line = line;
        self.column = column;
        Ok(())
    }

    pub fn byte_at(&self, line: i64, column: i64) -> Result<usize> {
        let (line, column) = checked_cursor(&self.current, line, column)?;
        Ok(cursor_offset(&self.current, line, column))
    }

    pub fn replace(&mut self, text: impl Into<Arc<str>>) -> Result<()> {
        self.replace_with(text, false, |_| Ok(()))
    }

    pub fn replace_with(
        &mut self,
        text: impl Into<Arc<str>>,
        show_last: bool,
        publish: impl FnOnce(&PartialGeometry) -> Result<()>,
    ) -> Result<()> {
        let text = text.into();
        validate_source(&text)?;
        if text == self.current {
            publish(&self.active_preview().displayed.geometry)?;
            self.line = 1;
            self.column = 1;
            return Ok(());
        }
        let revision = self.next_revision()?;
        let base = self
            .drag
            .as_ref()
            .and_then(|drag| drag.selection.as_ref())
            .unwrap_or(&self.preview);
        let mut preview = self.whole_preview(base, &text, revision);
        if show_last && preview.current.geometry.halt.is_none() {
            preview = preview.select_current(preview.current.geometry.steps.len());
        }
        publish(&preview.displayed.geometry)?;
        let reverse = self.apply_whole(text, 1, 1, preview);
        self.drag = None;
        self.revision = revision;
        self.last_revision = revision;
        self.undo.push(reverse);
        self.redo.clear();
        Ok(())
    }

    pub fn saved_source(&self) -> Arc<str> {
        self.saved.clone()
    }

    pub fn base_source(&self) -> Arc<str> {
        self.base.clone()
    }

    pub(super) fn apply_ranges(&mut self, base: u64, edits: Vec<Replacement>) -> Result<Json> {
        self.require_revision(base)?;
        let (candidate, inverse) = editing::apply(&self.current, &edits);
        validate_source(&candidate)?;
        if candidate != *self.current {
            let revision = self.allocate_revision()?;
            self.record_ranges(candidate.into(), revision, &edits, inverse);
        }
        Ok(self.active_preview().displayed_stop(self.revision))
    }

    pub fn replace_range(&mut self, range: std::ops::Range<usize>, text: String) -> Result<()> {
        if self.current.get(range.clone()).is_none() {
            return Err("invalid UTF-8 editing range".into());
        }
        self.apply_ranges(self.revision, vec![Replacement { range, text }])?;
        Ok(())
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn cursor_byte(&self) -> usize {
        cursor_offset(&self.current, self.line, self.column)
    }

    pub fn move_cursor_byte(&mut self, offset: usize) {
        (self.line, self.column) = cursor_position(&self.current, offset);
    }

    pub fn editor_source(&self) -> &str {
        self.editing_text().0
    }

    pub fn editor_revision(&self) -> u64 {
        self.editing_text().1
    }

    pub fn editor_cursor(&self) -> usize {
        self.editing_cursor_offset()
    }

    pub fn displayed_revision(&self) -> u64 {
        self.active_preview().displayed.revision
    }

    pub fn selected_step(&self) -> (usize, usize, bool) {
        let preview = self.active_preview();
        (
            preview.displayed.stop(),
            preview.displayed.geometry.steps.len(),
            preview.is_stale(),
        )
    }

    pub fn selected_operation(&self) -> Option<&scriptsaber_lang::GeometryStep> {
        let preview = self.active_preview();
        preview
            .displayed
            .geometry
            .steps
            .get(preview.displayed.stop().checked_sub(1)?)
    }

    pub fn step_texture(&self) -> Option<(&str, TextureValue)> {
        let step = self.selected_operation()?;
        match step.change {
            GeometryChange::Texture(value) => Some((&step.target, value)),
            _ => None,
        }
    }

    pub fn step_material(&self) -> Option<&SceneMaterial> {
        self.selected_operation()?.material.as_ref()
    }

    pub fn steps(&self) -> Steps<'_> {
        let preview = self.active_preview();
        Steps {
            steps: &preview.displayed.geometry.steps,
            metadata: preview.view_metadata(self.revision),
        }
    }

    /// Deliver the prospective view before selecting it. If publication fails,
    /// the previous view stays selected.
    pub fn step(
        &mut self,
        requested: Option<usize>,
        publish: impl FnOnce(Json) -> Result<()>,
    ) -> Result<()> {
        self.select_preview(requested, |selected, revision| {
            let mut view = geometry::view(
                &selected.displayed.geometry.steps,
                selected.displayed.stop(),
            );
            append_fields(&mut view, selected.view_metadata(revision));
            publish(view)
        })
    }

    pub fn step_with(
        &mut self,
        requested: Option<usize>,
        publish: impl FnOnce(&PartialGeometry) -> Result<()>,
    ) -> Result<()> {
        self.select_preview(requested, |selected, _| {
            publish(&selected.displayed.geometry)
        })
    }

    pub fn current_steps(&self) -> &[GeometryStep] {
        &self.active_preview().current.geometry.steps
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn step_current_with(
        &mut self,
        stop: usize,
        publish: impl FnOnce(&PartialGeometry) -> Result<()>,
    ) -> Result<()> {
        if self.is_dragging() {
            return Err("Finish the section edit before selecting a committed step".into());
        }
        let count = self.current_steps().len();
        if stop > count {
            return Err(format!("geometry stop must be from 0 through {count}").into());
        }
        let selected = self.preview.select_current(stop);
        publish(&selected.displayed.geometry)?;
        self.preview = selected;
        Ok(())
    }

    fn select_preview(
        &mut self,
        requested: Option<usize>,
        publish: impl FnOnce(&Preview, u64) -> Result<()>,
    ) -> Result<()> {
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
        publish(&selected, self.revision)?;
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
        let (handle_index, handle, axes) = self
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
                    .map(|(index, handle)| (index, handle, section.plane.axes()))
            })
            .ok_or("control is unavailable at the displayed stop")?;
        if handle.coordinates.iter().all(Option::is_none) {
            return Err(editing::readonly_control_details(handle, axes).into());
        }
        let id = self
            .last_edit_id
            .checked_add(1)
            .ok_or("edit identifiers exhausted")?;
        self.last_edit_id = id;
        self.drag = Some(Drag {
            id,
            handle_index,
            axes,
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
        let replacements =
            editing::drag_replacements(&self.current, handle, position_mm, drag.axes)?;
        let (text, inverse) = editing::apply(&self.current, &replacements);
        validate_source(&text)?;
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
            inverse,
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
            self.record_ranges(
                draft.preview.current.text.clone(),
                revision,
                &draft.replacements,
                draft.inverse,
            );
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

    fn record_ranges(
        &mut self,
        text: Arc<str>,
        revision: u64,
        edits: &[Replacement],
        inverse: Vec<Replacement>,
    ) {
        self.cancel_drag();
        self.replace_current(text, revision, edits, &inverse);
        self.undo.push(HistoryEdit::Ranges(inverse));
        self.redo.clear();
    }

    fn apply_edit(&mut self, edit: HistoryEdit, revision: u64) -> HistoryEdit {
        self.cancel_drag();
        match edit {
            HistoryEdit::Whole { text, line, column } => {
                self.revision = revision;
                let preview = self.whole_preview(&self.preview, &text, revision);
                self.apply_whole(text, line, column, preview)
            }
            HistoryEdit::Ranges(edits) => {
                let (text, reverse) = editing::apply(&self.current, &edits);
                self.replace_current(text.into(), revision, &edits, &reverse);
                HistoryEdit::Ranges(reverse)
            }
        }
    }

    fn whole_preview(&self, base: &Preview, text: &Arc<str>, revision: u64) -> Preview {
        let (forward, inverse) = whole_replace(&self.current, text);
        base.changed(
            text.clone(),
            revision,
            Changes {
                forward: &forward,
                inverse: &inverse,
            },
            &base.displayed,
        )
    }

    fn apply_whole(
        &mut self,
        text: Arc<str>,
        line: usize,
        column: usize,
        preview: Preview,
    ) -> HistoryEdit {
        self.preview = preview;
        HistoryEdit::Whole {
            text: std::mem::replace(&mut self.current, text),
            line: std::mem::replace(&mut self.line, line),
            column: std::mem::replace(&mut self.column, column),
        }
    }

    fn replace_current(
        &mut self,
        text: Arc<str>,
        revision: u64,
        forward: &[Replacement],
        inverse: &[Replacement],
    ) {
        let cursor = editing::move_offset(self.cursor_byte(), forward, inverse);
        (self.line, self.column) = cursor_position(&text, cursor);
        self.revision = revision;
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
        let next = self.next_revision()?;
        self.last_revision = next;
        Ok(next)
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
            editing::move_offset(offset, &draft.replacements, &draft.inverse)
        })
    }

    pub fn preview_geometry(&self) -> &Arc<scriptsaber_lang::PartialGeometry> {
        &self.active_preview().displayed.geometry
    }

    pub fn scene(&self) -> &GeometryScene {
        &self.active_preview().displayed.geometry.scene
    }

    pub fn displayed_stop(&self) -> Json {
        self.active_preview().displayed_stop(self.revision)
    }

    pub fn status(&self) -> Json {
        let preview = self.active_preview();
        let mut status = json!({
            "name": self.name,
            "dirty": self.saved != self.current,
            "cursor": {"line": self.line, "column": self.column},
            "stop": preview.displayed.stop(),
            "revision": self.revision,
            "canUndo": !self.undo.is_empty(),
            "canRedo": !self.redo.is_empty(),
            "displayedStop": preview.displayed_stop(self.revision),
        });
        append_fields(&mut status, preview.metadata(self.revision));
        status
    }
}

fn validate_document_name(name: &str) -> Result<()> {
    if name.is_empty() {
        return Err("a document name is required".into());
    }
    Ok(())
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
        let end = text.find(['\r', '\n']).unwrap_or(text.len());
        let (line, ending) = text.split_at(end);
        if !ending.is_empty() {
            remaining = Some(ending.strip_prefix("\r\n").unwrap_or(&ending[1..]));
        }
        Some(line)
    })
}

fn checked_cursor(text: &str, line: i64, column: i64) -> Result<(usize, usize)> {
    let current_line = usize::try_from(line)
        .ok()
        .and_then(|line| line.checked_sub(1))
        .and_then(|index| document_lines(text).nth(index))
        .ok_or_else(|| {
            format!(
                "cursor line must be an integer from 1 through {}",
                document_lines(text).count()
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
        .ok_or_else(|| format!("cursor column must be an integer from 1 through {last_column}"))?;
    Ok((line as usize, column))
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
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let position = Diagnostic::at(&text[..offset], String::new());
    (position.line, position.column)
}

fn validate_source(text: &str) -> Result<()> {
    if text.len() > scriptsaber_abi::MAX_SOURCE_BYTES {
        return Err(format!(
            "source exceeds the {}-byte limit",
            scriptsaber_abi::MAX_SOURCE_BYTES
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/internal/session.rs"]
mod tests;
