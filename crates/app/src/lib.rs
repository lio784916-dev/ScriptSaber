mod actions;
mod ai;
mod runtime;
mod settings;
mod studio_host;
mod ui;
mod widgets;

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use actions::Actions;
use runtime::Assembly;
use scriptsaber_abi::{
    ActionKind, ContentKind, EvaluatedPaint, HostKind, IoResult, MAX_SOURCE_BYTES, Pane,
    PreviewGridLine, PreviewScene, STEP_SCENE_CHANGED, SaberInfo, Status, TrailColorSample,
    TrailFrame, TrailInfo, TrailProjection, TrailSection,
};
use scriptsaber_authoring::catalog::{Catalog, Work, valid_catalog_id};
use scriptsaber_authoring::content::{ContentPaint, HANDS, TrailPlayback, TrailPlaybackError};
use scriptsaber_authoring::{Swing, adjusted};
use scriptsaber_preview::{
    AxialDrag, Display, Focus, HandSelection, PlacedPreview, Placement, PointerPhase, PreviewMesh,
    PreviewSurface, PreviewTrail, ProjectedGrid, SaberContent, VIEWER_PLAYER_COLORS, evaluated,
    project_grid, rgb, trail_info, uses_world_preview, viewer_pose,
};
use scriptsaber_studio as studio;
use scriptsaber_views::{Language, Layout, Page, SlotId, TempoChange, UiAction};
use settings::Settings;
use widgets::{Adjustment, Widget};

pub use actions::Action;

use scriptsaber_model::{FrameContext, FrameHand, FrameNotification};
use scriptsaber_ui::{
    Direction, Key, Viewport,
    editor::{LABEL_LIMIT, single_line},
    font::{Atlas, AtlasPage},
    painter::{Rect, TextTip, UiMesh},
};

const IO_LIMIT: usize = scriptsaber_abi::MAX_IO_BYTES as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppError {
    InvalidSource,
    InvalidState,
    InvalidArgument,
    Internal,
    NotFound,
}

impl From<AppError> for Status {
    fn from(error: AppError) -> Self {
        match error {
            AppError::InvalidSource => Self::InvalidSource,
            AppError::InvalidState => Self::InvalidState,
            AppError::InvalidArgument => Self::InvalidArgument,
            AppError::Internal => Self::InternalError,
            AppError::NotFound => Self::NotFound,
        }
    }
}

pub enum Input {
    Move([f32; 2]),
    Press([f32; 2]),
    Release([f32; 2]),
    Scroll { position: [f32; 2], delta_y: f32 },
    RotationAxis { position: [f32; 2], axis: f32 },
    ZoomAxis { position: [f32; 2], axis: f32 },
    Key(Key),
    Select(Direction),
    Text(String),
    Preedit(String),
    FocusLost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    pub flags: u32,
    pub mesh_generations: [u32; 3],
    pub atlas_generation: u32,
    pub scene_generation: u32,
    pub preview_content_generation: u32,
    pub atlas_pages: u32,
    pub pending_actions: u32,
    pub text_focused: bool,
    pub preview_handheld: bool,
    pub preview_time_s: f64,
}

#[derive(Clone, Copy, Default)]
struct Pointer {
    hover: Option<UiAction>,
    captured: Option<UiAction>,
}

pub struct App {
    views: [Viewport; 3],
    main_view_set: bool,
    host: HostKind,
    inputs: VecDeque<(Pane, Input)>,
    actions: Actions,
    catalog: Catalog,
    settings: Settings,
    parent: Option<Arc<Work>>,
    adjusted: HashMap<String, Arc<Work>>,
    drafts: HashMap<String, studio::Draft>,
    pending_sources: HashMap<u32, String>,
    page: Page,
    swing: Swing,
    file_menu_open: bool,
    axial_drag: AxialDrag,
    preview_hand: HandSelection,
    preview_handheld: bool,
    projected_grid: Option<ProjectedGrid>,
    preview_player_colors: [[u8; 3]; 2],
    preview: PlacedPreview,
    preview_content: Arc<SaberContent>,
    preview_playback: TrailPlayback,
    preview_is_studio: bool,
    preview_content_generation: u32,
    capture_surface: Option<[u32; 2]>,
    scroll: [f32; Page::ALL.len()],
    pointers: [Pointer; 3],
    catalog_focus: Option<usize>,
    row_tip: TextTip,
    text_focused: bool,
    status: String,
    ui_dirty: bool,
    scene_dirty: bool,
    mesh_generations: [u32; 3],
    pane_ui_dirty: u32,
    scene_generation: u32,
    atlas: Atlas,
    meshes: [UiMesh; 3],
    assembly: Assembly,
    studio: Option<studio::Studio>,
    ai: ai::State,
    pending_session_import: Option<u32>,
}

impl App {
    pub fn new() -> Result<Self, AppError> {
        let catalog = Catalog::new(catalog_label).map_err(|_| AppError::Internal)?;
        let settings = Settings::default();
        let parent = catalog
            .index(&settings.selected)
            .and_then(|index| catalog.work(index));
        let mut assembly = Assembly::default();
        assembly
            .rebuild(parent.clone(), settings.enabled, settings.mask(), false)
            .map_err(|(error, _)| error)?;
        let mut app = Self {
            views: [Viewport::default(); 3],
            main_view_set: false,
            host: HostKind::Desktop,
            inputs: VecDeque::new(),
            actions: Actions::default(),
            catalog,
            settings,
            parent,
            adjusted: HashMap::new(),
            drafts: HashMap::new(),
            pending_sources: HashMap::new(),
            page: Page::default(),
            swing: Swing::default(),
            file_menu_open: false,
            axial_drag: AxialDrag::default(),
            preview_hand: HandSelection::default(),
            projected_grid: None,
            preview_player_colors: VIEWER_PLAYER_COLORS,
            preview: PlacedPreview::default(),
            preview_content: Arc::default(),
            preview_playback: TrailPlayback::default(),
            preview_is_studio: false,
            preview_content_generation: 0,
            preview_handheld: true,
            capture_surface: None,
            scroll: [0.0; Page::ALL.len()],
            pointers: [Pointer::default(); 3],
            catalog_focus: None,
            row_tip: TextTip::default(),
            text_focused: false,
            status: String::new(),
            ui_dirty: true,
            scene_dirty: true,
            mesh_generations: [0; 3],
            pane_ui_dirty: 0,
            scene_generation: 0,
            atlas: Atlas::new().ok_or(AppError::Internal)?,
            meshes: std::array::from_fn(|_| UiMesh::default()),
            assembly,
            studio: None,
            ai: ai::State::default(),
            pending_session_import: None,
        };
        app.refresh_viewer_preview();
        app.publish_preview_content();
        Ok(app)
    }

    pub fn set_host(&mut self, host: HostKind) {
        if self.host != host {
            self.host = host;
            if !self.main_view_set {
                self.views[Pane::Main as usize] = if host == HostKind::VrSolo {
                    Viewport {
                        width: 840.0,
                        height: 480.0,
                        ..Viewport::default()
                    }
                } else {
                    Viewport::default()
                };
            }
            self.inputs.clear();
            self.clear_pointer();
            self.ai.blur();
            self.set_page(self.page);
            self.update_source_focus();
            self.refit_source(self.catalog_pane());
            self.ui_dirty = true;
            self.scene_dirty = true;
        }
    }

    fn has_pane(&self, pane: Pane) -> bool {
        pane == Pane::Main || self.host == HostKind::Vr
    }

    pub fn set_viewport(&mut self, pane: Pane, view: Viewport) -> Result<(), AppError> {
        if !self.has_pane(pane)
            || ![view.width, view.height]
                .into_iter()
                .all(|v| (1.0..=16_384.0).contains(&v))
            || !(0.25..=8.0).contains(&view.dpi_scale)
        {
            return Err(AppError::InvalidArgument);
        }
        self.main_view_set |= pane == Pane::Main;
        let previous = &mut self.views[pane as usize];
        if *previous != view {
            *previous = view;
            self.clear_pane_pointer(pane);
            if pane == Pane::Main || pane == self.catalog_pane() {
                self.refit_source(pane);
            }
            self.scene_dirty |= pane == Pane::Main;
            self.pane_ui_dirty |= pane.flag();
        }
        Ok(())
    }

    fn clear_pointer(&mut self) {
        self.file_menu_open = false;
        self.axial_drag.cancel();
        self.pointers = [Pointer::default(); 3];
        self.catalog_focus = None;
        self.row_tip.reset();
        if let Some(studio) = &mut self.studio {
            studio.cancel_pointer();
        }
    }

    fn clear_pane_pointer(&mut self, pane: Pane) {
        self.pointers[pane as usize] = Pointer::default();
        if pane == Pane::Main {
            self.axial_drag.cancel();
        }
        if pane == self.catalog_pane() {
            self.catalog_focus = None;
            self.row_tip.reset();
        }
    }

    fn catalog_pane(&self) -> Pane {
        if self.host == HostKind::Vr {
            Pane::Right
        } else {
            Pane::Main
        }
    }

    pub fn sync_catalog(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        self.catalog
            .sync(read_json(bytes)?, catalog_label)
            .map_err(|_| AppError::InvalidArgument)?;
        self.pending_sources
            .retain(|_, id| self.catalog.index(id).is_some());
        let parent = self.known_work(&self.settings.selected);
        self.commit_settings(self.settings.clone(), parent, false)?;
        self.request_missing()?;
        self.clear_pointer();
        self.ui_dirty = true;
        Ok(())
    }

    pub fn register_catalog_source(&mut self, id: &str, bytes: &[u8]) -> Result<(), AppError> {
        let index = self
            .catalog
            .index(id)
            .filter(|&index| !self.catalog.entries[index].builtin)
            .ok_or(AppError::NotFound)?;
        let work = Work::read(bytes).map_err(|error| {
            self.remember_invalid(index, bytes);
            if self.settings.selected == id {
                self.set_status(&error.to_string());
            }
            AppError::InvalidSource
        })?;
        if self.settings.selected == id {
            self.commit_settings(self.settings.clone(), Some(work.clone()), false)?;
            if self.catalog.entries[index].invalid.is_some() {
                self.invalidate_source_workspace();
            }
        }
        self.pending_sources.retain(|_, pending| pending != id);
        self.catalog.entries[index].describe(&work, catalog_label);
        self.catalog.sources.insert(id.to_owned(), work);
        self.ui_dirty = true;
        Ok(())
    }

    pub fn register_adjusted_source(
        &mut self,
        parent_content_id: &str,
        bytes: &[u8],
    ) -> Result<(), AppError> {
        if !adjusted::valid_parent_id(parent_content_id) {
            return Err(AppError::InvalidArgument);
        }
        let work = Work::read(bytes).map_err(|_| AppError::InvalidSource)?;
        if adjusted::parent_id(&work.definition).as_deref() != Some(parent_content_id) {
            return Err(AppError::InvalidSource);
        }
        if self
            .parent
            .as_ref()
            .is_some_and(|parent| parent.content_id == parent_content_id)
        {
            self.rebuild(Some(work.clone()), &self.settings.clone(), true)?;
            self.refresh_viewer_preview();
        }
        self.adjusted.insert(parent_content_id.to_owned(), work);
        Ok(())
    }

    pub fn catalog_json(&self) -> Result<Vec<u8>, AppError> {
        serde_json::to_vec(&self.catalog.entries).map_err(|_| AppError::Internal)
    }

    pub fn viewer_json(&self) -> Result<Vec<u8>, AppError> {
        let source = self.studio.as_ref();
        serde_json::to_vec(&serde_json::json!({
            "settings": self.settings,
            "contentId": self.assembly.work.as_ref().map(|work| &work.content_id),
            "adjusted": self.parent.as_ref().is_some_and(|work| self.adjusted.contains_key(&work.content_id)),
            "page": self.page.key(),
            "scroll": self.scroll[self.page as usize],
            "status": self.status,
            "swingPlayback": self.swing.json(),
            "source": source.map(studio::Studio::status),
        })).map_err(|_| AppError::Internal)
    }

    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        if self.source_is_saving() {
            return Err(AppError::InvalidState);
        }
        let settings: Settings = read_json(bytes)?;
        if !settings.valid() {
            return Err(AppError::InvalidArgument);
        }
        let parent = self.known_work(&settings.selected);
        self.commit_settings(settings, parent, false)?;
        self.archive_source_workspace();
        self.reset_preview_view();
        self.refresh_viewer_preview();
        self.request_missing()
    }

    pub fn select_source(&mut self, id: &str) -> Result<(), AppError> {
        let row = self.catalog.index(id).ok_or(AppError::NotFound)?;
        let changed = self.settings.selected != id;
        let replace_workspace = changed
            || self
                .studio
                .as_ref()
                .is_some_and(|studio| studio.standalone_name().is_some());
        if replace_workspace && self.source_is_saving() {
            return Err(AppError::InvalidState);
        }
        let should_read = !self.catalog.entries[row].builtin
            && !self.pending_sources.values().any(|pending| pending == id);
        self.actions
            .reserve(u32::from(changed) + u32::from(should_read))?;
        let mut settings = self.settings.clone();
        settings.selected = id.to_owned();
        self.commit_settings(settings, self.catalog.work(row), true)?;
        if replace_workspace {
            self.archive_source_workspace();
            self.reset_preview_view();
            self.refresh_viewer_preview();
        }
        self.scroll[Page::Adjustments as usize] = 0.0;
        if should_read {
            self.request_source(id)?;
        } else {
            self.set_status("");
        }
        Ok(())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<(), AppError> {
        let mut settings = self.settings.clone();
        settings.enabled = enabled;
        self.commit_settings(settings, self.parent.clone(), true)
    }

    fn known_work(&self, id: &str) -> Option<Arc<Work>> {
        self.catalog.work(self.catalog.index(id)?)
    }

    fn request_missing(&mut self) -> Result<(), AppError> {
        let id = self.settings.selected.clone();
        if self.parent.is_none()
            && self.catalog.index(&id).is_some()
            && !self.pending_sources.values().any(|pending| pending == &id)
        {
            self.request_source(&id)?;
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

    fn commit_settings(
        &mut self,
        settings: Settings,
        parent: Option<Arc<Work>>,
        persist: bool,
    ) -> Result<(), AppError> {
        let work = parent
            .as_ref()
            .map(|work| self.adjusted.get(&work.content_id).unwrap_or(work).clone());
        self.commit(settings, parent, work, persist, None)
    }

    fn commit(
        &mut self,
        settings: Settings,
        parent: Option<Arc<Work>>,
        work: Option<Arc<Work>>,
        persist: bool,
        adjusted_payload: Option<Vec<u8>>,
    ) -> Result<(), AppError> {
        let saved_settings = (persist && self.settings != settings)
            .then(|| serde_json::to_vec(&settings).map_err(|_| AppError::Internal))
            .transpose()?;
        self.actions
            .reserve(u32::from(saved_settings.is_some()) + u32::from(adjusted_payload.is_some()))?;
        let same_parent = self.parent.as_ref().map(|work| &work.content_id)
            == parent.as_ref().map(|work| &work.content_id);
        self.rebuild(work, &settings, same_parent)?;
        if self.settings.selected != settings.selected {
            self.assembly.reset_trials()?;
            self.axial_drag = AxialDrag::default();
        }
        self.parent = parent;
        self.settings = settings;
        self.refresh_viewer_preview();
        if let Some(payload) = saved_settings {
            self.actions.request(ActionKind::SaveState, payload)?;
        }
        if let Some(payload) = adjusted_payload {
            self.actions.request(ActionKind::SaveAdjusted, payload)?;
        }
        Ok(())
    }

    fn rebuild(
        &mut self,
        work: Option<Arc<Work>>,
        settings: &Settings,
        same_parent: bool,
    ) -> Result<(), AppError> {
        let source_changed = self.assembly.work.as_ref().map(|work| &work.content_id)
            != work.as_ref().map(|work| &work.content_id);
        if let Err((error, message)) =
            self.assembly
                .rebuild(work, settings.enabled, settings.mask(), same_parent)
        {
            self.set_status(&message);
            return Err(error);
        }
        if source_changed {
            self.invalidate_source_workspace();
        }
        self.ui_dirty = true;
        self.scene_dirty = true;
        Ok(())
    }

    fn commit_adjustment(
        &mut self,
        settings: Settings,
        source: Option<String>,
    ) -> Result<(), AppError> {
        let Some(parent) = self.parent.clone() else {
            return self.commit_settings(settings, None, true);
        };
        let work = source
            .as_deref()
            .map(|source| {
                Work::read(source.as_bytes()).map_err(|error| {
                    self.set_status(&error.to_string());
                    AppError::InvalidSource
                })
            })
            .transpose()?;
        let payload = serde_json::to_vec(&serde_json::json!({
            "parentContentId": parent.content_id,
            "source": source.as_deref().unwrap_or_default(),
        }))
        .map_err(|_| AppError::Internal)?;
        self.commit(
            settings,
            Some(parent.clone()),
            work.clone().or_else(|| Some(parent.clone())),
            true,
            Some(payload),
        )?;
        if let Some(work) = work {
            self.adjusted.insert(parent.content_id.clone(), work);
        } else {
            self.adjusted.remove(&parent.content_id);
        }
        Ok(())
    }

    pub fn save_source(&mut self, id: &str, bytes: &[u8]) -> Result<u32, AppError> {
        if !valid_catalog_id(id) || id.starts_with("builtin/") || bytes.len() > MAX_SOURCE_BYTES {
            return Err(AppError::InvalidArgument);
        }
        let source = std::str::from_utf8(bytes).map_err(|_| AppError::InvalidArgument)?;
        let payload = serde_json::to_vec(&serde_json::json!({ "id": id, "source": source }))
            .map_err(|_| AppError::Internal)?;
        self.actions.request(ActionKind::SaveSource, payload)
    }

    pub fn push_input(&mut self, pane: Pane, input: Input) -> Result<(), AppError> {
        let valid = match &input {
            Input::Move(point) | Input::Press(point) | Input::Release(point) => valid_point(point),
            Input::Scroll { position, delta_y } => valid_point(position) && delta_y.is_finite(),
            Input::RotationAxis { position, axis } | Input::ZoomAxis { position, axis } => {
                valid_point(position) && axis.is_finite()
            }
            Input::Text(text) | Input::Preedit(text) => text.len() <= MAX_SOURCE_BYTES,
            Input::Key(_) | Input::Select(_) | Input::FocusLost => true,
        };
        if !valid || !self.has_pane(pane) {
            return Err(AppError::InvalidArgument);
        }
        if self.inputs.len() >= 1024 {
            return Err(AppError::InvalidState);
        }
        self.inputs.push_back((pane, input));
        Ok(())
    }

    pub fn step(&mut self, dt: f32) -> Result<Step, AppError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(AppError::InvalidArgument);
        }
        if self.capture_surface.is_some() {
            self.step_source_preview();
            self.update_preview_grid();
            return Ok(self.render_step());
        }
        self.set_page(self.page);
        self.ensure_source_workspace();
        // Keep the requested pose and trial clock until the host copies the preview.
        let preview_dt = if self.page.uses_studio() && self.ai.capturing_preview() {
            0.0
        } else {
            dt
        };
        if dt > 0.0 {
            self.scene_dirty |= self.swing.advance(f64::from(preview_dt));
            let trial_changed = self.assembly.advance_trials(f64::from(dt));
            self.scene_dirty |= trial_changed && !self.page.uses_studio();
        }
        self.advance_source_preview(preview_dt);
        let mut rotation_axis = None;
        let mut zoom_axis = None;
        while let Some((pane, input)) = self.inputs.pop_front() {
            if let Input::RotationAxis { position, axis } = input {
                if pane == Pane::Main {
                    rotation_axis = Some((position, axis));
                }
                continue;
            }
            if let Input::ZoomAxis { position, axis } = input {
                if pane == Pane::Main && !self.file_menu_open {
                    zoom_axis = Some((position, axis));
                }
                continue;
            }
            if pane == Pane::Main && matches!(input, Input::FocusLost) {
                rotation_axis = None;
                zoom_axis = None;
            }
            let layout = self.layout(pane);
            if self.file_menu_open && self.handle_file_menu(&input, &layout, pane) {
                continue;
            }
            self.handle_input(&input, &layout, pane);
            if self.page == Page::Ai && layout.page == Page::Ai && !self.file_menu_open {
                self.ai_input(&input, &layout);
            }
            if layout.page.uses_studio()
                && self.page == layout.page
                && !self.file_menu_open
                && self.studio.is_some()
                && ((layout.page == Page::Source && pane == self.catalog_pane())
                    || (pane == Pane::Main
                        && matches!(
                            input,
                            Input::Move(_) | Input::Press(_) | Input::Release(_) | Input::FocusLost
                        )))
            {
                self.studio_input(input, &layout);
            }
            self.ensure_source_workspace();
        }
        if (rotation_axis.is_some() || zoom_axis.is_some()) && !self.file_menu_open {
            let visible = self.preview_clip(&self.layout(Pane::Main)).has_area();
            let active =
                |point: [f32; 2]| visible && point.iter().all(|value| (0.0..1.0).contains(value));
            if let Some((position, axis)) = rotation_axis
                && active(position)
            {
                self.scene_dirty |= self.axial_drag.axis(axis, dt);
            }
            if let Some((position, axis)) = zoom_axis
                && uses_world_preview(self.host)
                && active(position)
                && self.axial_drag.zoom_axis(axis, dt)
            {
                self.preview_view_changed();
            }
        }
        self.advance_source_preview(0.0);
        if self.active_source().is_some() {
            self.step_source_preview();
        } else if self.scene_dirty {
            self.refresh_viewer_preview();
        }
        if self.scene_dirty {
            self.update_preview_grid();
        }
        Ok(self.render_step())
    }

    fn render_step(&mut self) -> Step {
        self.publish_preview_content();
        let ui_dirty = std::mem::take(&mut self.ui_dirty);
        let pane_ui_dirty = std::mem::take(&mut self.pane_ui_dirty);
        let scene_changed = std::mem::take(&mut self.scene_dirty);
        let mut flags = if scene_changed { STEP_SCENE_CHANGED } else { 0 };
        for pane in Pane::ALL {
            if !self.has_pane(pane) || (!ui_dirty && pane_ui_dirty & pane.flag() == 0) {
                continue;
            }
            let layout = self.layout(pane);
            if layout.slot(SlotId::RowsList).has_area() {
                self.scroll[self.page as usize] = layout.list(SlotId::RowsList).scroll;
            }
            self.render(&layout);
            let generation = &mut self.mesh_generations[pane as usize];
            *generation = generation.wrapping_add(1).max(1);
            flags |= pane.flag();
        }
        if scene_changed {
            self.scene_generation = self.scene_generation.wrapping_add(1).max(1);
        }
        Step {
            flags,
            mesh_generations: Pane::ALL.map(|pane| {
                if self.has_pane(pane) {
                    self.mesh_generations[pane as usize]
                } else {
                    0
                }
            }),
            atlas_generation: self.atlas.generation(),
            scene_generation: self.scene_generation,
            preview_content_generation: self.preview_content_generation,
            atlas_pages: self.atlas.pages().len() as u32,
            pending_actions: self.actions.len() as u32,
            text_focused: self.text_focused && !self.file_menu_open,
            preview_handheld: self.host == HostKind::Vr && self.preview_handheld,
            preview_time_s: self.active_source().map_or_else(
                || self.assembly.trial_time(),
                studio::Studio::preview_time_s,
            ),
        }
    }

    pub fn ui_mesh(&self, pane: Pane) -> Result<&UiMesh, AppError> {
        if !self.has_pane(pane) {
            return Err(AppError::NotFound);
        }
        let index = pane as usize;
        (self.mesh_generations[index] != 0)
            .then_some(&self.meshes[index])
            .ok_or(AppError::InvalidState)
    }

    pub fn atlas_page(&self, index: u32) -> Option<&AtlasPage> {
        self.atlas.pages().get(index as usize)
    }

    fn active_source(&self) -> Option<&studio::Studio> {
        self.studio
            .as_ref()
            .filter(|_| self.page.for_host(self.host).uses_studio())
    }

    fn preview_clip(&self, layout: &Layout) -> Rect {
        self.active_source()
            .map_or(layout.slot(SlotId::Preview), |studio| {
                studio.rotation_clip(layout, uses_world_preview(self.host))
            })
    }

    fn preview_view_changed(&mut self) {
        if self.page.uses_studio()
            && let Some(studio) = &mut self.studio
        {
            studio.invalidate_preview();
        }
        self.scene_dirty = true;
    }

    fn set_preview_hand(&mut self, hand: HandSelection) {
        if self.preview_hand != hand {
            self.preview_hand = hand;
            self.axial_drag.reset_aim();
            self.preview_view_changed();
            self.ui_dirty = true;
        }
    }

    fn reset_preview_view(&mut self) {
        self.axial_drag = AxialDrag::default();
        if let Some(studio) = &mut self.studio {
            studio.clear_preview_capture();
        }
        self.preview_view_changed();
        self.ui_dirty = true;
    }

    pub fn preview_scene(&self) -> PreviewScene {
        let mut scene = self
            .active_source()
            .map_or(self.preview.scene, studio::Studio::scene);
        if uses_world_preview(self.host) && scene.mesh_count == 0 && scene.trail_count == 0 {
            scene.grid_count = 0;
        }
        scene
    }

    pub fn preview_grid(&self) -> &[PreviewGridLine] {
        let grid = &self
            .active_source()
            .map_or(&self.preview, studio::Studio::placed_preview)
            .grid;
        &grid[..self.preview_scene().grid_count as usize]
    }

    pub fn preview_mesh(&self, index: u32) -> Option<&PreviewMesh> {
        match self.active_source() {
            Some(studio) => studio.mesh(index),
            None => self.preview.meshes.get(index as usize),
        }
    }

    pub fn preview_trail(&self, index: u32) -> Option<&PreviewTrail> {
        match self.active_source() {
            Some(studio) => studio.trail(index),
            None => self.preview.trails.get(index as usize),
        }
    }

    pub fn set_preview_player_colors(&mut self, left: [u8; 3], right: [u8; 3]) {
        if self.preview_player_colors != [left, right] {
            self.preview_player_colors = [left, right];
            if let Some(studio) = &mut self.studio {
                studio.invalidate_preview();
            }
            self.scene_dirty = true;
        }
    }

    fn preview_surface(&self, clip: Rect) -> PreviewSurface {
        PreviewSurface {
            clip,
            player_colors: self.preview_player_colors,
            world: uses_world_preview(self.host),
        }
    }

    fn refresh_viewer_preview(&mut self) {
        let layout = self.layout(Pane::Main);
        let clip = layout.slot(if layout.page.uses_studio() {
            SlotId::SourcePreviewContent
        } else {
            SlotId::Preview
        });
        let surface = self.preview_surface(clip);
        let fit_trails = surface.world || matches!(self.swing, Swing::Playing(_));
        let assembly = &self.assembly;
        self.preview.rebuild(
            &assembly.content,
            Placement {
                display: Display::Viewer,
                hands: HANDS.map(viewer_pose),
                hand: self.preview_hand,
                swing: self.swing,
                axial_drag: &self.axial_drag,
                surface,
                blade_length: assembly.blade_length,
                fit_trails,
                focus: &Focus::All,
                isolate: false,
                highlight: None,
            },
            |hand, speed| assembly.paints(hand, assembly.trial_time(), speed, true),
        );
    }

    fn update_preview_grid(&mut self) {
        let grid = if uses_world_preview(self.host) {
            None
        } else {
            project_grid(self.preview_scene(), self.preview_grid())
        };
        if self.projected_grid != grid {
            self.projected_grid = grid;
            self.pane_ui_dirty |= Pane::Main.flag();
        }
    }

    fn publish_preview_content(&mut self) {
        let studio = self.active_source();
        let content = studio.map_or(&self.assembly.content, studio::Studio::preview_content);
        let studio = studio.is_some();
        if Arc::ptr_eq(content, &self.preview_content) && self.preview_is_studio == studio {
            return;
        }
        let content = content.clone();
        if *content != *self.preview_content || self.preview_content_generation == 0 {
            self.preview_content_generation =
                self.preview_content_generation.wrapping_add(1).max(1);
        }
        if self.preview_is_studio != studio || content.trails != self.preview_content.trails {
            self.preview_playback.replace(&content.trails, None);
        }
        self.preview_is_studio = studio;
        self.preview_content = content;
    }

    fn content(&self, kind: ContentKind) -> &SaberContent {
        match kind {
            ContentKind::Active => &self.assembly.content,
            ContentKind::Preview => &self.preview_content,
        }
    }

    pub fn saber(&self, kind: ContentKind, hand: FrameHand) -> SaberInfo {
        match kind {
            ContentKind::Active => self.assembly.info(hand),
            ContentKind::Preview => self.preview_content.info(
                hand,
                true,
                scriptsaber_frame::SongEventHistory::ALL_EVENTS,
            ),
        }
    }

    pub fn saber_mesh(
        &self,
        kind: ContentKind,
        hand: FrameHand,
        index: u32,
    ) -> Option<&PreviewMesh> {
        self.content(kind).meshes(hand).get(index as usize)
    }

    pub fn saber_trail(&self, kind: ContentKind, index: u32) -> Option<TrailInfo> {
        self.content(kind).trail(index).map(trail_info)
    }

    pub fn saber_trail_name(&self, kind: ContentKind, index: u32) -> Option<&str> {
        self.content(kind)
            .trail(index)
            .map(|trail| trail.definition.name.as_str())
    }

    pub fn trail_pose_count(&self, kind: ContentKind, hand: FrameHand, index: u32) -> Option<u32> {
        match kind {
            ContentKind::Active => &self.assembly.trails,
            ContentKind::Preview => &self.preview_playback,
        }
        .pose_count(hand, index)
    }

    pub fn notify(&mut self, time: f64, notification: FrameNotification) -> Result<(), AppError> {
        self.assembly.notify(time, notification)?;
        self.scene_dirty = true;
        Ok(())
    }

    pub fn reset_song(&mut self) -> Result<(), AppError> {
        self.assembly.reset_song()?;
        self.scene_dirty = true;
        self.ui_dirty = true;
        Ok(())
    }

    pub fn reset_trails(&mut self, kind: ContentKind) {
        match kind {
            ContentKind::Active => self.assembly.trails.reset(),
            ContentKind::Preview => self.preview_playback.reset(),
        }
    }

    pub fn song_time(&self) -> f64 {
        self.assembly.song_time()
    }

    pub fn song_context(&self, hand: FrameHand, time: f64, speed: f32) -> Option<FrameContext> {
        self.assembly.song_context(hand, time, speed)
    }

    fn paints(
        &self,
        kind: ContentKind,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Result<Vec<ContentPaint>, AppError> {
        if !time.is_finite() || !speed.is_finite() || speed < 0.0 {
            return Err(AppError::InvalidArgument);
        }
        if kind == ContentKind::Preview && self.preview_is_studio {
            return self
                .studio
                .as_ref()
                .ok_or(AppError::InvalidState)?
                .preview_paints(&self.preview_content, hand, time, speed)
                .map_err(|_| AppError::InvalidSource);
        }
        self.assembly
            .paints(hand, time, speed, kind == ContentKind::Preview)
    }

    pub fn evaluate(
        &self,
        kind: ContentKind,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Result<Vec<EvaluatedPaint>, AppError> {
        self.paints(kind, hand, time, speed).map(evaluated)
    }

    pub fn trail_geometry(
        &mut self,
        kind: ContentKind,
        slot: (FrameHand, u32),
        frame: TrailFrame,
        projection: TrailProjection,
        capacity: usize,
        commit: bool,
    ) -> Result<Result<&[TrailSection], usize>, AppError> {
        let (content, playback) = match kind {
            ContentKind::Active => (&self.assembly.content, &mut self.assembly.trails),
            ContentKind::Preview => (&self.preview_content, &mut self.preview_playback),
        };
        playback
            .trail_geometry(&content.trails, slot, frame, projection, capacity, commit)
            .map_err(|error| match error {
                TrailPlaybackError::InvalidArgument => AppError::InvalidArgument,
                TrailPlaybackError::NotFound => AppError::NotFound,
            })
    }

    pub fn trail_colors(
        &self,
        kind: ContentKind,
        index: u32,
        frame: Option<(FrameHand, f64, f32)>,
        player: [u8; 3],
        ages: &[f32],
    ) -> Result<Vec<TrailColorSample>, AppError> {
        let trail = self.content(kind).trail(index).ok_or(AppError::NotFound)?;
        if !ages.iter().all(|age| age.is_finite()) {
            return Err(AppError::InvalidArgument);
        }
        let paints = frame
            .map(|(hand, time, speed)| self.paints(kind, hand, time, speed))
            .transpose()?
            .unwrap_or_default();
        Ok(trail
            .colors(index, &paints, player, ages)
            .map(|sample| TrailColorSample {
                color: rgb(sample.color_srgb),
                bloom_alpha: sample.bloom_alpha,
            })
            .collect())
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
        let kind = self.actions.complete(id)?;
        if self.complete_ai_io(id, kind, result, bytes)
            || self.complete_session_import(id, result, bytes)
        {
            return Ok(());
        }
        if self.complete_studio_io(id, kind, result, bytes)? {
            return Ok(());
        }
        if kind == ActionKind::ReadSource {
            let Some(source) = self
                .pending_sources
                .remove(&id)
                .filter(|source| self.settings.selected == *source)
            else {
                return Ok(());
            };
            if result == IoResult::Success {
                self.register_catalog_source(&source, bytes)?;
                self.set_status("");
                return Ok(());
            }
        }
        if kind == ActionKind::ReadClipboard {
            return Ok(());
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
        self.pane_ui_dirty |= if self.host == HostKind::Vr {
            Pane::Left.flag()
        } else {
            Pane::Main.flag()
        };
    }

    fn message(&mut self, en: &'static str, ja: &'static str) {
        self.set_status(self.settings.language.text(en, ja));
    }

    fn handle_input(&mut self, input: &Input, layout: &Layout, pane: Pane) {
        let index = pane as usize;
        let view = self.views[index];
        let list = layout.list(SlotId::RowsList);
        let has_rows = layout.slot(SlotId::RowsList).has_area();
        let count = list.count;
        let page = layout.page as usize;
        let scroll = list.scroll;
        if has_rows {
            self.scroll[page] = scroll;
        }
        match *input {
            Input::Move(point) | Input::Press(point) | Input::Release(point) => {
                let [u, v] = point;
                let point = [u * view.width, v * view.height];
                if pane == Pane::Main {
                    let clip = self.preview_clip(layout);
                    let phase = match input {
                        Input::Press(_) => PointerPhase::Press,
                        Input::Release(_) => PointerPhase::Release,
                        _ => PointerPhase::Move,
                    };
                    if self
                        .axial_drag
                        .pointer(phase, clip, point, !uses_world_preview(self.host))
                    {
                        self.preview_view_changed();
                    }
                }
                if matches!(input, Input::Move(_))
                    && self.pointers[index].captured.is_none()
                    && has_rows
                    && self.row_tip.keeps_hover(point)
                {
                    return;
                }
                let control = layout
                    .hit(point)
                    .filter(|action| !matches!(action, UiAction::Studio(_)));
                if self.pointers[index].hover != control {
                    self.pointers[index].hover = control;
                    if has_rows {
                        self.row_tip.reset();
                    }
                    self.pane_ui_dirty |= pane.flag();
                }
                let dragging = if matches!(input, Input::Press(_)) {
                    control
                } else {
                    self.pointers[index].captured
                };
                if let Some(UiAction::Edit(index)) = dragging
                    && let Some(widget) = self.widgets().get(index)
                    && matches!(widget.widget, Widget::Slider { .. })
                    && let Some(amount) = layout.amount(UiAction::Edit(index), point[0])
                {
                    self.adjust_widget(&widget.widget, Some(amount));
                }
                match *input {
                    Input::Press(_) => {
                        self.pointers[index].captured = control;
                        if has_rows
                            && self.page == Page::Sabers
                            && !matches!(control, Some(UiAction::Page(_)))
                        {
                            self.catalog_focus = match control {
                                Some(UiAction::Catalog(index)) => Some(index),
                                _ => None,
                            };
                        }
                        if has_rows {
                            self.row_tip.reset();
                        }
                        self.pane_ui_dirty |= pane.flag();
                    }
                    Input::Release(_) => {
                        if let Some(control) = self.pointers[index]
                            .captured
                            .take()
                            .filter(|control| Some(*control) == self.pointers[index].hover)
                        {
                            self.activate(control);
                        }
                        self.pane_ui_dirty |= pane.flag();
                    }
                    _ => {}
                }
            }
            Input::Scroll {
                position: [u, v],
                delta_y,
            } => {
                let point = [u * view.width, v * view.height];
                if has_rows && self.row_tip.scroll(point, delta_y) {
                    self.pane_ui_dirty |= pane.flag();
                    return;
                }
                if list.rect.contains(point) {
                    self.scroll[page] = list.clamp(scroll + delta_y);
                } else if pane == Pane::Main
                    && self.preview_clip(layout).contains(point)
                    && self
                        .active_source()
                        .is_none_or(|studio| !studio.blocks_preview_scroll(layout, point))
                {
                    let vr = uses_world_preview(self.host);
                    let aiming = if vr {
                        None
                    } else {
                        // Earlier inputs in this step may have changed the active fit.
                        if self.active_source().is_some() {
                            self.step_source_preview();
                        } else if self.scene_dirty {
                            self.refresh_viewer_preview();
                        }
                        self.active_source()
                            .map_or(&self.preview, studio::Studio::placed_preview)
                            .orbit_fit()
                            .map(|fit| (fit, point))
                    };
                    if self.axial_drag.wheel(delta_y, aiming, vr) {
                        self.preview_view_changed();
                    }
                }
                self.pointers[index].hover = self
                    .layout(pane)
                    .hit(point)
                    .filter(|action| !matches!(action, UiAction::Studio(_)));
                if has_rows {
                    self.row_tip.reset();
                }
                self.pane_ui_dirty |= pane.flag();
            }
            Input::FocusLost => {
                self.clear_pane_pointer(pane);
                self.pane_ui_dirty |= pane.flag();
            }
            Input::Key(key) if self.page == Page::Sabers && list.rect.height() > 0.0 => {
                match (key, self.catalog_focus) {
                    (Key::Tab, None) | (Key::Up | Key::Down, _) if count > 0 => {
                        let focus = self.catalog_focus;
                        let index = match (key, focus) {
                            (Key::Up, Some(index)) => index.saturating_sub(1),
                            (Key::Down, Some(index)) => (index + 1).min(count - 1),
                            _ => 0,
                        };
                        self.catalog_focus = Some(index);
                        self.scroll[page] = list.reveal(index, scroll);
                        self.pointers[index].hover = None;
                    }
                    (Key::Enter, Some(index)) => self.activate(UiAction::Catalog(index)),
                    (Key::Escape, Some(_)) => {
                        self.catalog_focus = None;
                        self.pointers[index].hover = None;
                    }
                    _ => return,
                }
                if has_rows {
                    self.row_tip.reset();
                }
                self.pane_ui_dirty |= pane.flag();
            }
            _ => {}
        }
    }

    fn set_file_menu(&mut self, open: bool) {
        self.file_menu_open = open;
        self.pointers[Pane::Main as usize] = Pointer::default();
        self.axial_drag.cancel();
        self.row_tip.reset();
        self.scene_dirty = true;
        self.ui_dirty = true;
    }

    fn handle_file_menu(&mut self, input: &Input, layout: &Layout, pane: Pane) -> bool {
        let index = pane as usize;
        match *input {
            Input::Move([x, y]) | Input::Press([x, y]) | Input::Release([x, y]) => {
                let point = [x * layout.viewport.width(), y * layout.viewport.height()];
                let control = layout.hit_overlay(point).or_else(|| {
                    layout
                        .hit(point)
                        .filter(|action| *action == UiAction::FileMenu)
                });
                let pointer = &mut self.pointers[index];
                pointer.hover = control;
                match input {
                    Input::Press(_) if control.is_none() => self.set_file_menu(false),
                    Input::Press(_) => pointer.captured = control,
                    Input::Release(_) => {
                        if let Some(control) = pointer
                            .captured
                            .take()
                            .filter(|&captured| Some(captured) == control)
                        {
                            if control != UiAction::MenuBackground {
                                self.set_file_menu(false);
                            }
                            if !matches!(control, UiAction::FileMenu | UiAction::MenuBackground) {
                                self.activate(control);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Input::Key(Key::Escape) => self.set_file_menu(false),
            Input::FocusLost => {
                self.set_file_menu(false);
                return false;
            }
            _ => {}
        }
        self.ui_dirty = true;
        true
    }

    fn activate(&mut self, control: UiAction) {
        match control {
            UiAction::Language => {
                let mut settings = self.settings.clone();
                settings.language = match settings.language {
                    Language::En => Language::Ja,
                    Language::Ja => Language::En,
                };
                match self.commit_settings(settings, self.parent.clone(), true) {
                    Ok(()) => self.set_status(""),
                    Err(error) => self.report_change_error(error),
                }
            }
            UiAction::Enabled => {
                if let Err(error) = self.set_enabled(!self.settings.enabled) {
                    self.report_change_error(error);
                }
            }
            UiAction::PreviewHandheld(value) => {
                if self.host == HostKind::Vr && self.preview_handheld != value {
                    self.preview_handheld = value;
                    self.pane_ui_dirty |= Pane::Main.flag();
                }
            }
            UiAction::OpenFolder => {
                self.request(ActionKind::ChooseFolder, Vec::new());
            }
            UiAction::Reset => {
                let mut settings = self.settings.clone();
                settings.events = [true; 5];
                match self
                    .commit_adjustment(settings, None)
                    .and_then(|()| self.assembly.reset_trials())
                {
                    Ok(()) => {
                        self.axial_drag = AxialDrag::default();
                        self.message("Adjustments reset", "調整を初期値に戻しました");
                    }
                    Err(error) => self.report_change_error(error),
                }
            }
            UiAction::ResetPreviewView => self.reset_preview_view(),
            UiAction::CyclePreviewHand => self.set_preview_hand(self.preview_hand.next()),
            UiAction::FileMenu => self.set_file_menu(true),
            UiAction::ExportSession => self.export_session(),
            UiAction::ImportSession => {
                self.pending_session_import = self.request(ActionKind::ReadClipboard, Vec::new());
            }
            UiAction::Ai(action) => self.activate_ai(action),
            UiAction::NewSource => {
                if let Err(error) = self.new_source() {
                    self.set_status(&error.to_string());
                }
            }
            UiAction::SwingPlayback | UiAction::Tempo(_) => {
                let mut swing = self.swing;
                match control {
                    UiAction::Tempo(change) => swing.change_tempo(match change {
                        TempoChange::Slower => scriptsaber_authoring::TempoChange::Slower,
                        TempoChange::Faster => scriptsaber_authoring::TempoChange::Faster,
                    }),
                    _ if swing == Swing::Stopped => swing = Swing::upright(self.settings.swing_bpm),
                    _ => swing = Swing::Stopped,
                }
                if let Some(bpm) = swing.bpm().or(self.swing.bpm()) {
                    self.remember_swing_bpm(bpm);
                }
                self.swing = swing;
                self.scene_dirty = true;
            }
            UiAction::Trial(index) => {
                if let Err(error) = self.assembly.fire_trial(index) {
                    self.report_change_error(error);
                }
                self.scene_dirty = true;
            }
            UiAction::TrialCombo(delta) => {
                let combo = if delta == 0 {
                    0
                } else {
                    self.assembly.trial_combo().saturating_add_signed(delta)
                };
                match self.assembly.set_trial_combo(combo) {
                    Ok(()) => {
                        self.scene_dirty = true;
                        self.pane_ui_dirty |= self.catalog_pane().flag();
                    }
                    Err(error) => self.report_change_error(error),
                }
            }
            UiAction::Page(page) => self.set_page(page),
            UiAction::Catalog(row) => {
                let id = self.catalog.entries[row].id.clone();
                if let Err(error) = self.select_source(&id) {
                    self.report_change_error(error);
                }
            }
            UiAction::Edit(row) => {
                if let Some(row) = self.widgets().get(row) {
                    self.adjust_widget(&row.widget, None);
                }
            }
            UiAction::ResetRow(row) => {
                if let Some(row) = self.widgets().get(row)
                    && let Widget::Slider {
                        value,
                        default: Some(default),
                        ..
                    } = row.widget
                    && value != default
                {
                    self.apply_widget_adjustment(&row.widget, Some(default));
                }
            }
            UiAction::Studio(_) | UiAction::MenuBackground => {}
        }
    }

    fn remember_swing_bpm(&mut self, bpm: f64) {
        if self.settings.swing_bpm != bpm {
            self.settings.swing_bpm = bpm;
            let payload = serde_json::to_vec(&self.settings).expect("valid settings serialize");
            self.request(ActionKind::SaveState, payload);
        }
    }

    fn source_is_saving(&self) -> bool {
        self.studio.as_ref().is_some_and(studio::Studio::is_saving)
    }

    fn report_change_error(&mut self, error: AppError) {
        if error == AppError::InvalidState {
            self.message("Too many pending requests", "保留中の要求が多すぎます");
        }
    }

    fn adjust_widget(&mut self, widget: &Widget, amount: Option<f32>) {
        if let Widget::Event(index) = *widget {
            if amount.is_none() {
                let mut settings = self.settings.clone();
                settings.events[index] = !settings.events[index];
                match self.commit_settings(settings, self.parent.clone(), true) {
                    Ok(()) => self.set_status(""),
                    Err(error) => self.report_change_error(error),
                }
            }
            return;
        }
        let value = match (*widget, amount) {
            (
                Widget::Slider {
                    range: [min, max],
                    step,
                    ..
                },
                Some(amount),
            ) => Some(if amount >= 1.0 {
                max
            } else {
                (min + ((max - min) * f64::from(amount) / step).round() * step).clamp(min, max)
            }),
            (_, None) => None,
            _ => return,
        };
        self.apply_widget_adjustment(widget, value);
    }

    fn apply_widget_adjustment(&mut self, widget: &Widget, value: Option<f64>) {
        let (Some(parent), Some(work)) = (&self.parent, &self.assembly.work) else {
            return;
        };
        let mut values = work.definition.adjustments();
        let mut parameters = work.definition.parameter_values().to_vec();
        match (*widget, value) {
            (Widget::Slider { adjustment, .. }, Some(value)) => {
                let scale = (value / 100.0) as f32;
                match adjustment {
                    Adjustment::Thickness => values.thickness = scale,
                    Adjustment::Length => values.length = scale,
                    Adjustment::TrailLength => values.trail_length = scale,
                    Adjustment::TrailOpacity => values.trail_opacity = scale,
                    Adjustment::Color(channel) => {
                        if let Some(color) = &mut values.trail_color {
                            color[channel] = value.round() as u8;
                        }
                    }
                    Adjustment::Parameter(index) => parameters[index] = value,
                }
            }
            (Widget::TrailVisible, None) => values.show_trail = !values.show_trail,
            (Widget::TrailColor, None) => {
                values.trail_color = values
                    .trail_color
                    .is_none()
                    .then_some(self.preview_player_colors[1]);
            }
            _ => return,
        }
        if values == work.definition.adjustments()
            && parameters == work.definition.parameter_values()
        {
            return;
        }
        match adjusted::source(work, parent, values, &parameters) {
            Ok(source) => match self.commit_adjustment(self.settings.clone(), source) {
                Ok(()) => self.set_status(""),
                Err(error) => self.report_change_error(error),
            },
            Err(error) => self.set_status(&error.to_string()),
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

fn catalog_label(label: &str) -> String {
    single_line(label, LABEL_LIMIT)
}

#[cfg(test)]
mod tests;
