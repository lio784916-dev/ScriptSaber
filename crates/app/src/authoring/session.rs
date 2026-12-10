use std::sync::Arc;

use scriptsaber_core::{
    GeometryChange, GeometryScene, GeometryStep, PartialGeometry, SceneHandle, SceneMaterial,
    TextureValue,
};
use serde_json::{Value as Json, json};

use crate::authoring::{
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

pub(crate) use authoring::diagnostic_value;
pub(crate) use examples::NEW_SOURCE_TEMPLATE;
pub use examples::{Example, builtin_examples};
use preview::{Changes, Preview};
pub use scene::{
    RenderHand, RenderMesh, RenderScene, RenderTrail, SceneHalt, SceneOperation, SceneSource,
    TrailVertex,
};
pub(crate) use scene::{TrailAppearance, blade_length, build_trail, preview_trail_settings};

pub struct Session {
    name: String,
    document_id: u64,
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

    pub(crate) fn preview_time_s(&self) -> f64 {
        self.preview_time_s
    }

    pub(crate) fn advance_preview(&mut self, dt: f64, swing: super::Swing) -> bool {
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
        self.saved = text;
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

    pub(crate) fn byte_at(&self, line: i64, column: i64) -> Result<usize> {
        let (line, column) = checked_cursor(&self.current, line, column)?;
        Ok(cursor_offset(&self.current, line, column))
    }

    pub fn replace(&mut self, text: impl Into<Arc<str>>) -> Result<()> {
        self.replace_with(text, false, |_| Ok(()))
    }

    pub(crate) fn replace_with(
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

    pub(crate) fn saved_source(&self) -> Arc<str> {
        self.saved.clone()
    }

    pub(super) fn apply_ranges(&mut self, base: u64, edits: Vec<Replacement>) -> Result<Json> {
        self.require_revision(base)?;
        let candidate = editing::apply(&self.current, &edits).0;
        validate_source(&candidate)?;
        if candidate != *self.current {
            self.record_edit(HistoryEdit::Ranges(edits))?;
        }
        Ok(self.active_preview().displayed_stop(self.revision))
    }

    pub(crate) fn replace_range(
        &mut self,
        range: std::ops::Range<usize>,
        text: String,
    ) -> Result<()> {
        if self.current.get(range.clone()).is_none() {
            return Err("invalid UTF-8 editing range".into());
        }
        self.apply_ranges(self.revision, vec![Replacement { range, text }])?;
        Ok(())
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn cursor_byte(&self) -> usize {
        cursor_offset(&self.current, self.line, self.column)
    }

    pub(crate) fn move_cursor_byte(&mut self, offset: usize) {
        (self.line, self.column) = cursor_position(&self.current, offset);
    }

    pub(crate) fn editor_source(&self) -> &str {
        self.editing_text().0
    }

    pub(crate) fn editor_revision(&self) -> u64 {
        self.editing_text().1
    }

    pub(crate) fn editor_cursor(&self) -> usize {
        self.editing_cursor_offset()
    }

    pub(crate) fn selected_step(&self) -> (usize, usize, bool) {
        let preview = self.active_preview();
        (
            preview.displayed.stop(),
            preview.displayed.geometry.steps.len(),
            preview.is_stale(),
        )
    }

    pub(crate) fn selected_operation(&self) -> Option<&scriptsaber_core::GeometryStep> {
        let preview = self.active_preview();
        preview
            .displayed
            .geometry
            .steps
            .get(preview.displayed.stop().checked_sub(1)?)
    }

    pub(crate) fn step_texture(&self) -> Option<(&str, TextureValue)> {
        let step = self.selected_operation()?;
        match step.change {
            GeometryChange::Texture(value) => Some((&step.target, value)),
            _ => None,
        }
    }

    pub(crate) fn step_material(&self) -> Option<&SceneMaterial> {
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

    pub(crate) fn step_with(
        &mut self,
        requested: Option<usize>,
        publish: impl FnOnce(&PartialGeometry) -> Result<()>,
    ) -> Result<()> {
        self.select_preview(requested, |selected, _| {
            publish(&selected.displayed.geometry)
        })
    }

    pub(crate) fn current_steps(&self) -> &[GeometryStep] {
        &self.active_preview().current.geometry.steps
    }

    pub(crate) fn step_current_with(
        &mut self,
        stop: usize,
        publish: impl FnOnce(&PartialGeometry) -> Result<()>,
    ) -> Result<()> {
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
                let preview = self.whole_preview(&self.preview, &text, revision);
                self.apply_whole(text, line, column, preview)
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
            let (_, inverse) = editing::apply(&self.current, &draft.replacements);
            editing::move_offset(offset, &draft.replacements, &inverse)
        })
    }

    pub(crate) fn preview_geometry(&self) -> &Arc<scriptsaber_core::PartialGeometry> {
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

pub(crate) fn document_lines(text: &str) -> impl Iterator<Item = &str> {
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

fn validate_source(text: &str) -> Result<()> {
    if text.len() > scriptsaber_core::MAX_SOURCE_BYTES {
        return Err(format!(
            "source exceeds the {}-byte limit",
            scriptsaber_core::MAX_SOURCE_BYTES
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn oversized_sources_preserve_session_and_history() {
        let prefix = "\u{feff}// 刀\r\nblade {} grip {} trail {}\n//";
        let valid = format!(
            "{prefix}{}",
            " ".repeat(scriptsaber_core::MAX_SOURCE_BYTES - prefix.len())
        );
        let oversized = format!("{valid} ");
        let mut session = super::Session::new("test.scriptsaber", valid.as_str()).unwrap();
        let before = session.snapshot().unwrap();
        assert!(super::Session::new("test.scriptsaber", oversized.as_str()).is_err());
        assert!(
            session
                .open_source("other.scriptsaber", oversized.as_str())
                .is_err()
        );
        assert!(session.replace(oversized.as_str()).is_err());
        assert!(
            session
                .replace_range(valid.len()..valid.len(), " ".into())
                .is_err()
        );
        assert_eq!(session.snapshot().unwrap(), before);
        let header = before.split_once("[sources]\n").unwrap().0;
        let state = format!(
            "{header}[sources]\nsource_1 = {}\n",
            serde_json::to_string(&oversized).unwrap()
        );
        assert!(super::Session::restore(&state).is_err());
        assert_eq!(session.snapshot().unwrap(), before);
        assert!(session.undo(1).is_err());
        session.replace("changed").unwrap();
        session.undo(2).unwrap();
        assert_eq!(session.current(), valid);
    }

    use super::*;

    const ETCHED: &str = include_str!("../../../core/tests/fixtures/etched-saber.scriptsaber");

    #[test]
    fn stale_commands_and_failed_changes_preserve_the_active_drag() {
        let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();

        session.step(Some(18), |_| Ok(())).unwrap();
        assert!(session.begin_drag(0, 1, 18, 18, "control1").is_err());
        assert!(session.begin_drag(1, 1, 19, 18, "control1").is_err());
        assert!(session.begin_drag(1, 2, 18, 18, "control1").is_err());
        let begin = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
        assert_eq!(begin["editId"], 1);
        let preview = session.preview_drag(1, 2, [Some(-12.0), None]).unwrap();
        let controls = session.controls().unwrap();
        assert!(session.begin_drag(1, 1, 18, 18, "control2").is_err());
        assert!(session.preview_drag(1, 1, [Some(-14.0), None]).is_err());
        assert!(session.preview_drag(1, 3, [Some(f64::NAN), None]).is_err());
        assert!(session.commit_edit(1, 1).is_err());
        assert!(session.cancel_edit(2).is_err());
        assert!(session.undo(1).is_err());
        assert!(session.redo(1).is_err());
        assert!(session.snapshot().is_err());
        assert_eq!(session.controls().unwrap(), controls);
        assert_eq!(
            session.status()["displayedStop"]["revision"],
            preview["revision"]
        );

        session.step(Some(17), |_| Ok(())).unwrap();
        assert_eq!(
            session.status()["displayedStop"],
            json!({"revision": 1, "stop": 17})
        );
        assert!(session.commit_edit(1, 2).is_err());

        session.step(Some(18), |_| Ok(())).unwrap();
        let begin = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
        assert_eq!(begin["editId"], 2);
        session.preview_drag(2, 1, [Some(-12.0), None]).unwrap();
        session.replace("replacement body").unwrap();
        assert!(session.commit_edit(2, 1).is_err());
        assert_eq!(session.current(), "replacement body");
        assert_eq!(session.undo(4).unwrap(), json!({"revision": 5, "stop": 18}));
        assert_eq!(session.current(), ETCHED);
    }

    #[test]
    fn drag_history_tracks_the_live_cursor_and_noop_keeps_redo() {
        let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
        let line = 28;
        let cubic = ETCHED.lines().nth(line - 1).unwrap();
        let column = cubic.find("control2").unwrap() + 1;
        session.move_cursor(line as i64, column as i64).unwrap();
        session.step(Some(18), |_| Ok(())).unwrap();
        session.begin_drag(1, 1, 18, 18, "control1").unwrap();
        session.preview_drag(1, 1, [Some(-12.5), None]).unwrap();
        session.commit_edit(1, 1).unwrap();
        assert_eq!((session.line, session.column), (line, column + 2));
        session.step(Some(19), |_| Ok(())).unwrap();
        assert_eq!(session.undo(3).unwrap(), json!({"revision": 4, "stop": 19}));
        assert_eq!((session.line, session.column), (line, column));
        assert_eq!(session.current(), ETCHED);

        session.begin_drag(4, 4, 19, 18, "control1").unwrap();
        session.preview_drag(2, 1, [Some(-15.0), None]).unwrap();
        assert_eq!(
            session.commit_edit(2, 1).unwrap(),
            json!({"revision": 4, "stop": 19})
        );
        assert_eq!(session.redo(4).unwrap(), json!({"revision": 6, "stop": 19}));
        assert!(session.current().contains("control1 = (-12.5mm, 8mm)"));
        assert_eq!((session.line, session.column), (line, column + 2));
    }

    #[test]
    fn failed_steps_preserve_the_position_and_an_incomplete_whole_edit_keeps_the_old_view() {
        let text = include_str!("../../../core/tests/fixtures/compact-prism-core.scriptsaber");
        let mut session = Session::new("working.scriptsaber", text).unwrap();
        let mut out = Vec::new();
        let final_stop = session.steps().steps.len();
        session.step(Some(final_stop), record(&mut out)).unwrap();
        session.move_cursor(4, 2).unwrap();
        let selected = session.snapshot().unwrap();
        let original_output = out.clone();
        assert!(session.step(None, record(&mut out)).is_err());
        assert!(session.step(Some(99), record(&mut out)).is_err());
        assert!(
            session
                .step(Some(0), |_| Err("output failed".into()))
                .is_err()
        );
        assert_eq!(session.snapshot().unwrap(), selected);
        assert_eq!(out, original_output);

        session.replace(text).unwrap();
        assert_eq!(session.preview.displayed.stop(), final_stop);
        assert_eq!((session.line, session.column), (1, 1));

        session.replace("blade {\n    delete missing\n}\n").unwrap();
        assert_eq!(session.preview.displayed.stop(), final_stop);
        assert!(session.preview.is_stale());
        assert!(session.step(None, record(&mut out)).is_err());
        assert_eq!(out, original_output);
        session.step(Some(0), record(&mut out)).unwrap();
        assert_eq!(session.status()["displayedStop"]["revision"], 1);
        assert_eq!(session.status()["displayedStop"]["stop"], 0);
        assert_eq!(
            session.status()["displayedStop"]["requestedStop"],
            final_stop
        );
    }

    #[test]
    fn drag_cancellation_and_interruption_keep_independent_step_navigation() {
        let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();

        session.step(Some(18), |_| Ok(())).unwrap();
        session.begin_drag(1, 1, 18, 18, "control1").unwrap();
        session.preview_drag(1, 1, [Some(-12.0), None]).unwrap();
        session.step(Some(19), |_| Ok(())).unwrap();
        assert_eq!(
            session.cancel_edit(1).unwrap(),
            json!({"revision": 1, "stop": 19})
        );

        session.step(Some(18), |_| Ok(())).unwrap();
        session.begin_drag(1, 1, 18, 18, "control1").unwrap();
        session.preview_drag(2, 1, [Some(-12.0), None]).unwrap();
        session.step(Some(19), |_| Ok(())).unwrap();
        let offset = ETCHED.find("40mm").unwrap();
        let edit = session
            .apply_ranges(
                1,
                vec![Replacement {
                    range: offset..offset + 4,
                    text: "0mm".into(),
                }],
            )
            .unwrap();
        assert_eq!(edit["currentRevision"], 4);
        assert_eq!(edit["revision"], 1);
        assert_eq!(edit["stop"], 19);
        assert!(session.commit_edit(2, 1).is_err());
        assert_eq!(
            session.controls().unwrap()["controls"][1]["positionMm"],
            json!([-15.0, 8.0])
        );
        assert_eq!(session.undo(4).unwrap(), json!({"revision": 5, "stop": 19}));
    }

    #[test]
    fn rejected_ranges_and_xy_motion_leave_the_latest_draft_commit_eligible() {
        let text = format!(
            "let shared = 8mm\n{}",
            ETCHED.replace("(-15mm, 8mm)", "(-15mm, shared)")
        );
        let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
        session.step(Some(18), |_| Ok(())).unwrap();
        session.begin_drag(1, 1, 18, 18, "control1").unwrap();
        session.preview_drag(1, 1, [Some(-12.0), None]).unwrap();
        let controls = session.controls().unwrap();

        assert!(
            session
                .replace_range(text.len()..text.len() + 1, "!".into())
                .is_err()
        );
        assert!(session.apply_ranges(2, Vec::new()).is_err());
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
            json!({"revision": 3, "stop": 18})
        );
        assert_eq!(session.current(), text.replacen("-15mm", "-12mm", 1));
        session.undo(3).unwrap();
        assert_eq!(session.current(), text);
    }

    #[test]
    fn a_candidate_that_breaks_the_section_cannot_be_committed() {
        let text = "blade { let shape = path2(0mm, 0mm).lineTo(5mm, 0mm).lineTo(0mm, 5mm).close() let body = shape.extrude(50mm) }\ngrip {}\ntrail {}";
        let mut session = Session::new("working.scriptsaber", text).unwrap();
        session.step(Some(3), |_| Ok(())).unwrap();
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
            let text = format!("blade {{ {path} {rest} }}\ngrip {{}}\ntrail {{}}");
            let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
            session.step(Some(3), |_| Ok(())).unwrap();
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
        let path = "let edge = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()";
        for (mesh, operation) in [
            ("edge.extrude(50mm, endScale = 0.25)", "extrude"),
            ("edge.extrude(50mm).move(y = 1mm)", "move"),
        ] {
            let text = format!("blade {{ {path} let body = {mesh} }}\ngrip {{}}\ntrail {{}}");
            let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
            session.step(Some(3), |_| Ok(())).unwrap();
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
        let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
        session.step(Some(16), |_| Ok(())).unwrap();
        let name = "move(z = 350mm)";
        let start = ETCHED.find(name).unwrap();
        let result = session
            .apply_ranges(
                1,
                vec![Replacement {
                    range: start..start + name.len(),
                    text: String::new(),
                }],
            )
            .unwrap();
        assert_eq!(result["stop"], 15);
        assert_eq!(result["requestedStop"], 16);
        assert!(result["stopResetReason"].is_null());

        let result = session
            .apply_ranges(
                2,
                vec![Replacement {
                    range: start..start,
                    text: "move(z = 351mm)".into(),
                }],
            )
            .unwrap();
        assert_eq!(result, json!({"revision": 3, "stop": 16}));
    }

    #[test]
    fn renaming_a_binding_and_an_argument_keeps_the_call_selected() {
        let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
        session.step(Some(18), |_| Ok(())).unwrap();

        let declaration = ETCHED.find("let section").unwrap() + "let ".len();
        let use_site = ETCHED.find("section.extrude").unwrap();
        let control = ETCHED.find("-15mm").unwrap();
        let changes = vec![
            Replacement {
                range: declaration..declaration + "section".len(),
                text: "profile".into(),
            },
            Replacement {
                range: control..control + "-15".len(),
                text: "-13.5".into(),
            },
            Replacement {
                range: use_site..use_site + "section".len(),
                text: "profile".into(),
            },
        ];
        let result = session.apply_ranges(1, changes).unwrap();
        assert_eq!(result, json!({"revision": 2, "stop": 18}));
        let step = &session.preview.displayed.geometry.steps[17];
        assert_eq!(
            (&*step.target, &*step.operation),
            ("blade.profile", "cubicTo")
        );
    }

    #[test]
    fn a_step_past_the_successful_prefix_reports_why_evaluation_stopped() {
        let call = "section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
        let text = ETCHED.replacen(call, "section.", 1);
        let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
        let steps = session.steps();
        assert_eq!(steps.entries().count(), 20);
        let halt = steps.metadata()["evaluationStopped"].clone();
        assert_eq!(
            halt["range"]["start"],
            text.find("section.").unwrap() + "section.".len()
        );
        assert_eq!(
            (halt["line"].as_u64(), halt["column"].as_u64()),
            (Some(32), Some(24))
        );

        let mut output = Vec::new();
        session.step(Some(20), record(&mut output)).unwrap();
        let status = session.status();
        assert_eq!(status["evaluationStopped"], halt);
        assert_eq!(output[0]["evaluationStopped"], halt);

        let old_output = output.clone();
        for stop in [None, Some(21)] {
            let error = session
                .step(stop, record(&mut output))
                .unwrap_err()
                .to_string();
            assert!(error.contains("after geometry stop 20 on line 32, column 24"));
            assert!(error.contains(halt["message"].as_str().unwrap()));
        }
        assert_eq!(session.status(), status);
        assert_eq!(output, old_output);
    }

    #[test]
    fn a_cursor_inside_a_replacement_is_clamped_to_a_unicode_boundary() {
        let text = format!("// abcd\r\n{ETCHED}");
        let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
        session.move_cursor(1, 5).unwrap();
        session.replace_range(3..7, "刀c".into()).unwrap();
        assert_eq!(session.status()["cursor"], json!({"line": 1, "column": 4}));
        assert!(session.current().starts_with("// 刀c\r\n"));
    }

    fn record(out: &mut Vec<Json>) -> impl FnOnce(Json) -> Result<()> + '_ {
        |view| {
            out.push(view);
            Ok(())
        }
    }
}
