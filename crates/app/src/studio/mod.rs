mod ai;
mod command;
mod draw;
mod preview;
mod section;
mod source;
mod syntax;
mod texture;

use std::sync::Arc;

use scriptsaber_lang::{GeometryChange, GeometryStep};
use scriptsaber_model::{FrameHand, MAX_SOURCE_BYTES};
use serde_json::{Value, json};

use crate::{
    ActionKind, App, AppError, Direction, Input, IoResult, Key, Pane, PreviewMesh, PreviewScene,
    PreviewTrail,
    authoring::{NEW_SOURCE_TEMPLATE, Result, Session, ViewSettings},
    catalog::{Entry, Work},
    editor::{Editor, LABEL_LIMIT, TEXT_ROW, single_line},
    font::Atlas,
    runtime::viewer_pose,
    ui::{
        Rect, ResolvedLayout, TextTip,
        views::{DisplayMode, Page, SlotId, StudioAction, UiAction},
    },
};

use preview::Preview;
use section::{Drag, Plane};
use source::SourceEditor;
use texture::TexturePreview;

impl DisplayMode {
    fn key(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Section => "section",
            Self::Texture => "texture",
            Self::Material => "material",
        }
    }

    fn for_step(session: &Session) -> Self {
        Self::for_operation(session.selected_operation())
    }

    fn for_operation(operation: Option<&GeometryStep>) -> Self {
        match operation.map(|step| &step.change) {
            Some(GeometryChange::Section { .. }) => Self::Section,
            Some(GeometryChange::Texture(_)) => Self::Texture,
            Some(GeometryChange::Material) => Self::Material,
            _ => Self::Preview,
        }
    }

    fn has_mode_data(self, step: Option<&GeometryStep>, section: bool) -> bool {
        match self {
            Self::Preview => true,
            Self::Section => section,
            Self::Texture => Self::for_operation(step) == Self::Texture,
            Self::Material => step.is_some_and(|step| step.material.is_some()),
        }
    }

    fn is_3d(self) -> bool {
        matches!(self, Self::Preview | Self::Material)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paste {
    Source,
    File,
}

enum Intent {
    None,
    Revert,
    Save,
    ShowSource,
    Copy(String),
    ReadClipboard(Paste),
}

pub(crate) struct Draft {
    source: Arc<str>,
    file: String,
}

#[derive(Clone, Copy, Default)]
struct Pointer {
    hover: Option<StudioAction>,
    pressed: Option<StudioAction>,
}

pub(crate) struct Studio {
    session: Session,
    origin: String,
    saved: Draft,
    file: Editor,
    source: SourceEditor,
    step_scroll_pending: bool,
    isolate_step: bool,
    preview: Preview,
    texture: TexturePreview,
    refresh_preview: bool,
    status: String,
    focus: Option<StudioAction>,
    pointers: [Pointer; 3],
    last_source_point: [f32; 2],
    diagnostic_focus: Option<StudioAction>,
    diagnostic_tip: TextTip,
    drag: Option<Drag>,
    pending_clipboard: Option<(u32, Paste, u64)>,
    pending_save: Option<(u32, String, Arc<Work>)>,
}

impl Studio {
    fn new(origin: String, file: String, input: Arc<str>, draft: Option<&Draft>) -> Result<Self> {
        let mut session = Session::new(&file, input.clone())?;
        if let Some(draft) = draft {
            session.replace(draft.source.clone())?;
        }
        session.set_view_settings(ViewSettings {
            left: viewer_pose(FrameHand::Left),
            right: viewer_pose(FrameHand::Right),
            ..ViewSettings::default()
        })?;
        let (_, total, _) = session.selected_step();
        session.step(Some(total), |_| Ok(()))?;
        let mut editor = Editor::default();
        editor.replace(draft.map_or_else(|| file.clone(), |draft| draft.file.clone()));
        let mut source = SourceEditor::default();
        source.update_analysis(&session, true, false);
        Ok(Self {
            session,
            origin,
            saved: Draft {
                source: input,
                file,
            },
            file: editor,
            source,
            step_scroll_pending: false,
            isolate_step: false,
            preview: Preview::default(),
            texture: TexturePreview::default(),
            refresh_preview: true,
            status: String::new(),
            focus: Some(StudioAction::Source),
            pointers: [Pointer::default(); 3],
            last_source_point: [0.0; 2],
            diagnostic_focus: None,
            diagnostic_tip: TextTip::default(),
            drag: None,
            pending_clipboard: None,
            pending_save: None,
        })
    }

    fn dirty(&self) -> bool {
        self.session.current() != self.saved.source.as_ref() || self.file.text != self.saved.file
    }

    pub(crate) fn is_saving(&self) -> bool {
        self.pending_save.is_some()
    }

    pub(crate) fn preview_content(&self) -> &Arc<crate::content::SaberContent> {
        &self.preview.content
    }

    pub(crate) fn preview_time_s(&self) -> f64 {
        self.session.preview_time_s()
    }

    pub(crate) fn preview_paints(
        &self,
        content: &crate::content::SaberContent,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> std::result::Result<Vec<crate::content::ContentPaint>, AppError> {
        self.session
            .preview_paints(content, hand, time, speed)
            .map_err(|_| AppError::InvalidSource)
    }

    pub(crate) fn invalidate_preview(&mut self) {
        self.refresh_preview = true;
    }

    pub(crate) fn clear_preview_capture(&mut self) {
        if self.preview.capture.take().is_some() {
            self.preview.highlight = true;
            self.invalidate_preview();
        }
    }

    pub(crate) fn standalone_name(&self) -> Option<&str> {
        self.origin.is_empty().then_some(&self.file.text)
    }

    pub(crate) fn status_text(&self) -> &str {
        &self.status
    }

    pub(crate) fn status(&self) -> Value {
        let (stop, count, stale) = self.session.selected_step();
        let view = self.session.view_settings();
        let section = &self.session.scene().section;
        json!({
            "session": self.session.status(),
            "source": self.session.current(),
            "file": self.file.text,
            "dirty": self.dirty(),
            "status": self.status,
            "saving": self.pending_save.is_some(),
            "diagnostics": self.source.diagnostics.len(),
            "candidates": self.source.completion.as_ref().map_or(0, |list| list.candidates.len()),
            "stop": stop, "steps": count, "stale": stale,
            "displayMode": self.display_mode().key(),
            "isolateStep": self.isolate_step,
            "sectionPoints": section.as_ref().map_or(0, |section| section.points_m.len()),
            "sectionHandles": section.as_ref().map_or(0, |path| path.handles.len()),
            "combo": self.session.combo(),
            "swingPlayback": view.swing.json(),
            "previewTime": self.session.preview_time_s(),
            "previewMeshes": self.preview.placed.meshes.len(),
            "previewTrails": self.preview.placed.trails.len(),
            "frameError": self.preview.frame_error,
        })
    }

    pub(crate) fn placed_preview(&self) -> &crate::preview::PlacedPreview {
        &self.preview.placed
    }

    pub(crate) fn scene(&self) -> PreviewScene {
        self.preview.placed.scene
    }

    pub(crate) fn mesh(&self, index: u32) -> Option<&PreviewMesh> {
        self.preview.placed.meshes.get(index as usize)
    }

    fn display_mode(&self) -> DisplayMode {
        self.preview.display_mode(&self.session)
    }

    fn has_mode_data(&self, mode: DisplayMode) -> bool {
        mode.has_mode_data(
            self.session.selected_operation(),
            self.session.scene().section.is_some(),
        )
    }

    pub(crate) fn rotation_clip(&self, layout: &ResolvedLayout, vr: bool) -> Rect {
        if self.display_mode() == DisplayMode::Preview || !vr && self.display_mode().is_3d() {
            layout.slot(SlotId::SourcePreviewContent)
        } else {
            Rect::default()
        }
    }

    pub(crate) fn blocks_preview_scroll(&self, layout: &ResolvedLayout, point: [f32; 2]) -> bool {
        self.diagnostic_tip.keeps_hover(point)
            || [SlotId::CodeEditor, SlotId::DetailsPanel]
                .into_iter()
                .any(|slot| layout.slot(slot).contains(point))
    }

    pub(crate) fn trail(&self, index: u32) -> Option<&PreviewTrail> {
        self.preview.placed.trails.get(index as usize)
    }

    pub(crate) fn cancel_pointer(&mut self) {
        self.cancel_preview_pointer();
        self.cancel_detail_pointer();
        self.pointers = Default::default();
    }

    fn cancel_preview_pointer(&mut self) {
        if let Some(drag) = self.drag.take() {
            let _ = self.session.cancel_edit(drag.id);
            self.refresh_preview = true;
        }
        self.texture.pointer = None;
    }

    fn cancel_detail_pointer(&mut self) {
        self.diagnostic_focus = None;
        self.diagnostic_tip.reset();
    }

    fn cancel_pane_pointer(&mut self, pane: Pane, editor_pane: Pane) {
        self.pointers[pane as usize] = Pointer::default();
        if pane == Pane::Main {
            self.cancel_preview_pointer();
        }
        if pane == editor_pane {
            self.cancel_detail_pointer();
        }
    }

    fn fit_viewport(&mut self, layout: &ResolvedLayout, atlas: &Atlas, editor_pane: Pane) {
        self.cancel_pane_pointer(layout.pane, editor_pane);
        self.refresh_preview |= layout.pane == Pane::Main;
        if layout.slot(SlotId::CodeEditor).height() > 0.0 {
            self.source
                .scroll(&self.session, layout.slot(SlotId::CodeEditor), 0.0, atlas);
            self.reveal_step(layout.slot(SlotId::CodeEditor), atlas);
            self.source.detail_scroll = layout
                .list(SlotId::DetailList)
                .clamp(self.source.detail_scroll);
        }
    }

    fn change_focus(&mut self, control: Option<StudioAction>) {
        if self.focus != control {
            self.pending_clipboard = None;
            self.focus = control;
        }
        self.source.composing.clear();
        self.file.preedit.clear();
    }

    fn update_analysis(&mut self, select_completion: bool) {
        let source_focused = self.focus == Some(StudioAction::Source) && self.drag.is_none();
        self.source
            .update_analysis(&self.session, source_focused, select_completion);
    }

    fn input(
        &mut self,
        input: Input,
        layout: &ResolvedLayout,
        atlas: &Atlas,
        editor_pane: Pane,
    ) -> Result<Intent> {
        if self.pending_save.is_some() {
            return Ok(Intent::None);
        }
        let pane = layout.pane as usize;
        let preview_content = layout.slot(SlotId::SourcePreviewContent);
        let editor = layout.pane == editor_pane;
        let preview = layout.pane == Pane::Main;
        match input {
            Input::Move(position) | Input::Press(position) | Input::Release(position) => {
                let point = [
                    position[0] * layout.viewport.width(),
                    position[1] * layout.viewport.height(),
                ];
                if preview {
                    self.texture.pointer = preview_content.contains(point).then_some(point);
                }
                if editor
                    && matches!(input, Input::Move(_))
                    && self.pointers[pane].pressed.is_none()
                    && (!preview || self.drag.is_none())
                    && self.diagnostic_tip.keeps_hover(point)
                {
                    return Ok(Intent::None);
                }
                let control = self.hit(layout, point);
                if self.pointers[pane].hover != control {
                    self.pointers[pane].hover = control;
                    if editor {
                        self.diagnostic_tip.reset();
                    }
                }
                if matches!(input, Input::Press(_)) {
                    self.pointers[pane].pressed = control;
                    if editor {
                        self.diagnostic_focus =
                            control.filter(|c| matches!(c, StudioAction::Diagnostic(_)));
                        self.diagnostic_tip.reset();
                    }
                    if self.display_mode() == DisplayMode::Section
                        && preview_content.contains(point)
                    {
                        self.change_focus(None);
                        self.start_drag(preview_content, point)?;
                    } else {
                        match control {
                            Some(StudioAction::Source) => {
                                if self.focus != control {
                                    self.change_focus(control);
                                }
                                self.last_source_point = point;
                                self.source.focus_pointer(
                                    &mut self.session,
                                    layout.slot(SlotId::CodeEditor),
                                    point,
                                    false,
                                    atlas,
                                );
                                if self.display_mode() == DisplayMode::Section {
                                    self.follow_section_line(layout, atlas)?;
                                }
                            }
                            Some(StudioAction::File) => {
                                self.file.focus_pointer(
                                    layout.slot(SlotId::FileInput),
                                    point[0],
                                    self.focus == control,
                                    atlas,
                                );
                                self.change_focus(control);
                            }
                            _ => {}
                        }
                    }
                } else if self.pointers[pane].pressed == Some(StudioAction::Source)
                    && point != self.last_source_point
                    && !layout.slot(SlotId::Shortcuts).contains(point)
                {
                    self.last_source_point = point;
                    self.source.focus_pointer(
                        &mut self.session,
                        layout.slot(SlotId::CodeEditor),
                        point,
                        true,
                        atlas,
                    );
                }
                if preview && let Some(drag) = &mut self.drag {
                    let outcome = drag.preview(&mut self.session, point);
                    self.refresh_preview = true;
                    if matches!(input, Input::Release(_)) {
                        let drag = self.drag.take().unwrap();
                        let outcome = if drag.sequence == 0 {
                            self.session.cancel_edit(drag.id)
                        } else {
                            outcome.and_then(|()| self.session.commit_edit(drag.id, drag.sequence))
                        };
                        if outcome.is_err() {
                            let _ = self.session.cancel_edit(drag.id);
                        }
                        self.source.anchor = None;
                        self.source_changed(layout, atlas);
                        outcome?;
                    } else {
                        outcome?;
                    }
                    return Ok(Intent::None);
                }
                if matches!(input, Input::Release(_))
                    && let Some(control) = self.pointers[pane]
                        .pressed
                        .take()
                        .filter(|pressed| Some(*pressed) == control)
                {
                    return self.activate(control, layout, atlas);
                }
            }
            Input::Scroll { position, delta_y } => {
                let point = [
                    position[0] * layout.viewport.width(),
                    position[1] * layout.viewport.height(),
                ];
                if self.diagnostic_tip.scroll(point, delta_y) {
                    return Ok(Intent::None);
                }
                if layout.slot(SlotId::CodeEditor).contains(point) {
                    self.source.scroll(
                        &self.session,
                        layout.slot(SlotId::CodeEditor),
                        delta_y,
                        atlas,
                    );
                } else if layout.slot(SlotId::DetailsPanel).contains(point) {
                    self.source.detail_scroll = layout
                        .list(SlotId::DetailList)
                        .clamp(self.source.detail_scroll + delta_y);
                }
                self.pointers[pane].hover = self.hit(layout, point);
                self.diagnostic_tip.reset();
            }
            Input::FocusLost => {
                if editor {
                    self.change_focus(None);
                }
                self.cancel_pane_pointer(layout.pane, editor_pane);
            }
            Input::Text(text) => match self.focus {
                Some(StudioAction::Source) => {
                    self.source.insert(&mut self.session, text)?;
                    self.source_changed(layout, atlas);
                }
                Some(StudioAction::File) => self.file.insert(&text),
                _ => {}
            },
            Input::Preedit(text) => match self.focus {
                Some(StudioAction::Source) => {
                    self.diagnostic_focus = None;
                    self.source.composing = single_line(&text, LABEL_LIMIT * 4);
                    self.source
                        .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
                }
                Some(StudioAction::File) => {
                    self.file.preedit = single_line(&text, LABEL_LIMIT);
                }
                _ => {}
            },
            Input::Key(key) => return self.key(key, layout, atlas),
            Input::Select(direction)
                if self.focus == Some(StudioAction::Source) && self.source.composing.is_empty() =>
            {
                self.diagnostic_focus = None;
                self.source.navigate(
                    &mut self.session,
                    direction,
                    true,
                    layout.slot(SlotId::CodeEditor),
                    atlas,
                );
                self.source
                    .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
            }
            Input::Select(_) | Input::RotationAxis { .. } | Input::ZoomAxis { .. } => {}
        }
        Ok(Intent::None)
    }

    fn hit(&self, layout: &ResolvedLayout, point: [f32; 2]) -> Option<StudioAction> {
        match layout.hit(point) {
            Some(UiAction::Studio(action)) => Some(action),
            _ => None,
        }
    }

    fn detail_count(&self) -> usize {
        match &self.source.completion {
            Some(completion) => completion.candidates.len(),
            None => self.source.diagnostics.len(),
        }
    }

    fn key(&mut self, key: Key, layout: &ResolvedLayout, atlas: &Atlas) -> Result<Intent> {
        let had_diagnostic_focus = self.diagnostic_focus.take().is_some();
        self.diagnostic_tip.reset();
        if !self.source.composing.is_empty() {
            if key == Key::Escape {
                self.source.composing.clear();
                self.source
                    .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
            }
            return Ok(Intent::None);
        }
        if key == Key::Escape {
            if self.drag.is_some() {
                self.cancel_pointer();
            } else if self.source.keyboard_completion {
                self.source.keyboard_completion = false;
            } else if self.source.completion.is_some() || self.source.signature.is_some() {
                self.source.dismiss_completion(&self.session);
            } else if had_diagnostic_focus {
                self.pointers[layout.pane as usize].hover = None;
            } else {
                self.change_focus(None);
            }
            return Ok(Intent::None);
        }
        if let Some(StudioAction::File) = self.focus {
            let editor = &mut self.file;
            match key {
                Key::Home => editor.caret = 0,
                Key::End => editor.caret = editor.text.len(),
                Key::Left => editor.caret = editor.previous(),
                Key::Right => editor.caret = editor.next(),
                Key::Backspace => editor.backspace(),
                Key::Delete => editor.delete(),
                Key::Enter => self.change_focus(None),
                Key::Copy => return Ok(Intent::Copy(editor.text.clone())),
                Key::Paste => return Ok(Intent::ReadClipboard(Paste::File)),
                _ => {}
            }
            return Ok(Intent::None);
        }
        if self.focus != Some(StudioAction::Source) {
            return Ok(Intent::None);
        }
        let revision = self.session.revision();
        match key {
            Key::Backspace | Key::Delete => {
                self.source.delete(&mut self.session, key)?;
                self.source_changed(layout, atlas);
            }
            Key::Undo | Key::Redo => self.history(key == Key::Undo, revision, layout, atlas)?,
            Key::Copy | Key::Cut => {
                let range = self.source.range(&self.session);
                if !range.is_empty() {
                    let text = self.session.current()[range.clone()].to_owned();
                    if key == Key::Cut {
                        self.source
                            .replace(&mut self.session, range, String::new())?;
                        self.source_changed(layout, atlas);
                    }
                    return Ok(Intent::Copy(text));
                }
            }
            Key::Paste => return Ok(Intent::ReadClipboard(Paste::Source)),
            Key::SelectAll => {
                let start = if self.session.current().starts_with('\u{feff}') {
                    3
                } else {
                    0
                };
                self.source.anchor = Some(start);
                let end = self.session.current().len();
                self.source.select(&mut self.session, end, true);
            }
            Key::Complete => self.source.complete(&self.session),
            Key::Up | Key::Down if self.source.keyboard_completion => {
                let max = self.detail_count().saturating_sub(1);
                self.source.candidate = if key == Key::Up {
                    self.source.candidate.saturating_sub(1)
                } else {
                    (self.source.candidate + 1).min(max)
                };
                self.source.detail_scroll = layout
                    .list(SlotId::DetailList)
                    .reveal(self.source.candidate, self.source.detail_scroll);
            }
            Key::Enter | Key::Tab if self.source.keyboard_completion => {
                self.source
                    .accept(&mut self.session, self.source.candidate)?;
                self.source_changed(layout, atlas);
            }
            Key::Enter | Key::Tab => {
                let text = if key == Key::Tab {
                    "    ".to_owned()
                } else {
                    let (_, _, line) =
                        source::line_at(self.session.current(), self.session.cursor_byte());
                    format!(
                        "\n{}",
                        line.chars()
                            .take_while(|ch| matches!(ch, ' ' | '\t'))
                            .collect::<String>()
                    )
                };
                self.source.insert(&mut self.session, text)?;
                self.source_changed(layout, atlas);
            }
            _ => {
                let direction = match key {
                    Key::Left => Direction::Left,
                    Key::Right => Direction::Right,
                    Key::Up => Direction::Up,
                    Key::Down => Direction::Down,
                    Key::Home => Direction::Home,
                    Key::End => Direction::End,
                    _ => return Ok(Intent::None),
                };
                self.source.navigate(
                    &mut self.session,
                    direction,
                    false,
                    layout.slot(SlotId::CodeEditor),
                    atlas,
                );
            }
        }
        self.source
            .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
        Ok(Intent::None)
    }

    fn history(
        &mut self,
        undo: bool,
        revision: u64,
        layout: &ResolvedLayout,
        atlas: &Atlas,
    ) -> Result<()> {
        if undo {
            self.session.undo(revision)?;
        } else {
            self.session.redo(revision)?;
        }
        self.source.anchor = None;
        self.source_changed(layout, atlas);
        Ok(())
    }

    fn source_changed(&mut self, layout: &ResolvedLayout, atlas: &Atlas) {
        self.preview.capture = None;
        self.preview.highlight = false;
        self.refresh_preview = true;
        self.step_scroll_pending = false;
        self.diagnostic_focus = None;
        self.diagnostic_tip.reset();
        self.source
            .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
        self.status.clear();
    }

    fn reveal_range(
        &mut self,
        range: std::ops::Range<usize>,
        layout: &ResolvedLayout,
        atlas: &Atlas,
    ) {
        self.step_scroll_pending = false;
        self.change_focus(Some(StudioAction::Source));
        self.source.select(&mut self.session, range.start, false);
        self.source.select(&mut self.session, range.end, true);
        self.source
            .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
    }

    fn reveal_step(&mut self, code: Rect, atlas: &Atlas) {
        if !self.step_scroll_pending || code.height() < TEXT_ROW {
            return;
        }
        self.step_scroll_pending = false;
        let (stop, _, stale) = self.session.selected_step();
        if stop == 0 {
            self.source.scroll = 0.0;
        } else if !stale && let Some(operation) = self.session.selected_operation() {
            self.source
                .reveal_offset(&self.session, operation.name_span.start, code, atlas);
        }
    }

    fn activate(
        &mut self,
        control: StudioAction,
        layout: &ResolvedLayout,
        atlas: &Atlas,
    ) -> Result<Intent> {
        use StudioAction::*;
        let revision = self.session.revision();
        let (stop, count, stale) = self.session.selected_step();
        match control {
            Revert => return Ok(Intent::Revert),
            Save => return Ok(Intent::Save),
            Undo => self.history(true, revision, layout, atlas)?,
            Redo => self.history(false, revision, layout, atlas)?,
            Candidate(index) => {
                self.source.accept(&mut self.session, index)?;
                self.change_focus(Some(Source));
                self.source_changed(layout, atlas);
            }
            Diagnostic(index) => {
                let range = self.source.diagnostics[index].range.clone();
                self.reveal_range(range, layout, atlas);
            }
            StepStart | StepBack | StepNext | StepEnd => {
                let next = match control {
                    StepStart => 0,
                    StepBack => stop.saturating_sub(1),
                    StepNext => (stop + 1).min(count),
                    _ => count,
                };
                self.select_step(next, layout, atlas, |_| Ok(()))?;
            }
            PreviewMode(mode) => {
                if self.has_mode_data(mode) && mode != self.display_mode() {
                    self.preview.capture = Some(preview::CaptureView {
                        mode,
                        framing: None,
                    });
                    self.invalidate_preview();
                }
            }
            IsolateStep if !self.is_saving() => {
                self.isolate_step = !self.isolate_step;
                self.clear_preview_capture();
                self.invalidate_preview();
            }
            StepSource if !stale => {
                if let Some(operation) = self.session.selected_operation() {
                    self.reveal_range(operation.call_span.clone(), layout, atlas);
                    self.step_scroll_pending = layout.slot(SlotId::CodeEditor).height() < TEXT_ROW;
                    if layout.page == Page::Ai {
                        return Ok(Intent::ShowSource);
                    }
                }
            }
            Source | File | StepSource | IsolateStep => {}
        }
        Ok(Intent::None)
    }

    fn select_step(
        &mut self,
        stop: usize,
        layout: &ResolvedLayout,
        atlas: &Atlas,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<()> {
        self.session.step(Some(stop), publish)?;
        self.step_changed(layout, atlas);
        Ok(())
    }

    fn step_changed(&mut self, layout: &ResolvedLayout, atlas: &Atlas) {
        self.preview.capture = None;
        self.preview.highlight = true;
        self.refresh_preview = true;
        self.step_scroll_pending = true;
        self.reveal_step(layout.slot(SlotId::CodeEditor), atlas);
        self.status.clear();
    }

    fn follow_section_line(&mut self, layout: &ResolvedLayout, atlas: &Atlas) -> Result<()> {
        let (_, _, stale) = self.session.selected_step();
        if stale {
            return Ok(());
        }
        let (line, _, _) = source::line_at(self.session.current(), self.session.cursor_byte());
        if let Some(index) = self
            .session
            .steps()
            .steps
            .iter()
            .rposition(|step| step.line == line + 1)
        {
            self.session.step(Some(index + 1), |_| Ok(()))?;
            self.preview.capture = None;
            self.preview.highlight = true;
            self.refresh_preview = true;
            self.source
                .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
        }
        Ok(())
    }

    fn start_drag(&mut self, rect: crate::ui::Rect, point: [f32; 2]) -> Result<()> {
        let Some(section) = &self.session.scene().section else {
            return Ok(());
        };
        let plane = Plane::new(rect, section);
        let Some(handle) = plane.handle(section, point) else {
            return Ok(());
        };
        let position = handle.position_m;
        let coordinates: [Option<f32>; 2] =
            std::array::from_fn(|axis| handle.coordinates[axis].as_ref().map(|_| position[axis]));
        let role = handle.role.clone();
        let step = handle.step;
        let revision = self.session.revision();
        let (stop, _, stale) = self.session.selected_step();
        if stale || coordinates.iter().all(Option::is_none) {
            return Err("This section point is read-only at the displayed step.".into());
        }
        let result = self
            .session
            .begin_drag(revision, revision, stop, step, &role)?;
        self.drag = Some(Drag {
            id: result["editId"].as_u64().expect("engine edit ID"),
            plane,
            press: point,
            coordinates,
            sequence: 0,
        });
        Ok(())
    }

    fn paste(
        &mut self,
        kind: Paste,
        text: &str,
        layout: &ResolvedLayout,
        atlas: &Atlas,
    ) -> Result<()> {
        match kind {
            Paste::Source => self.source.insert(&mut self.session, text.to_owned())?,
            Paste::File => {
                self.file.insert(text);
                return Ok(());
            }
        }
        self.source_changed(layout, atlas);
        Ok(())
    }
}

impl App {
    pub(crate) fn set_page(&mut self, page: Page) {
        let page = page.for_host(self.host);
        if self.page == page {
            return;
        }
        self.page = page;
        self.file_menu_open = false;
        self.axial_drag.cancel();
        self.pointers = Default::default();
        self.row_tip.reset();
        if let Some(studio) = &mut self.studio {
            studio.cancel_pointer();
            studio.pending_clipboard = None;
            if page == Page::Source {
                studio.change_focus(Some(StudioAction::Source));
            } else {
                studio.change_focus(None);
            }
            studio.invalidate_preview();
        }
        self.ai.blur();
        self.update_source_focus();
        self.scene_dirty = true;
        self.ui_dirty = true;
    }

    pub(crate) fn ensure_source_workspace(&mut self) {
        if self.page.uses_studio()
            && self.studio.is_none()
            && let Ok(studio) = self.current_studio()
        {
            self.attach_studio(studio);
        }
    }

    fn current_studio(&self) -> Result<Studio> {
        let id = self.settings.selected.clone();
        let (entry, source) = self.studio_saved_source(&id);
        let source = source.ok_or("No source loaded")?;
        let name = entry.map_or("saber.scriptsaber", |entry| entry.name.as_str());
        let name = if entry.is_some_and(|entry| !entry.builtin) {
            id.clone()
        } else {
            self.studio_copy_name(name)
        };
        let draft = self.drafts.get(&id);
        Studio::new(id, name, source, draft)
    }

    pub(crate) fn new_source(&mut self) -> Result<()> {
        if self.source_is_saving() {
            return Err("Wait for the source save to complete".into());
        }
        if self
            .studio
            .as_ref()
            .is_some_and(|studio| studio.origin.is_empty() && studio.dirty())
        {
            return Err("Save or revert the current new source first".into());
        }
        let name = self.studio_copy_name("saber.scriptsaber");
        self.install_studio(Studio::new(
            String::new(),
            name,
            NEW_SOURCE_TEMPLATE.into(),
            None,
        )?);
        Ok(())
    }

    pub(crate) fn refit_source(&mut self, pane: Pane) {
        let layout = self.layout(pane);
        let editor_pane = self.catalog_pane();
        if let Some(studio) = &mut self.studio {
            studio.fit_viewport(&layout, &self.atlas, editor_pane);
        }
    }

    pub(crate) fn update_source_focus(&mut self) {
        self.text_focused = match self.page {
            Page::Source => self
                .studio
                .as_ref()
                .is_some_and(|studio| studio.focus.is_some()),
            Page::Ai => self.ai.is_focused(),
            _ => false,
        };
    }

    fn studio_saved_source(&self, id: &str) -> (Option<&Entry>, Option<Arc<str>>) {
        let entry = self
            .catalog
            .index(id)
            .map(|index| &self.catalog.entries[index]);
        let source = entry.and_then(|entry| entry.invalid.clone()).or_else(|| {
            self.assembly.work.as_ref().map(|work| {
                Arc::from(std::str::from_utf8(&work.source).expect("validated UTF-8 source"))
            })
        });
        (entry, source)
    }

    fn install_studio(&mut self, studio: Studio) {
        self.archive_source_workspace();
        self.reset_preview_view();
        self.set_page(Page::Source);
        self.attach_studio(studio);
    }

    fn attach_studio(&mut self, mut studio: Studio) {
        studio.change_focus((self.page == Page::Source).then_some(StudioAction::Source));
        self.studio = Some(studio);
        self.update_source_focus();
        self.scene_dirty = true;
        self.ui_dirty = true;
    }

    fn studio_copy_name(&self, name: &str) -> String {
        let stem = name
            .strip_suffix(".scriptsaber")
            .filter(|name| !name.is_empty())
            .unwrap_or("saber");
        let mut count = 1;
        loop {
            let name = if count == 1 {
                format!("{stem}-edit.scriptsaber")
            } else {
                format!("{stem}-edit-{count}.scriptsaber")
            };
            if !self
                .catalog
                .entries
                .iter()
                .any(|entry| entry.id.eq_ignore_ascii_case(&name))
            {
                return name;
            }
            count += 1;
        }
    }

    pub(crate) fn archive_source_workspace(&mut self) {
        if let Some(studio) = self.studio.take() {
            if !studio.origin.is_empty() {
                if studio.dirty() {
                    self.drafts.insert(
                        studio.origin,
                        Draft {
                            source: studio.session.current_source(),
                            file: studio.file.text,
                        },
                    );
                } else {
                    self.drafts.remove(&studio.origin);
                }
            }
            self.update_source_focus();
            self.ui_dirty = true;
            self.scene_dirty = true;
        }
    }

    pub(crate) fn invalidate_source_workspace(&mut self) {
        if self
            .studio
            .as_ref()
            .is_some_and(|studio| !studio.origin.is_empty() && !studio.is_saving())
        {
            self.archive_source_workspace();
        }
    }

    fn reverted_source(&self) -> Result<Studio> {
        let studio = self.studio.as_ref().ok_or("No source loaded")?;
        let source = if studio.origin == self.settings.selected {
            self.studio_saved_source(&studio.origin).1
        } else {
            None
        }
        .unwrap_or_else(|| studio.saved.source.clone());
        let mut clean = Studio::new(
            studio.origin.clone(),
            studio.saved.file.clone(),
            source,
            None,
        )?;
        clean.status = self
            .settings
            .language
            .text("Changes reverted", "変更を破棄しました")
            .to_owned();
        Ok(clean)
    }

    fn apply_reverted_source(&mut self, clean: Studio) {
        let origin = clean.origin.clone();
        self.install_studio(clean);
        self.drafts.remove(&origin);
    }

    pub(crate) fn remember_invalid(&mut self, index: usize, bytes: &[u8]) {
        self.catalog.entries[index].invalid = if bytes.len() <= MAX_SOURCE_BYTES {
            std::str::from_utf8(bytes).ok().map(Arc::from)
        } else {
            None
        };
        if self.catalog.entries[index].id == self.settings.selected {
            self.invalidate_source_workspace();
        }
    }

    pub(crate) fn studio_input(&mut self, input: Input, workspace: &ResolvedLayout) {
        let editor_pane = self.catalog_pane();
        let studio = self.studio.as_mut().expect("source input has a workspace");
        let pane = workspace.pane;
        self.pane_ui_dirty |= pane.flag();
        // Press/release and text commands can change focus, steps, or status on another pane.
        self.ui_dirty |= !matches!(
            input,
            Input::Move(_) | Input::Scroll { .. } | Input::FocusLost
        );
        let typed = matches!(&input, Input::Text(text) if !text.is_empty());
        let dragging_preview = pane == Pane::Main && studio.drag.is_some();
        let outcome = studio.input(input, workspace, &self.atlas, editor_pane);
        studio.update_analysis(typed && outcome.is_ok());
        if studio.refresh_preview {
            self.pane_ui_dirty |= Pane::Main.flag();
        }
        if dragging_preview {
            self.pane_ui_dirty |= editor_pane.flag();
        }
        match outcome {
            Ok(Intent::Revert | Intent::Save) => {
                let result = if matches!(outcome, Ok(Intent::Revert)) {
                    self.reverted_source()
                        .map(|clean| self.apply_reverted_source(clean))
                } else {
                    self.finish_studio()
                };
                if let Err(error) = result {
                    self.studio.as_mut().unwrap().status = error.to_string();
                }
            }
            Ok(Intent::ShowSource) => self.set_page(Page::Source),
            Ok(Intent::Copy(text)) => {
                let result = self.request(ActionKind::WriteClipboard, text.into_bytes());
                let studio = self.studio.as_mut().unwrap();
                studio.status = if result.is_some() {
                    self.settings
                        .language
                        .text("Clipboard copy requested", "クリップボードへコピーします")
                } else {
                    &self.status
                }
                .to_owned();
            }
            Ok(Intent::ReadClipboard(paste)) => {
                if let Some(id) = self.request(ActionKind::ReadClipboard, Vec::new()) {
                    let studio = self.studio.as_mut().unwrap();
                    studio.pending_clipboard = Some((id, paste, studio.session.revision()));
                }
            }
            Err(error) => {
                studio.status = error.to_string();
                self.ui_dirty = true;
            }
            Ok(Intent::None) => {}
        }
        self.update_source_focus();
    }

    pub(crate) fn advance_source_preview(&mut self, dt: f32) {
        if self.page.uses_studio()
            && let Some(studio) = &mut self.studio
        {
            let changed = studio.session.advance_preview(f64::from(dt), self.swing);
            studio.refresh_preview |= changed && studio.display_mode() != DisplayMode::Material;
        }
    }

    pub(crate) fn step_source_preview(&mut self) {
        let surface =
            self.preview_surface(self.layout(Pane::Main).slot(SlotId::SourcePreviewContent));
        if self.page.uses_studio()
            && let Some(studio) = &mut self.studio
            && (std::mem::take(&mut studio.refresh_preview) || self.scene_dirty)
        {
            let previous_error = studio.preview.frame_error.take();
            studio.preview.rebuild(
                &studio.session,
                surface,
                studio.isolate_step,
                self.preview_hand,
                &self.axial_drag,
            );
            self.ui_dirty |= previous_error != studio.preview.frame_error;
            self.scene_dirty = true;
        }
    }

    fn source_for_save(&self) -> Result<(String, Arc<Work>)> {
        let studio = self.studio.as_ref().ok_or("No source loaded")?;
        self.source_for_save_as(studio, studio.file.text.trim())
    }

    fn source_for_save_as(&self, studio: &Studio, id: &str) -> Result<(String, Arc<Work>)> {
        if studio.is_saving() {
            return Err("Wait for the source save to complete".into());
        }
        if !source_filename(id) {
            return Err("Set a valid .scriptsaber filename in the filename field.".into());
        }
        let id = self
            .catalog
            .entries
            .iter()
            .find(|entry| entry.id.eq_ignore_ascii_case(id))
            .map_or(id, |entry| entry.id.as_str())
            .to_owned();
        if self
            .catalog
            .index(&id)
            .is_some_and(|index| self.catalog.entries[index].builtin || id != studio.origin)
        {
            return Err(
                "That file already exists. Choose another filename in the filename field.".into(),
            );
        }
        let work = Work::read(studio.session.current().as_bytes())?;
        self.actions
            .reserve(1)
            .map_err(|_| "Could not queue the source save.")?;
        Ok((id, work))
    }

    fn finish_studio(&mut self) -> Result<()> {
        let (id, work) = self.source_for_save()?;
        self.queue_source_save(id, work)
    }

    fn queue_source_save(&mut self, id: String, work: Arc<Work>) -> Result<()> {
        let action = self
            .save_source(&id, &work.source)
            .map_err(|_| "Could not queue the source save.")?;
        let studio = self.studio.as_mut().unwrap();
        studio.pending_clipboard = None;
        studio.pending_save = Some((action, id, work));
        studio.status = self.settings.language.text("Saving…", "保存中…").to_owned();
        Ok(())
    }

    fn commit_studio(&mut self, id: String, work: Arc<Work>) -> Result<()> {
        let mut studio = self.studio.take().expect("source save has a workspace");
        let mut settings = self.settings.clone();
        settings.selected.clone_from(&id);
        if let Err(error) = self.commit_settings(settings, Some(work.clone()), true) {
            self.studio = Some(studio);
            return Err(format!("Could not apply saved work ({error:?}): {}", self.status).into());
        }
        if let Some(index) = self.catalog.index(&id) {
            self.catalog.entries[index].describe(&work);
        } else {
            self.catalog.entries.push(Entry::external(&id, &work));
        }
        self.catalog.sources.insert(id.clone(), work);
        self.pending_sources.retain(|_, pending| pending != &id);
        self.drafts.remove(&studio.origin);
        self.drafts.remove(&id);
        studio.saved = Draft {
            source: studio.session.current_source(),
            file: id.clone(),
        };
        studio.session.mark_saved(studio.saved.source.clone());
        studio.file.replace(id.clone());
        studio
            .session
            .rename_document(&id)
            .expect("validated source filename");
        studio.origin = id;
        studio.status = self
            .settings
            .language
            .text("Saved and applied", "保存して適用しました")
            .into();
        self.studio = Some(studio);
        self.message("Source saved and applied", "作品を保存して適用しました");
        Ok(())
    }

    pub(crate) fn export_session(&mut self) {
        let outcome = (|| {
            if self.studio.is_none() {
                let studio = self.current_studio()?;
                self.attach_studio(studio);
            }
            self.studio.as_ref().unwrap().session.snapshot()
        })();
        match outcome {
            Ok(snapshot) => {
                self.request(ActionKind::WriteClipboard, snapshot.into_bytes());
            }
            Err(error) => self.set_status(&error.to_string()),
        }
    }

    pub(crate) fn complete_session_import(
        &mut self,
        id: u32,
        result: IoResult,
        bytes: &[u8],
    ) -> bool {
        if self.pending_session_import != Some(id) {
            return false;
        }
        self.pending_session_import = None;
        let outcome = (|| -> Result<()> {
            match result {
                IoResult::Success => {}
                IoResult::Canceled => return Err("Session import canceled".into()),
                IoResult::Failed => {
                    return Err("Could not read the session TOML from the clipboard".into());
                }
            }
            if self.host.uses_world_preview() || self.source_is_saving() {
                return Err(
                    "Cannot import a session while saving or outside the desktop or web workspace"
                        .into(),
                );
            }
            let mut session = Session::restore(std::str::from_utf8(bytes)?)?;
            let mut view = *session.view_settings();
            view.left.visible = true;
            view.right.visible = true;
            session.set_view_settings(view)?;
            let file = session.name().to_owned();
            let saved = session.saved_source();
            let origin = self
                .studio
                .as_ref()
                .filter(|studio| studio.saved.file == file && studio.saved.source == saved)
                .map_or_else(String::new, |studio| studio.origin.clone());
            let mut studio = Studio::new(origin, file, saved, None)?;
            studio.session = session;
            studio.source = SourceEditor::default();
            studio.update_analysis(false);
            self.swing = view.swing;
            if let Some(bpm) = self.swing.bpm() {
                self.remember_swing_bpm(bpm);
            }
            self.install_studio(studio);
            self.message("Session imported", "セッションを読み込みました");
            Ok(())
        })();
        if let Err(error) = outcome {
            self.set_status(&error.to_string());
        }
        true
    }

    pub(crate) fn complete_studio_io(
        &mut self,
        id: u32,
        kind: ActionKind,
        result: IoResult,
        bytes: &[u8],
    ) -> std::result::Result<bool, AppError> {
        let workspace = self.layout(self.catalog_pane());
        let Some(studio) = &mut self.studio else {
            return Ok(false);
        };
        let error = |bytes: &[u8]| {
            std::str::from_utf8(bytes)
                .ok()
                .filter(|text| !text.is_empty())
                .unwrap_or("I/O canceled or failed")
                .to_owned()
        };
        if studio
            .pending_save
            .as_ref()
            .is_some_and(|(action, _, _)| *action == id)
        {
            let (_, filename, work) = studio.pending_save.take().unwrap();
            let outcome = if result == IoResult::Success {
                self.commit_studio(filename, work)
            } else {
                Err(error(bytes).into())
            };
            if let Err(error) = outcome {
                self.studio.as_mut().unwrap().status = error.to_string();
            }
        } else if studio
            .pending_clipboard
            .is_some_and(|(action, _, _)| action == id)
        {
            let (_, paste, revision) = studio.pending_clipboard.take().unwrap();
            if revision == studio.session.revision() {
                let outcome = if result == IoResult::Success {
                    std::str::from_utf8(bytes)
                        .map_err(Box::<dyn std::error::Error>::from)
                        .and_then(|text| studio.paste(paste, text, &workspace, &self.atlas))
                } else {
                    Err(error(bytes).into())
                };
                if let Err(error) = outcome {
                    studio.status = error.to_string();
                }
                studio.update_analysis(false);
            }
        } else if kind == ActionKind::WriteClipboard {
            studio.status = if result == IoResult::Success {
                self.settings
                    .language
                    .text("Copied to clipboard", "クリップボードにコピーしました")
                    .to_owned()
            } else {
                error(bytes)
            };
        } else {
            return Ok(false);
        }
        self.update_source_focus();
        self.ui_dirty = true;
        Ok(true)
    }
}

fn source_filename(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    let root = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    extension.eq_ignore_ascii_case("scriptsaber")
        && !stem.is_empty()
        && !matches!(
            root.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !root
            .strip_prefix("COM")
            .or_else(|| root.strip_prefix("LPT"))
            .is_some_and(|digits| {
                matches!(
                    digits,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        && name.encode_utf16().count() <= 255
        && !name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
}

#[cfg(test)]
mod tests;
