mod actions;
pub mod authoring;
mod catalog;
mod editor;
mod font;
mod layout;
mod render_data;
mod runtime;
mod scene;
mod screen;
mod settings;
mod studio;
mod ui;

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use actions::Actions;
use authoring::Swing;
use catalog::{Catalog, STOCK, Work};
use editor::{Editor, LABEL_LIMIT, single_line};
use font::Atlas;
use layout::{Control, Layout, Page};
use runtime::{Assembly, VIEWER_PLAYER_COLOR, ViewerPreview};
use scene::{AxialDrag, PreviewFit};
use screen::{Adjustment, Widget};
use settings::{Adjustments, Language, Settings};

pub use actions::{Action, ActionKind, IoResult};
pub use font::{ATLAS_SIZE, AtlasPage};
pub use layout::Viewport;
pub use render_data::{
    ColorStop, EvaluatedPaint, MaterialInfo, PaintInfo, SaberInfo, TrailColorSample, TrailInfo,
};
pub use runtime::{TrailFrame, TrailProjection, TrailSection};
pub use scene::{
    MeshInfo, MeshVertex, PreviewMesh, PreviewScene, PreviewTrail, PreviewTrailInfo,
    PreviewTrailVertex,
};
pub use scriptsaber_core::{
    FrameContext, FrameEvent, FrameHand, FrameNotification, MAX_SOURCE_BYTES,
};
pub use ui::{NO_ATLAS_PAGE, UI_SDF, UI_SOLID, UiDrawBatch, UiMesh, UiVertex};

const IO_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppError {
    InvalidSource,
    InvalidState,
    InvalidArgument,
    Internal,
    NotFound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Enter,
    Escape,
    Copy,
    Paste,
    Up,
    Down,
    SelectAll,
    Undo,
    Redo,
    Complete,
    Tab,
    Cut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

pub enum Input {
    Move([f32; 2]),
    Press([f32; 2]),
    Release([f32; 2]),
    Scroll { position: [f32; 2], delta_y: f32 },
    RotationAxis { position: [f32; 2], axis: f32 },
    Key(Key),
    Select(Direction),
    Text(String),
    Preedit(String),
    FocusLost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub ui_changed: bool,
    pub scene_changed: bool,
    pub mesh_generation: u32,
    pub atlas_generation: u32,
    pub scene_generation: u32,
    pub atlas_pages: u32,
    pub pending_actions: u32,
    pub text_focused: bool,
}

#[derive(Clone, Copy)]
pub enum HostKind {
    Vr,
    Desktop,
    Web,
}

pub struct App {
    view: Viewport,
    host: HostKind,
    inputs: VecDeque<Input>,
    actions: Actions,
    catalog: Catalog,
    settings: Settings,
    works: [Option<Arc<Work>>; 3],
    pending_sources: HashMap<u32, String>,
    pending_paste: Option<u32>,
    target: u8,
    page: Page,
    swing: Swing,
    axial_drag: AxialDrag,
    preview_fit: PreviewFit,
    preview_player_color: [u8; 3],
    preview: ViewerPreview,
    scroll: [f32; 3],
    hover: Option<Control>,
    captured: Option<Control>,
    catalog_focus: Option<usize>,
    catalog_tip: ui::TextTip,
    text_focused: bool,
    editor: Editor,
    status: String,
    ui_dirty: bool,
    scene_dirty: bool,
    mesh_generation: u32,
    scene_generation: u32,
    atlas: Atlas,
    ui: UiMesh,
    assembly: Assembly,
    studio: Option<studio::Studio>,
}

impl App {
    pub fn new() -> Result<Self, AppError> {
        let catalog = Catalog::new()?;
        let settings = Settings::default();
        let works = std::array::from_fn(|_| catalog.work(1));
        let mut assembly = Assembly::default();
        assembly
            .rebuild(&works, &settings)
            .map_err(|(error, _)| error)?;
        let mut app = Self {
            view: Viewport::default(),
            host: HostKind::Desktop,
            inputs: VecDeque::new(),
            actions: Actions::default(),
            catalog,
            settings,
            works,
            pending_sources: HashMap::new(),
            pending_paste: None,
            target: 0,
            page: Page::default(),
            swing: Swing::default(),
            axial_drag: AxialDrag::default(),
            preview_fit: PreviewFit::default(),
            preview_player_color: VIEWER_PLAYER_COLOR,
            preview: ViewerPreview::default(),
            scroll: [0.0; 3],
            hover: None,
            captured: None,
            catalog_focus: None,
            catalog_tip: ui::TextTip::default(),
            text_focused: false,
            editor: Editor::default(),
            status: String::new(),
            ui_dirty: true,
            scene_dirty: true,
            mesh_generation: 0,
            scene_generation: 0,
            atlas: Atlas::new().ok_or(AppError::Internal)?,
            ui: UiMesh::default(),
            assembly,
            studio: None,
        };
        app.refresh_viewer_preview();
        Ok(app)
    }

    pub fn set_host(&mut self, host: HostKind) {
        self.host = host;
        self.ui_dirty = true;
    }

    pub fn set_viewport(&mut self, view: Viewport) -> Result<(), AppError> {
        if ![view.width, view.height]
            .into_iter()
            .all(|v| (1.0..=16_384.0).contains(&v))
            || !(0.25..=8.0).contains(&view.dpi_scale)
        {
            return Err(AppError::InvalidArgument);
        }
        if self.view != view {
            self.view = view;
            self.axial_drag.cancel();
            self.hover = None;
            self.captured = None;
            self.catalog_focus = None;
            self.catalog_tip.reset();
            if let Some(studio) = &mut self.studio {
                studio.fit_viewport(view, &self.atlas);
            }
            self.ui_dirty = true;
            self.scene_dirty = true;
        }
        Ok(())
    }

    pub fn sync_catalog(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        self.catalog.sync(bytes)?;
        self.pending_sources
            .retain(|_, id| self.catalog.index(id).is_some());
        let works = self.known_works(&self.settings.parts);
        if self
            .works
            .iter()
            .zip(&works)
            .any(|(old, new)| old.is_some() != new.is_some())
        {
            self.commit_settings(self.settings.clone(), works)?;
        }
        self.request_missing()?;
        self.hover = None;
        self.captured = None;
        self.catalog_focus = None;
        self.catalog_tip.reset();
        self.ui_dirty = true;
        Ok(())
    }

    pub fn register_catalog_source(&mut self, id: &str, bytes: &[u8]) -> Result<(), AppError> {
        let index = self
            .catalog
            .index(id)
            .filter(|&index| !self.catalog.entries[index].builtin)
            .ok_or(AppError::NotFound)?;
        if self.catalog.drafts.contains_key(id) {
            return Ok(());
        }
        let work = Work::read(bytes).map_err(|_| {
            self.remember_invalid(index, bytes);
            AppError::InvalidSource
        })?;
        self.catalog.entries[index].describe(&work);
        self.ui_dirty = true;
        if self
            .settings
            .parts
            .iter()
            .enumerate()
            .any(|(slot, source)| {
                source == id
                    && self.works[slot]
                        .as_ref()
                        .is_none_or(|old| old.content_id != work.content_id)
            })
        {
            self.install_work(id, work)?;
        }
        Ok(())
    }

    pub fn catalog_json(&self) -> Result<Vec<u8>, AppError> {
        serde_json::to_vec(&self.catalog.entries).map_err(|_| AppError::Internal)
    }

    pub fn viewer_json(&self) -> Result<Vec<u8>, AppError> {
        let mut settings = self.settings.clone();
        settings.label.clone_from(&self.editor.text);
        serde_json::to_vec(&serde_json::json!({
            "settings": settings, "status": self.status,
            "partContentIds": std::array::from_fn::<_, 3, _>(|slot| self.works[slot].as_ref().map(|work| &work.content_id)),
            "target": self.target,
            "page": match self.page {
                Page::Sabers => "sabers",
                Page::Adjustments => "adjustments",
                Page::Events => "events",
            },
            "scroll": self.scroll[self.page as usize],
            "swingPlayback": self.swing.json(),
            "studio": self.studio.as_ref().map(studio::Studio::status),
        })).map_err(|_| AppError::Internal)
    }

    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        let mut settings: Settings = read_json(bytes)?;
        if !settings.valid() {
            return Err(AppError::InvalidArgument);
        }
        if (settings.parts[0] == STOCK) != (settings.parts[1] == STOCK) {
            return Err(AppError::InvalidArgument);
        }
        settings
            .adjustments
            .retain(|_, adjustment| *adjustment != Adjustments::default());
        let mut works = self.known_works(&settings.parts);
        for (slot, id) in settings.parts.iter().enumerate() {
            if self.catalog.drafts.contains_key(id) {
                works[slot] = None;
            }
        }
        self.commit_settings(settings, works)?;
        self.axial_drag = AxialDrag::default();
        self.close_studio();
        for (id, draft) in std::mem::take(&mut self.catalog.drafts) {
            if let Some(index) = self.catalog.index(&id)
                && self.catalog.entries[index].content_id == draft.content_id
            {
                self.catalog.entries[index].content_id.clear();
            }
        }
        self.editor.replace(self.settings.label.clone());
        self.request_missing()
    }

    pub fn select_source(&mut self, id: &str) -> Result<(), AppError> {
        self.select_part(0, id)
    }

    pub fn select_part(&mut self, target: u8, id: &str) -> Result<(), AppError> {
        if target > 3 {
            return Err(AppError::InvalidArgument);
        }
        let row = self.catalog.index(id).ok_or(AppError::NotFound)?;
        let mut settings = self.settings.clone();
        let body = target == 1 || target == 2;
        if target == 0 {
            settings.parts = std::array::from_fn(|_| id.to_owned());
        } else if body && (settings.parts[0] == STOCK || id == STOCK) {
            settings.parts[..2].fill(id.to_owned());
        } else {
            settings.parts[usize::from(target - 1)] = id.to_owned();
        }
        let works = self.known_works(&settings.parts);
        self.commit_settings(settings, works)?;
        self.target = target;
        self.scroll[Page::Adjustments as usize] = 0.0;
        if !self.catalog.entries[row].builtin
            && !self.catalog.drafts.contains_key(id)
            && !self.pending_sources.values().any(|pending| pending == id)
        {
            self.request_source(id)?;
        } else {
            self.set_status("");
        }
        self.request_missing()
    }

    fn known_works(&self, parts: &[String; 3]) -> [Option<Arc<Work>>; 3] {
        std::array::from_fn(|slot| {
            let id = &parts[slot];
            let index = self.catalog.index(id)?;
            self.catalog.work(index).or_else(|| {
                self.settings
                    .parts
                    .iter()
                    .zip(&self.works)
                    .find_map(|(old, work)| (old == id).then(|| work.clone()).flatten())
            })
        })
    }

    fn request_missing(&mut self) -> Result<(), AppError> {
        for slot in 0..self.settings.parts.len() {
            let id = self.settings.parts[slot].clone();
            if self.works[slot].is_none()
                && id != STOCK
                && self.catalog.index(&id).is_some()
                && !self.pending_sources.values().any(|pending| pending == &id)
            {
                self.request_source(&id)?;
            }
        }
        Ok(())
    }

    fn request_source(&mut self, id: &str) -> Result<(), AppError> {
        let action = self
            .actions
            .request(ActionKind::ReadSource, id.as_bytes().to_vec())?;
        self.pending_sources.insert(action, id.to_owned());
        self.message("Loading…", "読み込み中…");
        Ok(())
    }

    fn install_work(&mut self, id: &str, work: Arc<Work>) -> Result<(), AppError> {
        let works = std::array::from_fn(|slot| {
            if self.settings.parts[slot] == id {
                Some(work.clone())
            } else {
                self.works[slot].clone()
            }
        });
        self.commit_settings(self.settings.clone(), works)
    }

    fn commit_settings(
        &mut self,
        settings: Settings,
        works: [Option<Arc<Work>>; 3],
    ) -> Result<(), AppError> {
        if let Err((error, message)) = self.assembly.rebuild(&works, &settings) {
            self.set_status(&message);
            return Err(error);
        }
        if self.settings.parts != settings.parts {
            self.axial_drag = AxialDrag::default();
        }
        self.works = works;
        self.settings = settings;
        self.refresh_viewer_preview();
        self.ui_dirty = true;
        self.scene_dirty = true;
        Ok(())
    }

    pub fn save_source(&mut self, id: &str, bytes: &[u8]) -> Result<u32, AppError> {
        if !valid_catalog_id(id)
            || id.starts_with("builtin/")
            || bytes.len() > scriptsaber_core::MAX_SOURCE_BYTES
        {
            return Err(AppError::InvalidArgument);
        }
        let source = std::str::from_utf8(bytes).map_err(|_| AppError::InvalidArgument)?;
        let payload = serde_json::to_vec(&serde_json::json!({ "id": id, "source": source }))
            .map_err(|_| AppError::Internal)?;
        self.actions.request(ActionKind::SaveSource, payload)
    }

    pub fn push_input(&mut self, input: Input) -> Result<(), AppError> {
        let valid = match &input {
            Input::Move(point) | Input::Press(point) | Input::Release(point) => valid_point(point),
            Input::Scroll { position, delta_y } => valid_point(position) && delta_y.is_finite(),
            Input::RotationAxis { position, axis } => valid_point(position) && axis.is_finite(),
            Input::Text(text) | Input::Preedit(text) => {
                text.len() <= scriptsaber_core::MAX_SOURCE_BYTES
            }
            Input::Key(_) | Input::Select(_) | Input::FocusLost => true,
        };
        if !valid {
            return Err(AppError::InvalidArgument);
        }
        if self.inputs.len() >= 1024 {
            return Err(AppError::InvalidState);
        }
        self.inputs.push_back(input);
        Ok(())
    }

    fn layout(&self) -> Layout {
        Layout::new(self.view, self.page)
    }

    pub fn step(&mut self, dt: f32) -> Result<Step, AppError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(AppError::InvalidArgument);
        }
        self.advance_studio_preview(dt);
        if self.studio.is_none() && dt > 0.0 && self.swing.advance(f64::from(dt)) {
            self.scene_dirty = true;
        }
        let mut rotation_axis = None;
        while let Some(input) = self.inputs.pop_front() {
            if let Input::RotationAxis { position, axis } = input {
                rotation_axis = Some((position, axis));
                continue;
            }
            if matches!(input, Input::FocusLost) {
                rotation_axis = None;
            }
            if self.studio.is_some() {
                self.studio_input(input);
            } else {
                let layout = self.layout();
                self.handle_input(input, &layout);
            }
        }
        if let Some((position, axis)) = rotation_axis
            && position.iter().all(|value| (0.0..1.0).contains(value))
        {
            if let Some(studio) = &mut self.studio {
                studio.rotate_preview(axis, dt);
            } else {
                self.scene_dirty |= self.axial_drag.axis(axis, dt);
            }
        }
        self.step_studio();
        if self.studio.is_none() && self.scene_dirty {
            self.refresh_viewer_preview();
        }
        let ui_changed = std::mem::take(&mut self.ui_dirty);
        let scene_changed = std::mem::take(&mut self.scene_dirty);
        if ui_changed && self.studio.is_some() {
            self.render_studio();
            self.mesh_generation = self.mesh_generation.wrapping_add(1).max(1);
        } else if ui_changed {
            let layout = self.layout();
            let widgets = self.widgets();
            let count = self.row_count(widgets.len());
            let scroll = &mut self.scroll[self.page as usize];
            *scroll = layout.rows.clamp(*scroll, count);
            self.render(&layout, &widgets);
            self.mesh_generation = self.mesh_generation.wrapping_add(1).max(1);
        }
        if scene_changed {
            self.scene_generation = self.scene_generation.wrapping_add(1).max(1);
        }
        Ok(Step {
            ui_changed,
            scene_changed,
            mesh_generation: self.mesh_generation,
            atlas_generation: self.atlas.generation,
            scene_generation: self.scene_generation,
            atlas_pages: self.atlas.pages.len() as u32,
            pending_actions: self.actions.len() as u32,
            text_focused: self.text_focused,
        })
    }

    pub fn ui(&self) -> Result<&UiMesh, AppError> {
        (self.mesh_generation != 0)
            .then_some(&self.ui)
            .ok_or(AppError::InvalidState)
    }

    pub fn atlas_page(&self, index: u32) -> Option<&AtlasPage> {
        self.atlas.pages.get(index as usize)
    }

    pub fn preview_scene(&self) -> PreviewScene {
        if let Some(studio) = &self.studio {
            return studio.scene();
        }
        self.preview.scene
    }

    pub fn preview_mesh(&self, index: u32) -> Option<&PreviewMesh> {
        match &self.studio {
            Some(studio) => studio.mesh(index),
            None => self.preview.meshes.get(index as usize),
        }
    }

    pub fn preview_trail(&self, index: u32) -> Option<&PreviewTrail> {
        match &self.studio {
            Some(studio) => studio.trail(index),
            None => self.preview.trails.get(index as usize),
        }
    }

    pub fn set_preview_player_color(&mut self, color_srgb: [u8; 3]) {
        if self.preview_player_color != color_srgb {
            self.preview_player_color = color_srgb;
            self.scene_dirty = true;
        }
    }

    fn refresh_viewer_preview(&mut self) {
        let clip = self.layout().preview;
        let bounds = self.assembly.bounds[usize::from(matches!(self.swing, Swing::Playing(_)))];
        let mut scene = self.preview_fit.view(bounds, clip);
        scene.mesh_count = self.assembly.preview_meshes().len() as u32;
        scene.visible = u32::from(clip.width() > 0.0 && clip.height() > 0.0);
        self.assembly.build_preview(
            self.swing,
            &self.axial_drag,
            self.preview_player_color,
            scene,
            &mut self.preview,
        );
    }

    pub fn active_saber(&self, hand: FrameHand) -> SaberInfo {
        self.assembly.info(hand)
    }

    pub fn active_mesh(&self, hand: FrameHand, index: u32) -> Option<&PreviewMesh> {
        self.assembly.meshes(hand).get(index as usize)
    }

    pub fn active_trail(&self, index: u32) -> Option<TrailInfo> {
        self.assembly.trail(index)
    }

    pub fn active_trail_name(&self, index: u32) -> Option<&str> {
        self.assembly.trail_name(index)
    }

    pub fn trail_pose_count(&self, hand: FrameHand, index: u32) -> Option<u32> {
        self.assembly.trail_pose_count(hand, index)
    }

    pub fn notify(&mut self, time: f64, notification: FrameNotification) -> Result<(), AppError> {
        self.assembly.notify(time, notification)?;
        self.scene_dirty = true;
        Ok(())
    }

    pub fn reset_song(&mut self) -> Result<(), AppError> {
        self.assembly.reset_song()?;
        self.scene_dirty = true;
        Ok(())
    }

    pub fn reset_trails(&mut self) {
        self.assembly.reset_trails();
    }

    pub fn song_time(&self) -> f64 {
        self.assembly.song_time()
    }

    pub fn song_context(&self, hand: FrameHand, time: f64, speed: f32) -> Option<FrameContext> {
        self.assembly.song_context(hand, time, speed)
    }

    pub fn evaluate(
        &self,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Result<Vec<EvaluatedPaint>, AppError> {
        self.assembly.evaluate(hand, time, speed)
    }

    pub fn trail_geometry(
        &mut self,
        hand: FrameHand,
        index: u32,
        frame: TrailFrame,
        projection: TrailProjection,
        capacity: usize,
        commit: bool,
    ) -> Result<Result<&[TrailSection], usize>, AppError> {
        self.assembly
            .trail_geometry(hand, index, frame, projection, capacity, commit)
    }

    pub fn trail_colors(
        &self,
        index: u32,
        frame: Option<(FrameHand, f64, f32)>,
        player: [u8; 3],
        ages: &[f32],
    ) -> Result<Vec<TrailColorSample>, AppError> {
        self.assembly.trail_colors(index, frame, player, ages)
    }

    pub fn next_action(&self) -> Option<&Action> {
        self.actions.front()
    }

    pub fn take_action(&mut self) {
        self.actions.take();
    }

    pub fn complete_io(&mut self, id: u32, result: IoResult, bytes: &[u8]) -> Result<(), AppError> {
        if bytes.len() > IO_LIMIT {
            return Err(AppError::InvalidArgument);
        }
        let paste = if self.pending_paste == Some(id) && result == IoResult::Success {
            Some(std::str::from_utf8(bytes).map_err(|_| AppError::InvalidArgument)?)
        } else {
            None
        };
        let kind = self.actions.complete(id)?;
        if self.complete_studio_io(id, kind, result, bytes)? {
            return Ok(());
        }
        if kind == ActionKind::ReadSource {
            let Some(source) = self
                .pending_sources
                .remove(&id)
                .filter(|source| self.settings.parts.contains(source))
            else {
                return Ok(());
            };
            if result == IoResult::Success {
                if self.catalog.drafts.contains_key(&source) {
                    return Ok(());
                }
                let work = Work::read(bytes).map_err(|error| {
                    if let Some(index) = self.catalog.index(&source) {
                        self.remember_invalid(index, bytes);
                    }
                    self.set_status(&error.to_string());
                    AppError::InvalidSource
                })?;
                if let Some(row) = self.catalog.index(&source) {
                    self.catalog.entries[row].describe(&work);
                }
                self.install_work(&source, work)?;
                self.set_status("");
                return Ok(());
            }
        }
        if kind == ActionKind::ReadClipboard {
            if self.pending_paste != Some(id) {
                return Ok(());
            }
            self.pending_paste = None;
            if let Some(text) = paste.filter(|_| self.text_focused) {
                self.editor.insert(text);
                self.ui_dirty = true;
            }
        }
        match result {
            IoResult::Failed => {
                if let Ok(message) = std::str::from_utf8(bytes)
                    && !message.is_empty()
                {
                    self.set_status(message);
                } else if kind == ActionKind::SaveState {
                    self.message("Could not save settings", "設定を保存できませんでした");
                } else {
                    self.message("I/O error", "入出力エラー");
                }
            }
            IoResult::Canceled => self.message("Canceled", "キャンセルしました"),
            IoResult::Success if kind == ActionKind::SaveState => {
                self.message("Settings saved", "設定を保存しました")
            }
            IoResult::Success if kind == ActionKind::SaveSource => {
                self.message("Source saved", "作品を保存しました")
            }
            _ => {}
        }
        Ok(())
    }

    fn request(&mut self, kind: ActionKind, payload: Vec<u8>) -> Option<u32> {
        match self.actions.request(kind, payload) {
            Ok(id) => Some(id),
            Err(_) => {
                self.message("Too many pending requests", "保留中の要求が多すぎます");
                None
            }
        }
    }

    fn set_status(&mut self, message: &str) {
        self.status = single_line(message.trim(), LABEL_LIMIT);
        self.ui_dirty = true;
    }

    fn message(&mut self, en: &'static str, ja: &'static str) {
        self.set_status(self.settings.language.text(en, ja));
    }

    fn adjustment_slot(&self) -> usize {
        usize::from(self.target.saturating_sub(1))
    }

    fn adjustment_key(&self) -> Option<&str> {
        let slot = self.adjustment_slot();
        if self.settings.parts[slot] == STOCK {
            Some(STOCK)
        } else {
            self.works[slot]
                .as_ref()
                .map(|work| work.content_id.as_str())
        }
    }

    fn row_count(&self, widgets: usize) -> usize {
        match self.page {
            Page::Sabers => self.catalog.entries.len(),
            Page::Adjustments | Page::Events => widgets,
        }
    }

    fn handle_input(&mut self, input: Input, layout: &Layout) {
        let widgets = self.widgets();
        let count = self.row_count(widgets.len());
        let page = layout.page as usize;
        self.scroll[page] = layout.rows.clamp(self.scroll[page], count);
        let scroll = self.scroll[page];
        match input {
            Input::Move(point) | Input::Press(point) | Input::Release(point) => {
                let [u, v] = point;
                let point = [u * self.view.width, v * self.view.height];
                if self.axial_drag.pointer(&input, layout.preview, point) {
                    self.scene_dirty = true;
                }
                if matches!(input, Input::Move(_))
                    && self.captured.is_none()
                    && self.catalog_tip.keeps_hover(point)
                {
                    return;
                }
                let control = layout.hit(point, scroll, count);
                if self.hover != control {
                    self.hover = control;
                    self.catalog_tip.reset();
                    self.ui_dirty = true;
                }
                let dragging = if matches!(input, Input::Press(_)) {
                    control
                } else {
                    self.captured
                };
                if let Some(Control::Edit(index)) = dragging
                    && let Some(widget) = widgets.get(index)
                    && matches!(widget.widget, Widget::Slider { .. })
                    && let Some(amount) = layout.amount(layout.rows.row(index, scroll), point[0])
                {
                    self.adjust_widget(&widget.widget, Some(amount));
                }
                match input {
                    Input::Press(_) => {
                        self.captured = control;
                        if self.page == Page::Sabers && !matches!(control, Some(Control::Page(_))) {
                            self.catalog_focus = match control {
                                Some(Control::Catalog(index)) => Some(index),
                                _ => None,
                            };
                        }
                        self.catalog_tip.reset();
                        let was_focused = self.text_focused;
                        self.set_focus(control == Some(Control::Label));
                        if self.text_focused {
                            self.editor.focus_pointer(
                                layout.label,
                                point[0],
                                was_focused,
                                &self.atlas,
                            );
                        }
                        self.ui_dirty = true;
                    }
                    Input::Release(_) => {
                        if let Some(control) = self
                            .captured
                            .take()
                            .filter(|control| Some(*control) == self.hover)
                        {
                            self.activate(control, &widgets);
                        }
                        self.ui_dirty = true;
                    }
                    _ => {}
                }
            }
            Input::Scroll {
                position: [u, v],
                delta_y,
            } => {
                let point = [u * self.view.width, v * self.view.height];
                if self.catalog_tip.scroll(point, delta_y) {
                    self.ui_dirty = true;
                    return;
                }
                if layout.rows.rect.contains(point) {
                    self.scroll[page] = layout.rows.clamp(scroll + delta_y, count);
                }
                self.hover = layout.hit(point, self.scroll[page], count);
                self.catalog_tip.reset();
                self.ui_dirty = true;
            }
            Input::FocusLost => {
                self.axial_drag.cancel();
                self.set_focus(false);
                self.captured = None;
                self.hover = None;
                self.catalog_focus = None;
                self.catalog_tip.reset();
                self.ui_dirty = true;
            }
            Input::Text(text) if self.text_focused => {
                self.editor.insert(&text);
                self.ui_dirty = true;
            }
            Input::Preedit(text) if self.text_focused => {
                self.editor.preedit = single_line(&text, LABEL_LIMIT);
                self.ui_dirty = true;
            }
            Input::Key(key) if self.text_focused => self.handle_key(key),
            Input::Key(key) if self.page == Page::Sabers && layout.rows.rect.height() > 0.0 => {
                match (key, self.catalog_focus) {
                    (Key::Tab, None) | (Key::Up | Key::Down, _) if count > 0 => {
                        let focus = self.catalog_focus;
                        let index = match (key, focus) {
                            (Key::Up, Some(index)) => index.saturating_sub(1),
                            (Key::Down, Some(index)) => (index + 1).min(count - 1),
                            _ => 0,
                        };
                        self.catalog_focus = Some(index);
                        self.scroll[page] = layout.rows.reveal(index, scroll, count);
                        self.hover = None;
                    }
                    (Key::Enter, Some(index)) => self.activate(Control::Catalog(index), &widgets),
                    (Key::Escape, Some(_)) => {
                        self.catalog_focus = None;
                        self.hover = None;
                    }
                    _ => return,
                }
                self.catalog_tip.reset();
                self.ui_dirty = true;
            }
            _ => {}
        }
    }

    fn set_focus(&mut self, focused: bool) {
        self.text_focused = focused;
        if !focused {
            self.pending_paste = None;
            self.editor.preedit.clear();
        }
    }

    fn handle_key(&mut self, key: Key) {
        match key {
            Key::Backspace => self.editor.backspace(),
            Key::Delete => self.editor.delete(),
            Key::Left => self.editor.caret = self.editor.previous(),
            Key::Right => self.editor.caret = self.editor.next(),
            Key::Home => self.editor.caret = 0,
            Key::End => self.editor.caret = self.editor.text.len(),
            Key::Enter | Key::Escape => self.set_focus(false),
            Key::Copy => {
                self.request(
                    ActionKind::WriteClipboard,
                    self.editor.text.as_bytes().to_vec(),
                );
            }
            Key::Paste => {
                if let Some(id) = self.request(ActionKind::ReadClipboard, Vec::new()) {
                    self.pending_paste = Some(id);
                }
            }
            _ => {}
        }
        self.ui_dirty = true;
    }

    fn activate(&mut self, control: Control, widgets: &[screen::Row]) {
        match control {
            Control::Language => {
                self.settings.language = match self.settings.language {
                    Language::En => Language::Ja,
                    Language::Ja => Language::En,
                };
                self.set_status("");
            }
            Control::OpenFolder => {
                self.request(ActionKind::ChooseFolder, Vec::new());
            }
            Control::Save => {
                self.settings.label.clone_from(&self.editor.text);
                match serde_json::to_vec(&self.settings) {
                    Ok(bytes) if bytes.len() <= IO_LIMIT => {
                        self.request(ActionKind::SaveState, bytes);
                    }
                    _ => self.message("Could not save settings", "設定を保存できませんでした"),
                }
            }
            Control::Reset => {
                let mut settings = self.settings.clone();
                if let Some(key) = self.adjustment_key() {
                    settings.adjustments.remove(key);
                }
                settings.events = [true; 5];
                if self.commit_settings(settings, self.works.clone()).is_ok() {
                    self.axial_drag = AxialDrag::default();
                    self.message("Adjustments reset", "調整を初期値に戻しました");
                }
            }
            Control::Studio => self.open_studio(),
            Control::Tempo(change) => {
                self.swing.change_tempo(change);
                self.scene_dirty = true;
            }
            Control::Page(page) => self.page = page,
            Control::Target(target) => {
                self.target = target;
                self.scroll[Page::Adjustments as usize] = 0.0;
            }
            Control::Catalog(row) => {
                let id = self.catalog.entries[row].id.clone();
                if self.select_part(self.target, &id) == Err(AppError::InvalidState) {
                    self.message("Too many pending requests", "保留中の要求が多すぎます");
                }
            }
            Control::Edit(row) => self.adjust_widget(&widgets[row].widget, None),
            Control::Label => {}
        }
    }

    fn adjust_widget(&mut self, widget: &Widget, amount: Option<f32>) {
        let mut settings = self.settings.clone();
        match *widget {
            Widget::Event(index) if amount.is_none() => {
                settings.events[index] = !settings.events[index]
            }
            Widget::Slider {
                adjustment,
                range,
                step,
                ..
            } => {
                let Some(amount) = amount else { return };
                let Some(key) = self.adjustment_key() else {
                    return;
                };
                let [min, max] = range;
                let value = if amount >= 1.0 {
                    max
                } else {
                    (min + ((max - min) * f64::from(amount) / step).round() * step).clamp(min, max)
                };
                let values = settings.adjustments.entry(key.to_owned()).or_default();
                match adjustment {
                    Adjustment::Thickness => values.thickness = value.round() as u16,
                    Adjustment::Length => values.length = value.round() as u16,
                    Adjustment::TrailLength => values.trail_length = value.round() as u16,
                    Adjustment::TrailOpacity => values.trail_opacity = value.round() as u16,
                    Adjustment::Color(channel) => {
                        if let Some(color) = &mut values.trail_color {
                            color[channel] = value.round() as u8;
                        }
                    }
                    Adjustment::Parameter(index) => {
                        let parameter = &self.works[self.adjustment_slot()]
                            .as_ref()
                            .expect("parameter work")
                            .default
                            .parameters()[index];
                        if value == parameter.default {
                            values.parameters.remove(&parameter.name);
                        } else {
                            values.parameters.insert(parameter.name.clone(), value);
                        }
                    }
                }
            }
            Widget::TrailVisible | Widget::TrailColor if amount.is_none() => {
                let Some(key) = self.adjustment_key() else {
                    return;
                };
                let values = settings.adjustments.entry(key.to_owned()).or_default();
                if matches!(widget, Widget::TrailVisible) {
                    values.trail_visible = !values.trail_visible;
                } else {
                    values.trail_color = values.trail_color.is_none().then_some([95, 190, 255]);
                }
            }
            _ => return,
        }
        settings
            .adjustments
            .retain(|_, adjustment| *adjustment != Adjustments::default());
        if (settings.adjustments != self.settings.adjustments
            || settings.events != self.settings.events)
            && self.commit_settings(settings, self.works.clone()).is_ok()
        {
            self.set_status("");
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, AppError> {
    if bytes.len() > IO_LIMIT {
        return Err(AppError::InvalidArgument);
    }
    serde_json::from_slice(bytes).map_err(|_| AppError::InvalidArgument)
}

fn valid_point(point: &[f32; 2]) -> bool {
    point.iter().all(|v| (-16.0..=17.0).contains(v))
}

fn valid_catalog_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 4096 && !id.chars().any(char::is_control)
}

#[cfg(test)]
mod tests;
