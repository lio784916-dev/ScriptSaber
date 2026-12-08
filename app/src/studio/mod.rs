mod command;
mod layout;
mod preview;
mod screen;
mod section;
mod source;
mod texture;

use std::sync::Arc;

use scriptsaber_core::{FrameEvent, MAX_SOURCE_BYTES};
use serde_json::{Value, json};

use crate::{
    ActionKind, App, AppError, Direction, FrameHand, FrameNotification, Input, IoResult, Key, Pane,
    PreviewMesh, PreviewScene, PreviewTrail, Viewport,
    authoring::{Result, Session},
    catalog::{Entry, Work},
    editor::{Editor, LABEL_LIMIT, TEXT_ROW, single_line},
    font::Atlas,
    scene::AxialDrag,
    ui::{Rect, TextTip},
};

use layout::{Control, Layout};
use preview::Preview;
use section::{Drag, Plane};
use source::SourceEditor;
use texture::TexturePreview;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Source,
    Preview,
    Share,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum DisplayMode {
    #[default]
    Preview,
    Section,
    Texture,
    Material,
}

impl DisplayMode {
    const ALL: [Self; 4] = [Self::Preview, Self::Section, Self::Texture, Self::Material];
    const MATERIAL_CAPTION_HEIGHT: f32 = 24.0;

    fn key(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Section => "section",
            Self::Texture => "texture",
            Self::Material => "material",
        }
    }

    fn for_step(session: &Session) -> Self {
        if session.step_texture().is_some() {
            Self::Texture
        } else if session.step_material().is_some() {
            Self::Material
        } else if session
            .scene()
            .section
            .as_ref()
            .is_some_and(|section| !section.handles.is_empty())
        {
            Self::Section
        } else {
            Self::Preview
        }
    }

    fn is_3d(self) -> bool {
        matches!(self, Self::Preview | Self::Material)
    }

    fn scene_clip(self, pane: Rect) -> Rect {
        if self == Self::Material {
            Rect::new(
                pane.left(),
                (pane.top() + Self::MATERIAL_CAPTION_HEIGHT).min(pane.bottom()),
                pane.right(),
                pane.bottom(),
            )
        } else {
            pane
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paste {
    Source,
    AiSource,
    AiCommands,
    Session,
    Field(Control),
}

enum Intent {
    None,
    Back,
    Revert,
    Save,
    Copy(String),
    ReadClipboard(Paste),
}

pub(crate) struct Draft {
    source: Arc<str>,
    file: String,
}

pub(crate) struct Studio {
    session: Session,
    origin: String,
    saved: Draft,
    file: Editor,
    request: Editor,
    source: SourceEditor,
    step_scroll_pending: bool,
    page: Page,
    display_mode: DisplayMode,
    hand: FrameHand,
    preview: Preview,
    texture: TexturePreview,
    axial_drag: AxialDrag,
    refresh_preview: bool,
    status: String,
    focus: Option<Control>,
    hover: Option<Control>,
    pressed: Option<Control>,
    last_source_point: [f32; 2],
    diagnostic_focus: Option<Control>,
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
            request: Editor::default(),
            source,
            step_scroll_pending: false,
            page: Page::Source,
            display_mode: DisplayMode::Preview,
            hand: FrameHand::Right,
            preview: Preview::default(),
            texture: TexturePreview::default(),
            axial_drag: AxialDrag::default(),
            refresh_preview: true,
            status: String::new(),
            focus: Some(Control::Source),
            hover: None,
            pressed: None,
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

    pub(crate) fn invalidate_preview(&mut self) {
        self.refresh_preview = true;
    }

    pub(crate) fn sub_page(&self) -> &'static str {
        if self.page == Page::Share {
            "share"
        } else {
            "edit"
        }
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
            "displayMode": self.display_mode.key(),
            "sectionPoints": section.as_ref().map_or(0, |section| section.points_m.len() + section.inner_points_m.len()),
            "sectionHandles": section.as_ref().map_or(0, |path| path.handles.len()),
            "combo": self.session.combo(),
            "swingPlayback": view.swing.json(),
            "previewTime": self.session.preview_time_s(),
            "previewMeshes": self.preview.meshes.len(),
            "previewTrails": self.preview.trails.len(),
            "frameError": self.preview.frame_error,
        })
    }

    pub(crate) fn scene(&self) -> PreviewScene {
        self.preview.scene
    }

    pub(crate) fn mesh(&self, index: u32) -> Option<&PreviewMesh> {
        self.preview.meshes.get(index as usize)
    }

    pub(crate) fn rotate_preview(&mut self, axis: f32, dt: f32) {
        if self.display_mode.is_3d() {
            self.refresh_preview |= self.axial_drag.axis(axis, dt);
        }
    }

    pub(crate) fn trail(&self, index: u32) -> Option<&PreviewTrail> {
        self.preview.trails.get(index as usize)
    }

    pub(crate) fn cancel_pointer(&mut self) {
        self.axial_drag.cancel();
        if let Some(drag) = self.drag.take() {
            let _ = self.session.cancel_edit(drag.id);
            self.refresh_preview = true;
        }
        self.pressed = None;
        self.hover = None;
        self.texture.pointer = None;
        self.diagnostic_focus = None;
        self.diagnostic_tip.reset();
    }

    pub(crate) fn fit_viewport(&mut self, view: Viewport, atlas: &Atlas) {
        self.cancel_pointer();
        self.refresh_preview = true;
        let layout = Layout::new(view, self.page);
        if layout.code.height() > 0.0 {
            self.source.scroll(&self.session, layout.code, 0.0, atlas);
            self.reveal_step(layout.code, atlas);
            self.source.detail_scroll = layout
                .detail_list
                .clamp(self.source.detail_scroll, self.detail_count());
        }
    }

    fn change_focus(&mut self, control: Option<Control>) {
        if self.focus != control {
            self.pending_clipboard = None;
            self.focus = control;
        }
        self.source.composing.clear();
        self.file.preedit.clear();
        self.request.preedit.clear();
    }

    fn update_analysis(&mut self, select_completion: bool) {
        let source_focused = self.focus == Some(Control::Source) && self.drag.is_none();
        self.source
            .update_analysis(&self.session, source_focused, select_completion);
    }

    fn input(&mut self, input: Input, view: Viewport, atlas: &Atlas) -> Result<Intent> {
        let layout = Layout::new(view, self.page);
        if self.pending_save.is_some() {
            return Ok(Intent::None);
        }
        match input {
            Input::Move(position) | Input::Press(position) | Input::Release(position) => {
                let point = [position[0] * view.width, position[1] * view.height];
                self.texture.pointer = layout.preview.contains(point).then_some(point);
                if self.display_mode.is_3d() {
                    let clip = self.display_mode.scene_clip(layout.preview);
                    self.refresh_preview |= self.axial_drag.pointer(&input, clip, point);
                }
                if matches!(input, Input::Move(_))
                    && self.pressed.is_none()
                    && self.drag.is_none()
                    && self.diagnostic_tip.keeps_hover(point)
                {
                    return Ok(Intent::None);
                }
                let control = self.hit(&layout, point);
                if self.hover != control {
                    self.hover = control;
                    self.diagnostic_tip.reset();
                }
                if matches!(input, Input::Press(_)) {
                    self.pressed = control;
                    self.diagnostic_focus = control.filter(|c| matches!(c, Control::Diagnostic(_)));
                    self.diagnostic_tip.reset();
                    if self.display_mode == DisplayMode::Section && layout.preview.contains(point) {
                        self.change_focus(None);
                        self.start_drag(layout.preview, point)?;
                    } else {
                        match control {
                            Some(Control::Source) => {
                                if self.focus != control {
                                    self.change_focus(control);
                                }
                                self.last_source_point = point;
                                self.source.focus_pointer(
                                    &mut self.session,
                                    layout.code,
                                    point,
                                    false,
                                    atlas,
                                );
                            }
                            Some(field @ (Control::File | Control::Request)) => {
                                let rect = layout
                                    .controls
                                    .iter()
                                    .find(|(which, _)| *which == field)
                                    .unwrap()
                                    .1;
                                let focused = self.focus == control;
                                self.field(field)
                                    .focus_pointer(rect, point[0], focused, atlas);
                                self.change_focus(control);
                            }
                            _ => {}
                        }
                    }
                } else if self.pressed == Some(Control::Source)
                    && point != self.last_source_point
                    && !layout.shortcuts.contains(point)
                {
                    self.last_source_point = point;
                    self.source
                        .focus_pointer(&mut self.session, layout.code, point, true, atlas);
                }
                if let Some(drag) = &mut self.drag {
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
                        self.source_changed(view, atlas);
                        outcome?;
                    } else {
                        outcome?;
                    }
                    return Ok(Intent::None);
                }
                if matches!(input, Input::Release(_))
                    && let Some(control) = self
                        .pressed
                        .take()
                        .filter(|pressed| Some(*pressed) == control)
                {
                    return self.activate(control, view, atlas);
                }
            }
            Input::Scroll { position, delta_y } => {
                let point = [position[0] * view.width, position[1] * view.height];
                if self.diagnostic_tip.scroll(point, delta_y) {
                    return Ok(Intent::None);
                }
                if layout.code.contains(point) {
                    self.source
                        .scroll(&self.session, layout.code, delta_y, atlas);
                } else if layout.details.contains(point) {
                    self.source.detail_scroll = layout
                        .detail_list
                        .clamp(self.source.detail_scroll + delta_y, self.detail_count());
                }
                self.hover = self.hit(&layout, point);
                self.diagnostic_tip.reset();
            }
            Input::FocusLost => {
                self.change_focus(None);
                self.cancel_pointer();
            }
            Input::Text(text) => match self.focus {
                Some(Control::Source) => {
                    self.source.insert(&mut self.session, text)?;
                    self.source_changed(view, atlas);
                }
                Some(field @ (Control::File | Control::Request)) => self.field(field).insert(&text),
                _ => {}
            },
            Input::Preedit(text) => match self.focus {
                Some(Control::Source) => {
                    self.diagnostic_focus = None;
                    self.source.composing = single_line(&text, LABEL_LIMIT * 4);
                    self.source.reveal(&self.session, layout.code, atlas);
                }
                Some(field @ (Control::File | Control::Request)) => {
                    self.field(field).preedit = single_line(&text, LABEL_LIMIT);
                }
                _ => {}
            },
            Input::Key(key) => return self.key(key, view, atlas),
            Input::Select(direction)
                if self.focus == Some(Control::Source) && self.source.composing.is_empty() =>
            {
                self.diagnostic_focus = None;
                self.source
                    .navigate(&mut self.session, direction, true, layout.code, atlas);
                self.source.reveal(&self.session, layout.code, atlas);
            }
            Input::Select(_) | Input::RotationAxis { .. } => {}
        }
        Ok(Intent::None)
    }

    fn field(&mut self, field: Control) -> &mut Editor {
        if field == Control::File {
            &mut self.file
        } else {
            &mut self.request
        }
    }

    fn hit(&self, layout: &Layout, point: [f32; 2]) -> Option<Control> {
        crate::layout::hit_control(&layout.controls, point).or_else(|| {
            self.detail_rows(layout).find_map(|(control, rect)| {
                rect.intersect(layout.detail_list.rect)
                    .contains(point)
                    .then_some(control)
            })
        })
    }

    fn detail_count(&self) -> usize {
        match &self.source.completion {
            Some(completion) => completion.candidates.len(),
            None => self.source.diagnostics.len(),
        }
    }

    fn detail_rows<'a>(
        &'a self,
        layout: &'a Layout,
    ) -> impl Iterator<Item = (Control, crate::ui::Rect)> + 'a {
        let list = &layout.detail_list;
        list.visible(self.source.detail_scroll, self.detail_count())
            .map(|index| {
                let control = if self.source.completion.is_some() {
                    Control::Candidate(index)
                } else {
                    Control::Diagnostic(index)
                };
                (control, list.row(index, self.source.detail_scroll))
            })
    }

    fn key(&mut self, key: Key, view: Viewport, atlas: &Atlas) -> Result<Intent> {
        let layout = Layout::new(view, self.page);
        let had_diagnostic_focus = self.diagnostic_focus.take().is_some();
        self.diagnostic_tip.reset();
        if !self.source.composing.is_empty() {
            if key == Key::Escape {
                self.source.composing.clear();
                self.source.reveal(&self.session, layout.code, atlas);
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
                self.hover = None;
            } else {
                self.change_focus(None);
            }
            return Ok(Intent::None);
        }
        if let Some(field @ (Control::File | Control::Request)) = self.focus {
            let editor = self.field(field);
            match key {
                Key::Home => editor.caret = 0,
                Key::End => editor.caret = editor.text.len(),
                Key::Left => editor.caret = editor.previous(),
                Key::Right => editor.caret = editor.next(),
                Key::Backspace => editor.backspace(),
                Key::Delete => editor.delete(),
                Key::Enter => self.change_focus(None),
                Key::Copy => return Ok(Intent::Copy(editor.text.clone())),
                Key::Paste => return Ok(Intent::ReadClipboard(Paste::Field(field))),
                _ => {}
            }
            return Ok(Intent::None);
        }
        if self.focus != Some(Control::Source) {
            return Ok(Intent::None);
        }
        let revision = self.session.revision();
        match key {
            Key::Backspace | Key::Delete => {
                self.source.delete(&mut self.session, key)?;
                self.source_changed(view, atlas);
            }
            Key::Undo | Key::Redo => self.history(key == Key::Undo, revision, view, atlas)?,
            Key::Copy | Key::Cut => {
                let range = self.source.range(&self.session);
                if !range.is_empty() {
                    let text = self.session.current()[range.clone()].to_owned();
                    if key == Key::Cut {
                        self.source
                            .replace(&mut self.session, range, String::new())?;
                        self.source_changed(view, atlas);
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
                self.source.detail_scroll = layout.detail_list.reveal(
                    self.source.candidate,
                    self.source.detail_scroll,
                    self.detail_count(),
                );
            }
            Key::Enter | Key::Tab if self.source.keyboard_completion => {
                self.source
                    .accept(&mut self.session, self.source.candidate)?;
                self.source_changed(view, atlas);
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
                self.source_changed(view, atlas);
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
                self.source
                    .navigate(&mut self.session, direction, false, layout.code, atlas);
            }
        }
        self.source.reveal(&self.session, layout.code, atlas);
        Ok(Intent::None)
    }

    fn history(&mut self, undo: bool, revision: u64, view: Viewport, atlas: &Atlas) -> Result<()> {
        if undo {
            self.session.undo(revision)?;
        } else {
            self.session.redo(revision)?;
        }
        self.source.anchor = None;
        self.source_changed(view, atlas);
        Ok(())
    }

    fn source_changed(&mut self, view: Viewport, atlas: &Atlas) {
        self.refresh_preview = true;
        self.step_scroll_pending = false;
        self.diagnostic_focus = None;
        self.diagnostic_tip.reset();
        self.source
            .reveal(&self.session, Layout::new(view, self.page).code, atlas);
        self.status.clear();
    }

    fn reveal_range(&mut self, range: std::ops::Range<usize>, view: Viewport, atlas: &Atlas) {
        self.step_scroll_pending = false;
        self.page = Page::Source;
        self.change_focus(Some(Control::Source));
        self.source.select(&mut self.session, range.start, false);
        self.source.select(&mut self.session, range.end, true);
        self.source
            .reveal(&self.session, Layout::new(view, self.page).code, atlas);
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

    fn activate(&mut self, control: Control, view: Viewport, atlas: &Atlas) -> Result<Intent> {
        use Control::*;
        let revision = self.session.revision();
        let (stop, count, stale) = self.session.selected_step();
        match control {
            Page(page) => {
                self.axial_drag.cancel();
                self.texture.pointer = None;
                self.page = page;
                self.change_focus((page == self::Page::Source).then_some(Source));
                self.reveal_step(Layout::new(view, page).code, atlas);
                self.refresh_preview = true;
            }
            Back => return Ok(Intent::Back),
            Revert => return Ok(Intent::Revert),
            Save => return Ok(Intent::Save),
            Undo => self.history(true, revision, view, atlas)?,
            Redo => self.history(false, revision, view, atlas)?,
            Candidate(index) => {
                self.source.accept(&mut self.session, index)?;
                self.change_focus(Some(Source));
                self.source_changed(view, atlas);
            }
            Diagnostic(index) => {
                let range = self.source.diagnostics[index].range.clone();
                self.reveal_range(range, view, atlas);
            }
            StepStart | StepBack | StepNext | StepEnd => {
                let next = match control {
                    StepStart => 0,
                    StepBack => stop.saturating_sub(1),
                    StepNext => (stop + 1).min(count),
                    _ => count,
                };
                self.select_step(next, view, atlas, |_| Ok(()))?;
            }
            StepSource if !stale => {
                if let Some(operation) = self.session.selected_operation() {
                    self.reveal_range(operation.call_span.clone(), view, atlas);
                }
            }
            Display(mode) => self.set_display_mode(mode),
            Tempo(change) => {
                let mut settings = *self.session.view_settings();
                settings.swing.change_tempo(change);
                self.session.set_view_settings(settings)?;
                self.refresh_preview = true;
            }
            Hand(hand) => self.hand = hand,
            Event(index) => {
                let event = match index {
                    4 => FrameNotification::FullCombo,
                    5 => FrameNotification::Combo(self.session.combo().saturating_add(1)),
                    _ => FrameNotification::Cut {
                        hand: self.hand,
                        kind: FrameEvent::KINDS[index],
                    },
                };
                self.session.shoot(event)?;
                self.refresh_preview = true;
            }
            ResetEvents => {
                self.session.clear_events();
                self.refresh_preview = true;
            }
            CopyPrompt | CopyCommandPrompt => {
                return Ok(Intent::Copy(
                    self.session
                        .ai_prompt(&self.request.text, control == CopyCommandPrompt)?,
                ));
            }
            CopySession => return Ok(Intent::Copy(self.session.snapshot()?)),
            PasteSource => return Ok(Intent::ReadClipboard(Paste::AiSource)),
            PasteCommands => return Ok(Intent::ReadClipboard(Paste::AiCommands)),
            ImportSession => return Ok(Intent::ReadClipboard(Paste::Session)),
            Source | File | Request | StepSource => {}
        }
        Ok(Intent::None)
    }

    fn select_step(
        &mut self,
        stop: usize,
        view: Viewport,
        atlas: &Atlas,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<()> {
        self.session.step(Some(stop), publish)?;
        self.set_display_mode(DisplayMode::for_step(&self.session));
        self.step_scroll_pending = true;
        self.reveal_step(Layout::new(view, self.page).code, atlas);
        self.status.clear();
        Ok(())
    }

    fn set_display_mode(&mut self, mode: DisplayMode) {
        self.axial_drag.cancel();
        self.display_mode = mode;
        self.refresh_preview = true;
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

    fn paste(&mut self, kind: Paste, text: &str, view: Viewport, atlas: &Atlas) -> Result<()> {
        match kind {
            Paste::Source => self.source.insert(&mut self.session, text.to_owned())?,
            Paste::Field(field) => {
                self.field(field).insert(text);
                return Ok(());
            }
            Paste::AiSource | Paste::AiCommands => {
                let result = if kind == Paste::AiSource {
                    self.session.paste_source(self.session.revision(), text)
                } else {
                    self.session.paste_command_reply(text)
                };
                self.source.anchor = None;
                self.show_source(view, atlas);
                result?;
            }
            Paste::Session => {
                self.session = Session::restore(text)?;
                self.axial_drag = AxialDrag::default();
                self.source = SourceEditor::default();
                self.set_display_mode(DisplayMode::for_step(&self.session));
                self.show_source(view, atlas);
            }
        }
        self.source_changed(view, atlas);
        Ok(())
    }

    fn show_source(&mut self, view: Viewport, atlas: &Atlas) {
        self.page = Page::Source;
        self.change_focus(Some(Control::Source));
        self.source_changed(view, atlas);
    }
}

impl App {
    pub(crate) fn open_studio(&mut self) {
        if self.studio.is_some() {
            return;
        }
        let id = self.settings.selected.clone();
        if self.parent.is_none() && self.pending_sources.values().any(|pending| pending == &id) {
            self.message(
                "Wait for the work to load",
                "作品の読み込み完了を待ってください",
            );
            return;
        }
        let (entry, source) = self.studio_saved_source(&id);
        let Some(source) = source else {
            self.message("The work could not be opened", "作品を開けませんでした");
            return;
        };
        let name = entry.map_or("saber.scriptsaber", |entry| entry.name.as_str());
        let name = if entry.is_some_and(|entry| !entry.builtin) {
            id.clone()
        } else {
            self.studio_copy_name(name)
        };
        let draft = self.drafts.get(&id);
        match Studio::new(id, name, source, draft) {
            Ok(studio) => self.install_studio(studio),
            Err(error) => self.set_status(&error.to_string()),
        }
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
        self.close_studio();
        self.studio = Some(studio);
        self.text_focused = true;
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

    pub(crate) fn close_studio(&mut self) {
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
            self.axial_drag = AxialDrag::default();
            self.clear_pointer();
            self.text_focused = false;
            self.ui_dirty = true;
            self.scene_dirty = true;
        }
    }

    fn revert_studio(&mut self) -> Result<()> {
        let studio = self.studio.as_ref().expect("Studio revert has a Studio");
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
        let origin = clean.origin.clone();
        self.install_studio(clean);
        self.drafts.remove(&origin);
        Ok(())
    }

    pub(crate) fn remember_invalid(&mut self, index: usize, bytes: &[u8]) {
        self.catalog.entries[index].invalid = if bytes.len() <= MAX_SOURCE_BYTES {
            std::str::from_utf8(bytes).ok().map(Arc::from)
        } else {
            None
        };
    }

    pub(crate) fn studio_input(&mut self, input: Input) {
        let studio = self.studio.as_mut().expect("Studio input has a Studio");
        self.ui_dirty = true;
        let typed = matches!(&input, Input::Text(text) if !text.is_empty());
        let caret = studio.session.editor_cursor();
        let outcome = studio.input(input, self.views[Pane::Main as usize], &self.atlas);
        studio.refresh_preview |=
            studio.display_mode == DisplayMode::Material && caret != studio.session.editor_cursor();
        studio.update_analysis(typed && outcome.is_ok());
        match outcome {
            Ok(Intent::Back) => self.close_studio(),
            Ok(Intent::Revert | Intent::Save) => {
                let result = if matches!(outcome, Ok(Intent::Revert)) {
                    self.revert_studio()
                } else {
                    self.finish_studio()
                };
                if let Err(error) = result {
                    self.studio.as_mut().unwrap().status = error.to_string();
                }
            }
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
            Err(error) => studio.status = error.to_string(),
            Ok(Intent::None) => {}
        }
        self.text_focused = self
            .studio
            .as_ref()
            .is_some_and(|studio| studio.focus.is_some());
    }

    pub(crate) fn advance_studio_preview(&mut self, dt: f32) {
        if dt > 0.0
            && let Some(studio) = &mut self.studio
        {
            let changed = studio.session.advance_preview(f64::from(dt));
            studio.refresh_preview |= changed && studio.display_mode != DisplayMode::Material;
        }
    }

    pub(crate) fn step_studio(&mut self) {
        if let Some(studio) = &mut self.studio
            && std::mem::take(&mut studio.refresh_preview)
        {
            // Clock ticks only change the 3D scene unless the error banner changes.
            let previous_error = studio.preview.frame_error.take();
            let clip = studio
                .display_mode
                .scene_clip(Layout::new(self.views[Pane::Main as usize], studio.page).preview);
            studio.preview.rebuild(
                &studio.session,
                clip,
                studio.display_mode,
                &studio.axial_drag,
                self.preview_player_colors,
            );
            self.ui_dirty |= previous_error != studio.preview.frame_error;
            self.scene_dirty = true;
        }
    }

    fn finish_studio(&mut self) -> Result<()> {
        let studio = self.studio.as_ref().expect("Studio finish has a Studio");
        let id = studio.file.text.trim();
        if !source_filename(id) {
            return Err("Set a valid .scriptsaber filename in Share.".into());
        }
        let id = self
            .catalog
            .entries
            .iter()
            .find(|entry| entry.id.eq_ignore_ascii_case(id))
            .map_or(id, |entry| entry.id.as_str())
            .to_owned();
        if self.catalog.index(&id).is_some() && id != studio.origin {
            return Err("That file already exists. Choose another filename in Share.".into());
        }
        let work = Work::read(studio.session.current().as_bytes())?;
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
        let origin = self
            .studio
            .as_ref()
            .expect("Studio commit has a Studio")
            .origin
            .clone();
        let mut settings = self.settings.clone();
        settings.selected.clone_from(&id);
        if let Err(error) = self.commit_settings(settings, Some(work.clone()), true) {
            return Err(format!("Could not apply Studio work ({error:?}): {}", self.status).into());
        }
        if let Some(index) = self.catalog.index(&id) {
            self.catalog.entries[index].describe(&work);
        } else {
            self.catalog.entries.push(Entry::external(&id, &work));
        }
        self.catalog.sources.insert(id.clone(), work);
        self.pending_sources.retain(|_, pending| pending != &id);
        self.close_studio();
        self.drafts.remove(&origin);
        self.drafts.remove(&id);
        self.message("Source saved and applied", "作品を保存して適用しました");
        Ok(())
    }

    pub(crate) fn complete_studio_io(
        &mut self,
        id: u32,
        kind: ActionKind,
        result: IoResult,
        bytes: &[u8],
    ) -> std::result::Result<bool, AppError> {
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
                        .map_err(Into::into)
                        .and_then(|text| {
                            studio.paste(paste, text, self.views[Pane::Main as usize], &self.atlas)
                        })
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
        self.text_focused = self
            .studio
            .as_ref()
            .is_some_and(|studio| studio.focus.is_some());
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
        && !matches!(root.as_str(), "CON" | "PRN" | "AUX" | "NUL")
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
