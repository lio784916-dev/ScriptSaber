use crate::{App, AppError, Step};
use scriptsaber_abi::{
    ContentKind, EvaluatedPaint, HostKind, Pane, PreviewGridLine, PreviewScene, STEP_SCENE_CHANGED,
    SaberInfo, TrailColorSample, TrailFrame, TrailInfo, TrailProjection, TrailSection,
};
use scriptsaber_authoring::content::{ContentPaint, TrailPlaybackError, trail_frame_paint};
use scriptsaber_model::FrameHand;
use scriptsaber_preview::{
    AxialDrag, HandSelection, PreviewMesh, PreviewSurface, PreviewTrail, SaberContent, evaluated,
    project_grid, rgb, trail_info, uses_world_preview,
};
use scriptsaber_studio as studio;
use scriptsaber_ui::font::AtlasPage;
use scriptsaber_ui::painter::{Rect, UiMesh};
use scriptsaber_views::{Layout, SlotId};
use std::{borrow::Cow, sync::Arc};

impl App {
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
            self.scene_dirty |= if self.page.uses_studio() {
                self.assembly.has_studio_particles() && preview_dt > 0.
            } else {
                trial_changed
            };
        }
        self.advance_source_preview(preview_dt);
        self.process_inputs(dt);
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
        self.publish_preview_content(false);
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

    pub(crate) fn active_source(&self) -> Option<&studio::Studio> {
        self.studio
            .as_ref()
            .filter(|_| self.page.for_host(self.host).uses_studio())
    }

    pub(crate) fn preview_clip(&self, layout: &Layout) -> Rect {
        self.active_source()
            .map_or(layout.slot(SlotId::Preview), |studio| {
                studio.rotation_clip(layout, uses_world_preview(self.host))
            })
    }

    pub(crate) fn preview_view_changed(&mut self) {
        if self.page.uses_studio()
            && let Some(studio) = &mut self.studio
        {
            studio.invalidate_preview();
        }
        self.scene_dirty = true;
    }

    pub(crate) fn set_preview_hand(&mut self, hand: HandSelection) {
        if self.preview_hand != hand {
            self.preview_hand = hand;
            self.axial_drag.reset_aim();
            self.preview_view_changed();
            self.ui_dirty = true;
        }
    }

    pub(crate) fn reset_preview_view(&mut self) {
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
        if self.preview_checker
            || (uses_world_preview(self.host) && scene.mesh_count == 0 && scene.trail_count == 0)
        {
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

    pub(crate) fn preview_surface(&self, clip: Rect) -> PreviewSurface {
        PreviewSurface {
            clip,
            player_colors: self.preview_player_colors,
            world: uses_world_preview(self.host),
        }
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

    pub(crate) fn publish_preview_content(&mut self, pending_trial: bool) {
        let source = self.active_source();
        let content = source.map_or(&self.assembly.content, studio::Studio::preview_content);
        let particles = source.and_then(studio::Studio::preview_particles);
        let studio = source.is_some();
        if Arc::ptr_eq(content, &self.preview_content)
            && self.preview_is_studio == studio
            && particles.is_some() == self.assembly.has_studio_particles()
        {
            return;
        }
        let content = content.clone();
        let particles = particles.cloned();
        let mut events = self.studio.iter().flat_map(studio::Studio::preview_events);
        if pending_trial {
            // The caller delivers the newest shot after publication so it can burst.
            events.next_back();
        }
        self.assembly.publish_particles(
            particles,
            content.frame.as_ref().map(|frame| &frame.program),
            events,
        );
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

    pub fn reset_trails(&mut self, kind: ContentKind) {
        match kind {
            ContentKind::Active => self.assembly.trails.reset(),
            ContentKind::Preview => {
                self.preview_playback.reset();
                self.assembly.reset_particles(true);
            }
        }
    }

    fn paints(
        &mut self,
        kind: ContentKind,
        hand: FrameHand,
        time: f64,
        speed: f32,
        cache_capacity: Option<usize>,
    ) -> Result<Cow<'_, [ContentPaint]>, AppError> {
        if !time.is_finite() || !speed.is_finite() || speed < 0.0 {
            return Err(AppError::InvalidArgument);
        }
        match kind {
            ContentKind::Active => self
                .assembly
                .active_paints(hand, time, speed, cache_capacity)
                .map(Cow::Borrowed),
            ContentKind::Preview if self.preview_is_studio => self
                .studio
                .as_ref()
                .ok_or(AppError::InvalidState)?
                .preview_paints(&self.preview_content, hand, time, speed)
                .map(Cow::Owned)
                .map_err(|_| AppError::InvalidSource),
            ContentKind::Preview => self
                .assembly
                .preview_paints(hand, time, speed)
                .map(Cow::Owned),
        }
    }

    pub fn evaluate(
        &mut self,
        kind: ContentKind,
        hand: FrameHand,
        time: f64,
        speed: f32,
        capacity: usize,
    ) -> Result<impl ExactSizeIterator<Item = EvaluatedPaint> + '_, AppError> {
        let paints = self.paints(kind, hand, time, speed, Some(capacity))?;
        Ok((0..paints.len()).map(move |index| evaluated(paints[index])))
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

    pub fn trail_colors<'a>(
        &'a mut self,
        kind: ContentKind,
        index: u32,
        frame: Option<(FrameHand, f64, f32)>,
        player: [u8; 3],
        ages: &'a [f32],
        capacity: usize,
    ) -> Result<impl ExactSizeIterator<Item = TrailColorSample> + 'a, AppError> {
        self.content(kind).trail(index).ok_or(AppError::NotFound)?;
        if !ages.iter().all(|age| age.is_finite()) {
            return Err(AppError::InvalidArgument);
        }
        let paint = match frame {
            Some((hand, time, speed)) => {
                let cache_capacity = (ages.len() <= capacity).then_some(usize::MAX);
                trail_frame_paint(
                    &self.paints(kind, hand, time, speed, cache_capacity)?,
                    index,
                )
            }
            None => None,
        };
        let trail = self.content(kind).trail(index).ok_or(AppError::NotFound)?;
        Ok(trail
            .colors(paint, player, ages)
            .map(|sample| TrailColorSample {
                color: rgb(sample.color_srgb),
                bloom_alpha: sample.bloom_alpha,
            }))
    }
}
