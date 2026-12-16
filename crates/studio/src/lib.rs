//! Studio はソース編集、診断・補完、形状ステップと編集中のプレビューを管理する。
//!
//! ホストから保存済みソースと下書き、入力、ペインのレイアウト、プレビューの
//! 操作値を受け取る。入力から保存・破棄・クリップボード・画面遷移の意図を返し、
//! 読み取り用の表示・描画データとセッションのスナップショットを提供する。
//! 編集状態と下書きの内容はクレート内に保持する。
//!
//! AI コマンドの構文と応答は Studio が定義する。編集やプレビュー操作は JSON
//! 応答の受理後に反映する。カタログ、設定、I/O キューと実際の撮影はホストが扱う。
//! ホストは保存要求の枠を確保してから応答を渡す。Studio は保存完了まで入力を
//! 止め、ホストが保存を適用した時点で保存済みの基準を更新する。
//! クリップボードの読込結果は要求 ID、フォーカスと編集リビジョンで照合する。

use scriptsaber_abi::{Pane, PreviewScene};
use scriptsaber_authoring::{
    Result, Session, Swing, ViewSettings, catalog::Work, content::ContentPaint,
};
use scriptsaber_preview::{
    AxialDrag, HandSelection, PlacedPreview, PreviewMesh, PreviewSurface, PreviewTrail,
    SaberContent, viewer_pose,
};
pub mod ai;
mod command;
mod draw;
mod literal;
mod preview;
mod section;
mod source;
mod syntax;
mod texture;

use std::sync::Arc;

use scriptsaber_lang::{GeometryChange, GeometryStep};
use scriptsaber_model::{FrameEvaluationError, FrameHand};
use scriptsaber_ui::{
    Direction, Key,
    editor::{Editor, LABEL_LIMIT, TEXT_ROW, single_line},
    font::Atlas,
    painter::{Rect, TextTip},
};
use serde_json::{Value, json};

use scriptsaber_views::{DisplayMode, Layout, Page, SlotId, StudioAction, UiAction};

use preview::Preview;
use section::{Drag, Plane};
use source::SourceEditor;
use texture::TexturePreview;

fn display_mode_key(mode: DisplayMode) -> &'static str {
    match mode {
        DisplayMode::Preview => "preview",
        DisplayMode::Section => "section",
        DisplayMode::Texture => "texture",
        DisplayMode::Material => "material",
    }
}

fn mode_for_operation(operation: Option<&GeometryStep>) -> DisplayMode {
    match operation.map(|step| &step.change) {
        Some(GeometryChange::Section { .. }) => DisplayMode::Section,
        Some(GeometryChange::Texture(_)) => DisplayMode::Texture,
        Some(GeometryChange::Material) => DisplayMode::Material,
        _ => DisplayMode::Preview,
    }
}

fn has_mode_data(mode: DisplayMode, step: Option<&GeometryStep>, section: bool) -> bool {
    match mode {
        DisplayMode::Preview => true,
        DisplayMode::Section => section,
        DisplayMode::Texture => mode_for_operation(step) == DisplayMode::Texture,
        DisplayMode::Material => step.is_some_and(|step| step.material.is_some()),
    }
}

fn is_3d_mode(mode: DisplayMode) -> bool {
    matches!(mode, DisplayMode::Preview | DisplayMode::Material)
}

pub enum Input {
    Move([f32; 2]),
    Press([f32; 2]),
    Release([f32; 2]),
    Scroll { position: [f32; 2], delta_y: f32 },
    Key(Key),
    Select(Direction),
    Text(String),
    Preedit(String),
    FocusLost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paste {
    Source,
    File,
}

#[derive(PartialEq, Eq)]
pub struct PasteTarget {
    revision: u64,
    cursor: usize,
    anchor: Option<usize>,
    filename: String,
    file_caret: usize,
}

pub enum Intent {
    None,
    Revert,
    Save,
    ShowSource,
    Copy(String),
    ReadClipboard(Paste),
}

pub struct Draft {
    base: Arc<str>,
    source: Arc<str>,
    file: String,
}

struct Saved {
    source: Arc<str>,
    file: String,
}

#[derive(Clone, Copy, Default)]
struct Pointer {
    hover: Option<StudioAction>,
    pressed: Option<StudioAction>,
}

pub struct Studio {
    session: Session,
    origin: String,
    saved: Saved,
    base: Arc<str>,
    file: Editor,
    source: SourceEditor,
    value_mode: bool,
    literal: Option<literal::Editing>,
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
    pending_copy: Option<u32>,
    pending_clipboard: Option<(u32, Paste, PasteTarget)>,
    pending_save: Option<(u32, String, Arc<Work>)>,
}

impl Studio {
    pub fn new(
        origin: String,
        file: String,
        input: Arc<str>,
        base: Arc<str>,
        draft: Option<&Draft>,
    ) -> Result<Self> {
        let base = draft.map_or(base, |draft| draft.base.clone());
        let mut session = Session::new(&file, input.clone())?;
        session.set_base(base.clone());
        if let Some(draft) = draft {
            session.replace(draft.source.clone())?;
        }
        session.set_view_settings(ViewSettings {
            left: viewer_pose(FrameHand::Left),
            right: viewer_pose(FrameHand::Right),
            ..ViewSettings::default()
        })?;
        let (_, total, _) = session.selected_step();
        session.step_with(Some(total), |_| Ok(()))?;
        let filename = draft.map_or_else(|| file.clone(), |draft| draft.file.clone());
        Ok(Self::from_session(
            origin,
            session,
            base,
            Saved {
                source: input,
                file,
            },
            filename,
        ))
    }

    fn from_session(
        origin: String,
        session: Session,
        base: Arc<str>,
        saved: Saved,
        filename: String,
    ) -> Self {
        let mut editor = Editor::default();
        editor.replace(filename);
        let mut source = SourceEditor::default();
        source.update_analysis(&session, true, false);
        Self {
            session,
            origin,
            saved,
            base,
            file: editor,
            source,
            value_mode: false,
            literal: None,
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
            pending_copy: None,
            pending_clipboard: None,
            pending_save: None,
        }
    }

    pub fn dirty(&self) -> bool {
        self.session.current() != self.saved.source.as_ref() || self.file.text != self.saved.file
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn base_source(&self) -> &str {
        &self.base
    }

    pub fn filename(&self) -> &str {
        &self.file.text
    }

    pub fn draft(&self) -> Option<Draft> {
        self.dirty().then(|| Draft {
            base: self.base.clone(),
            source: self.session.current_source(),
            file: self.file.text.clone(),
        })
    }

    pub fn reverted(
        &self,
        source: Option<Arc<str>>,
        base: Option<Arc<str>>,
        status: &str,
    ) -> Result<Self> {
        let source = source.unwrap_or_else(|| self.saved.source.clone());
        let base = base.unwrap_or_else(|| self.base.clone());
        let mut clean = Self::new(
            self.origin.clone(),
            self.saved.file.clone(),
            source,
            base,
            None,
        )?;
        clean.status = status.to_owned();
        Ok(clean)
    }

    pub fn snapshot(&self) -> Result<String> {
        self.session.snapshot()
    }

    pub fn restore(snapshot: &str, previous: Option<&Self>) -> Result<(Self, Swing)> {
        let mut session = Session::restore(snapshot)?;
        let mut view = *session.view_settings();
        view.left.visible = true;
        view.right.visible = true;
        session.set_view_settings(view)?;
        let file = session.name().to_owned();
        let saved = session.saved_source();
        let base = session.base_source();
        let origin = previous
            .filter(|studio| {
                studio.saved.file == file && studio.saved.source == saved && studio.base == base
            })
            .map_or_else(String::new, |studio| studio.origin.clone());
        let studio = Self::from_session(
            origin,
            session,
            base,
            Saved {
                source: saved,
                file: file.clone(),
            },
            file,
        );
        Ok((studio, view.swing))
    }

    pub fn is_saving(&self) -> bool {
        self.pending_save.is_some()
    }

    pub fn save_work(&self) -> Result<Arc<Work>> {
        if self.is_editing() {
            return Err("Finish the active edit before saving".into());
        }
        Ok(Work::read(self.session.current().as_bytes())?)
    }

    pub fn rename_for_save(&mut self, filename: String) {
        self.file.replace(filename);
    }

    pub fn begin_save(&mut self, action: u32, id: String, work: Arc<Work>, status: &str) {
        self.pending_clipboard = None;
        self.pending_copy = None;
        self.pending_save = Some((action, id, work));
        self.status = status.to_owned();
    }

    pub fn take_save(&mut self, id: u32) -> Option<(String, Arc<Work>)> {
        self.pending_save
            .take_if(|(action, _, _)| *action == id)
            .map(|(_, filename, work)| (filename, work))
    }

    pub fn mark_saved(&mut self, id: String, status: &str) {
        self.saved = Saved {
            source: self.session.current_source(),
            file: id.clone(),
        };
        self.base = self.saved.source.clone();
        self.session.mark_saved(self.saved.source.clone());
        self.file.replace(id.clone());
        self.session
            .rename_document(&id)
            .expect("validated source filename");
        self.origin = id;
        self.status = status.to_owned();
    }

    pub fn begin_copy(&mut self, action: Option<u32>) {
        self.pending_copy = action;
    }

    pub fn take_copy(&mut self, action: u32) -> bool {
        self.pending_copy.take_if(|id| *id == action).is_some()
    }

    pub fn paste_target(&self) -> PasteTarget {
        PasteTarget {
            revision: self.session.revision(),
            cursor: self.session.cursor_byte(),
            anchor: self.source.anchor,
            filename: self.file.text.clone(),
            file_caret: self.file.caret,
        }
    }

    pub fn begin_paste(&mut self, id: u32, paste: Paste) {
        self.pending_clipboard = Some((id, paste, self.paste_target()));
    }

    pub fn complete_paste(
        &mut self,
        id: u32,
        text: Result<&str>,
        layout: &Layout,
        atlas: &Atlas,
    ) -> bool {
        let Some((_, paste, target)) = self
            .pending_clipboard
            .take_if(|(action, _, _)| *action == id)
        else {
            return false;
        };
        if target == self.paste_target()
            && self.file.preedit.is_empty()
            && self.source.composing.is_empty()
            && !self.is_editing()
            && !(paste == Paste::Source && self.value_mode)
        {
            if let Err(error) = text.and_then(|text| self.paste(paste, text, layout, atlas)) {
                self.status = error.to_string();
            }
            self.update_analysis(false);
        }
        true
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    pub fn has_focus(&self) -> bool {
        self.focus.is_some()
    }

    pub fn set_editor_focus(&mut self, focused: bool) {
        self.change_focus(focused.then_some(StudioAction::Source));
    }

    pub fn page_changed(&mut self, editor_focused: bool) {
        self.cancel_literal();
        self.cancel_pointer();
        self.pending_clipboard = None;
        self.set_editor_focus(editor_focused);
        self.update_analysis(false);
        self.invalidate_preview();
    }

    pub fn is_editing(&self) -> bool {
        self.session.is_editing()
    }
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn preview_needs_refresh(&self) -> bool {
        self.refresh_preview
    }

    pub fn advance_preview(&mut self, dt: f32, swing: Swing) {
        let changed = self.session.advance_preview(f64::from(dt), swing);
        self.refresh_preview |= changed && self.display_mode() != DisplayMode::Material;
    }

    pub fn rebuild_preview(
        &mut self,
        force: bool,
        surface: PreviewSurface,
        hand: HandSelection,
        axial_drag: &AxialDrag,
    ) -> Option<bool> {
        if !std::mem::take(&mut self.refresh_preview) && !force {
            return None;
        }
        let previous_error = self.preview.frame_error.take();
        self.preview
            .rebuild(&self.session, surface, self.isolate_step, hand, axial_drag);
        Some(previous_error != self.preview.frame_error)
    }

    pub fn preview_content(&self) -> &Arc<SaberContent> {
        &self.preview.content
    }

    /// Emitters for the displayed 3D evaluation, indexed by the preview content's frame program.
    pub fn preview_particles(
        &self,
    ) -> Option<&Arc<[scriptsaber_model::ParticleEmitterDefinition]>> {
        let particles = &self.session.preview_geometry().particles;
        (self.preview.display_mode(&self.session) == DisplayMode::Preview && !particles.is_empty())
            .then_some(particles)
    }

    pub fn preview_events(
        &self,
    ) -> impl DoubleEndedIterator<Item = (f64, scriptsaber_model::FrameNotification)> {
        self.session.preview_events()
    }

    pub fn preview_time_s(&self) -> f64 {
        self.session.preview_time_s()
    }

    pub fn preview_paints(
        &self,
        content: &SaberContent,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> std::result::Result<Vec<ContentPaint>, FrameEvaluationError> {
        self.session
            .preview_paints(content.frame.as_ref(), &content.trails, hand, time, speed)
    }

    pub fn invalidate_preview(&mut self) {
        self.refresh_preview = true;
    }

    pub fn clear_preview_capture(&mut self) {
        if self.preview.view.framing().is_some() {
            self.preview.view = preview::PreviewView::Automatic;
            self.preview.highlight = true;
            self.invalidate_preview();
        }
    }

    pub fn standalone_name(&self) -> Option<&str> {
        self.origin.is_empty().then_some(&self.file.text)
    }

    pub fn status_text(&self) -> &str {
        &self.status
    }

    pub fn status(&self) -> Value {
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
            "valueMode":self.value_mode,
            "editing":self.is_editing(),
            "diagnostics": self.source.diagnostics.len(),
            "candidates": self.source.completion.as_ref().map_or(0, |list| list.candidates.len()),
            "stop": stop, "steps": count, "stale": stale,
            "displayMode": display_mode_key(self.display_mode()),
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

    pub fn placed_preview(&self) -> &PlacedPreview {
        &self.preview.placed
    }

    pub fn scene(&self) -> PreviewScene {
        self.preview.placed.scene
    }

    pub fn mesh(&self, index: u32) -> Option<&PreviewMesh> {
        self.preview.placed.meshes.get(index as usize)
    }

    fn display_mode(&self) -> DisplayMode {
        self.preview.display_mode(&self.session)
    }

    fn has_mode_data(&self, mode: DisplayMode) -> bool {
        has_mode_data(
            mode,
            self.session.selected_operation(),
            self.session.scene().section.is_some(),
        )
    }

    pub fn rotation_clip(&self, layout: &Layout, vr: bool) -> Rect {
        if self.display_mode() == DisplayMode::Preview || !vr && is_3d_mode(self.display_mode()) {
            layout.slot(SlotId::SourcePreviewContent)
        } else {
            Rect::default()
        }
    }

    pub fn blocks_preview_scroll(&self, layout: &Layout, point: [f32; 2]) -> bool {
        self.diagnostic_tip.keeps_hover(point)
            || [SlotId::CodeEditor, SlotId::DetailsPanel]
                .into_iter()
                .any(|slot| layout.slot(slot).contains(point))
    }

    pub fn trail(&self, index: u32) -> Option<&PreviewTrail> {
        self.preview.placed.trails.get(index as usize)
    }

    pub fn cancel_pointer(&mut self) {
        self.cancel_preview_pointer();
        self.cancel_detail_pointer();
        self.pointers = Default::default();
    }

    fn cancel_preview_pointer(&mut self) {
        if let Some(drag) = self.drag.take() {
            let _ = self.session.cancel_edit(drag.key);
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

    pub fn fit_viewport(&mut self, layout: &Layout, atlas: &Atlas, editor_pane: Pane) {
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
        let source_focused =
            self.focus == Some(StudioAction::Source) && !self.is_editing() && !self.value_mode;
        self.source
            .update_analysis(&self.session, source_focused, select_completion);
    }

    pub fn input(
        &mut self,
        input: Input,
        modifiers: scriptsaber_ui::Modifiers,
        layout: &Layout,
        atlas: &Atlas,
        editor_pane: Pane,
    ) -> Result<Intent> {
        let typed = matches!(&input, Input::Text(text) if !text.is_empty());
        let outcome = self.edit_input(input, modifiers, layout, atlas, editor_pane);
        if self.drag.is_none() || self.session.editor_revision() == self.session.revision() {
            self.update_analysis(typed && outcome.is_ok());
        }
        outcome
    }

    fn edit_input(
        &mut self,
        input: Input,
        modifiers: scriptsaber_ui::Modifiers,
        layout: &Layout,
        atlas: &Atlas,
        editor_pane: Pane,
    ) -> Result<Intent> {
        if self.pending_save.is_some() {
            return Ok(Intent::None);
        }
        if self.literal_input(&input, modifiers, layout, atlas, editor_pane)? {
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
                    let position = drag.position(point);
                    self.refresh_preview = true;
                    if matches!(input, Input::Release(_)) {
                        let drag = self.drag.take().unwrap();
                        let outcome = self.session.finish_drag(drag.key, position);
                        self.source.anchor = None;
                        self.source_changed(layout, atlas);
                        outcome?;
                    } else if let Some(position) = position {
                        self.session.preview_drag(&mut drag.key, position)?;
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
            Input::Select(_) => {}
        }
        Ok(Intent::None)
    }

    fn hit(&self, layout: &Layout, point: [f32; 2]) -> Option<StudioAction> {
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

    fn key(&mut self, key: Key, layout: &Layout, atlas: &Atlas) -> Result<Intent> {
        let had_diagnostic_focus = self.diagnostic_focus.take().is_some();
        self.diagnostic_tip.reset();
        if !self.file.preedit.is_empty() {
            if key == Key::Escape {
                self.file.preedit.clear();
            }
            return Ok(Intent::None);
        }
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

    fn history(&mut self, undo: bool, revision: u64, layout: &Layout, atlas: &Atlas) -> Result<()> {
        if undo {
            self.session.undo(revision)?;
        } else {
            self.session.redo(revision)?;
        }
        self.source.anchor = None;
        self.source_changed(layout, atlas);
        Ok(())
    }

    fn source_changed(&mut self, layout: &Layout, atlas: &Atlas) {
        self.preview.view = preview::PreviewView::Automatic;
        self.preview.highlight = false;
        self.refresh_preview = true;
        self.step_scroll_pending = false;
        self.diagnostic_focus = None;
        self.diagnostic_tip.reset();
        self.source
            .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
        self.status.clear();
    }

    fn reveal_range(&mut self, range: std::ops::Range<usize>, layout: &Layout, atlas: &Atlas) {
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
        layout: &Layout,
        atlas: &Atlas,
    ) -> Result<Intent> {
        use StudioAction::*;
        let revision = self.session.revision();
        let (stop, count, stale) = self.session.selected_step();
        match control {
            ValueMode => {
                self.value_mode = !self.value_mode;
                self.pending_clipboard = None;
                self.change_focus(Some(Source));
            }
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
                    self.preview.view = preview::PreviewView::Manual(mode);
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
        layout: &Layout,
        atlas: &Atlas,
        publish: impl FnOnce(usize) -> Result<()>,
    ) -> Result<()> {
        self.session
            .step_with(Some(stop), |geometry| publish(geometry.displayed_stop))?;
        self.step_changed(layout, atlas);
        Ok(())
    }

    fn step_changed(&mut self, layout: &Layout, atlas: &Atlas) {
        if !self.session.is_editing() {
            self.drag = None;
        }
        self.preview.view = preview::PreviewView::Automatic;
        self.preview.highlight = true;
        self.refresh_preview = true;
        self.step_scroll_pending = true;
        self.reveal_step(layout.slot(SlotId::CodeEditor), atlas);
        self.status.clear();
    }

    fn follow_section_line(&mut self, layout: &Layout, atlas: &Atlas) -> Result<()> {
        let (_, _, stale) = self.session.selected_step();
        if stale {
            return Ok(());
        }
        let (line, _, _) = source::line_at(self.session.current(), self.session.cursor_byte());
        if let Some(index) = self
            .session
            .steps()
            .operations()
            .iter()
            .rposition(|step| step.line == line + 1)
        {
            self.session.step_with(Some(index + 1), |_| Ok(()))?;
            self.preview.view = preview::PreviewView::Automatic;
            self.preview.highlight = true;
            self.refresh_preview = true;
            self.source
                .reveal(&self.session, layout.slot(SlotId::CodeEditor), atlas);
        }
        Ok(())
    }

    fn start_drag(&mut self, rect: Rect, point: [f32; 2]) -> Result<()> {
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
            key: result,
            plane,
            press: point,
            coordinates,
            moved: false,
        });
        Ok(())
    }

    fn paste(&mut self, kind: Paste, text: &str, layout: &Layout, atlas: &Atlas) -> Result<()> {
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

pub fn source_filename(name: &str) -> bool {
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

#[cfg(any(test, feature = "test-support"))]
mod tests;

#[cfg(feature = "test-support")]
#[doc(hidden)]
pub mod test_support {
    pub use crate::tests::host::{GUTTER, section_point, text_left};
}
