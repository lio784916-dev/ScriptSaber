use std::sync::Arc;

pub use scriptsaber_core::trail::{TrailFrame, TrailProjection, TrailSection};
use scriptsaber_core::{
    BladeColor, FrameEvaluationError, FrameEvent, FrameHand, FrameHistory, FrameNotification,
    FramePaint, FramePart, FrameProgram, FrameTarget, FrameUpdate, SaberAdjustments,
    SongEventHistory, TrailBlend, TrailColor, TrailDefinition, TrailKind,
    trail::{
        MAX_TRAIL_SAMPLES, MAX_TRAIL_SECTIONS, TrailGeometryError, TrailHistorySample,
        TrailSettings, TrailState, update_trail_geometry,
    },
};

use crate::{
    AppError,
    authoring::{SaberView, Swing, TrailAppearance, build_trail},
    catalog::Work,
    render_data::{EvaluatedPaint, PaintInfo, SaberInfo, TrailColorSample, TrailInfo, rgb},
    scene::{AxialDrag, Bounds, PreviewFit, PreviewMesh, PreviewScene, PreviewTrail, build},
    ui::Rect,
};

pub(crate) const PARTS: [FramePart; 3] = [FramePart::Blade, FramePart::Grip, FramePart::Trail];
pub(crate) const VIEWER_PLAYER_COLORS: [[u8; 3]; 2] = [[234, 71, 85], [95, 190, 255]];

struct SelectedProgram {
    program: Arc<FrameProgram>,
    history: FrameHistory<'static>,
    preview_history: FrameHistory<'static>,
}

#[derive(Default, Clone)]
struct TrailBuffer {
    state: TrailState,
    poses: Vec<TrailHistorySample>,
}

struct ActiveTrail {
    name: String,
    info: TrailInfo,
    color: TrailColor,
    history: [TrailBuffer; 2],
}

impl ActiveTrail {
    fn new(trail: &TrailDefinition, adjust: SaberAdjustments) -> Self {
        let color = trail.color().clone();
        Self {
            name: trail.name().to_owned(),
            info: TrailInfo {
                kind: trail.kind() as u32,
                visible: u32::from(trail.visible()),
                blend: trail.blend() as u32,
                bottom_m: trail.bottom_m(),
                top_m: trail.top_m(),
                z_m: trail.z_m(),
                width_m: trail.width_m(),
                duration_s: trail.duration_s(),
                opacity: trail.opacity(),
                emission: trail.emission(),
                length_scale: adjust.length,
                duration_scale: adjust.trail_length,
                opacity_scale: adjust.trail_opacity,
                has_color_override: u32::from(trail.has_color_override()),
                paint: PaintInfo::from_trail(&color),
            },
            color,
            history: Default::default(),
        }
    }

    fn preview_settings(&self, blade_length: f64) -> TrailSettings {
        let info = self.info;
        if info.kind == TrailKind::Stock as u32 {
            return TrailSettings {
                kind: TrailKind::Plane as u32,
                top: blade_length as f32,
                duration: info.duration_s * info.duration_scale,
                opacity: (info.opacity * info.opacity_scale).min(1.0),
                ..TrailSettings::default()
            };
        }
        TrailSettings {
            kind: info.kind,
            bottom: info.bottom_m,
            top: info.top_m,
            z: info.z_m,
            duration: info.duration_s,
            opacity: info.opacity,
        }
    }
}

pub(crate) fn viewer_pose(hand: FrameHand) -> SaberView {
    SaberView {
        visible: true,
        speed_mps: 0.0,
        position_m: [0.0, if hand == FrameHand::Left { 0.12 } else { -0.12 }, 0.0],
        rotation_deg: [0.0; 3],
    }
}

pub(crate) fn viewer_grid() -> crate::scene::PreviewGrid {
    crate::scene::PreviewGrid::for_hands([FrameHand::Left, FrameHand::Right].map(viewer_pose))
}

#[derive(Default)]
pub(crate) struct Assembly {
    pub work: Option<Arc<Work>>,
    enabled: bool,
    pub bounds: [Bounds; 2],
    blade_length: f64,
    meshes: [Vec<PreviewMesh>; 2],
    trails: Vec<ActiveTrail>,
    programs: [Option<SelectedProgram>; 3],
    song: SongEventHistory,
    trial_time: Option<f64>,
    trial_combo: u32,
    mask: u32,
    geometry_scratch: Vec<TrailSection>,
}

impl Assembly {
    pub(crate) fn event_kinds(&self) -> u32 {
        self.programs
            .iter()
            .zip(PARTS)
            .filter_map(|(selected, part)| {
                selected
                    .as_ref()
                    .map(|selected| selected.program.event_kinds(part))
            })
            .fold(0, |combined, kinds| combined | kinds)
    }

    pub fn rebuild(
        &mut self,
        work: Option<Arc<Work>>,
        enabled: bool,
        mask: u32,
        same_parent: bool,
    ) -> Result<(), (AppError, String)> {
        let same_work = self.work.as_ref().map(|work| &work.content_id)
            == work.as_ref().map(|work| &work.content_id);
        if same_parent && same_work && self.mask == mask {
            self.work = work;
            self.enabled = enabled;
            return Ok(());
        }
        let mut programs = [None, None, None];
        let program = work
            .as_ref()
            .and_then(|work| work.definition.frame_program());
        let keep_trials = same_parent
            && self.programs.iter().all(|selected| {
                selected.as_ref().map(|selected| selected.program.as_ref()) == program
            });
        if let Some(program) = program {
            let program = self
                .programs
                .iter()
                .flatten()
                .find(|old| old.program.as_ref() == program)
                .map_or_else(|| Arc::new(program.clone()), |old| old.program.clone());
            for (slot, part) in PARTS.into_iter().enumerate() {
                let previous = self.programs[slot]
                    .as_ref()
                    .filter(|old| same_parent && old.program == program);
                let mut history = match previous {
                    Some(old) => Ok(old.history.clone()),
                    None => program.clone().shared_history_for(part, self.song, mask),
                }
                .map_err(frame_error)?;
                if self.mask != mask && previous.is_some() {
                    history.set_event_mask(mask).map_err(frame_error)?;
                }
                let preview_history = match previous.filter(|_| keep_trials) {
                    Some(old) => old.preview_history.clone(),
                    None => program
                        .clone()
                        .shared_history_for(
                            part,
                            SongEventHistory::default(),
                            SongEventHistory::ALL_EVENTS,
                        )
                        .map_err(frame_error)?,
                };
                programs[slot] = Some(SelectedProgram {
                    program: program.clone(),
                    history,
                    preview_history,
                });
            }
        }
        if !same_work {
            let definition = work.as_ref().map(|work| &work.definition);
            self.meshes = [FrameHand::Left, FrameHand::Right].map(|hand| {
                definition
                    .into_iter()
                    .flat_map(|d| d.meshes())
                    .map(|mesh| build(mesh, hand))
                    .collect()
            });
            let mut trails: Vec<_> = definition
                .into_iter()
                .flat_map(|d| {
                    d.trails()
                        .iter()
                        .map(|trail| ActiveTrail::new(trail, d.adjustments()))
                })
                .collect();
            if same_parent {
                for (new, old) in trails.iter_mut().zip(&mut self.trails) {
                    if new.name == old.name && new.info == old.info {
                        std::mem::swap(&mut new.history, &mut old.history);
                    }
                }
            }
            self.trails = trails;
            self.blade_length = self
                .meshes(FrameHand::Right)
                .iter()
                .filter(|mesh| mesh.info.part == scriptsaber_core::MeshKind::Blade as u32)
                .flat_map(|mesh| &mesh.vertices)
                .map(|vertex| f64::from(vertex.position[2]))
                .fold(0.0, f64::max);
            let mut body = Bounds::default();
            let mut with_trails = Bounds::default();
            for hand in [FrameHand::Left, FrameHand::Right] {
                let points = || {
                    self.meshes(hand)
                        .iter()
                        .flat_map(|mesh| &mesh.vertices)
                        .map(|vertex| vertex.position)
                };
                body.include_body(viewer_pose(hand), points());
                with_trails.include_body(viewer_pose(hand), points());
                for trail in self.trails.iter().filter(|trail| trail.info.visible != 0) {
                    with_trails.include_trail(
                        viewer_pose(hand),
                        trail.preview_settings(self.blade_length),
                        trail.info.width_m,
                    );
                }
            }
            self.bounds = [body, with_trails];
        }
        self.work = work;
        self.enabled = enabled;
        if !keep_trials {
            self.trial_time = None;
            self.trial_combo = 0;
        }
        self.programs = programs;
        self.mask = mask;
        Ok(())
    }

    pub fn info(&self, hand: FrameHand) -> SaberInfo {
        SaberInfo {
            mesh_count: self.meshes(hand).len() as u32,
            trail_count: self.trails.len() as u32,
            enabled: u32::from(self.enabled),
            stock_trail: u32::from(self.trails.iter().any(|trail| {
                trail.info.kind == TrailKind::Stock as u32 && trail.info.visible != 0
            })),
            event_mask: self.mask,
            reserved: 0,
        }
    }

    pub fn meshes(&self, hand: FrameHand) -> &[PreviewMesh] {
        &self.meshes[hand as usize]
    }

    pub fn build_preview(
        &self,
        swing: Swing,
        axial_drag: &AxialDrag,
        player_colors: [[u8; 3]; 2],
        bounds: Bounds,
        clip: Rect,
        preview: &mut ViewerPreview,
    ) {
        preview.meshes.clear();
        preview.trails.clear();
        let camera = axial_drag.camera().fit_override();
        let visible = clip.has_area();
        let mut speed_mps = 0.0;
        let mut rendered_bounds = Bounds::default();
        let mut ribbons = Vec::new();
        for hand in [FrameHand::Left, FrameHand::Right] {
            let saber = viewer_pose(hand);
            let pose = swing.pose(saber, self.blade_length);
            speed_mps = pose.speed_mps;
            let paints = self
                .paints(hand, self.trial_time.unwrap_or_default(), speed_mps, true)
                .unwrap_or_default();
            let player_color = player_colors[hand as usize];
            let rotation = axial_drag.rotation(pose);
            let first = preview.meshes.len();
            for source in self.meshes(hand) {
                let mut mesh = source.clone();
                for vertex in &mut mesh.vertices {
                    let position = rotation.apply(vertex.position.map(f64::from));
                    vertex.position =
                        std::array::from_fn(|axis| (position[axis] + pose.position_m[axis]) as f32);
                    if camera.is_some() {
                        rendered_bounds.include_point(vertex.position.map(f64::from));
                    }
                    vertex.normal = rotation
                        .apply(vertex.normal.map(f64::from))
                        .map(|v| v as f32);
                }
                if mesh.material.color_source != 0 {
                    mesh.info.color = rgb(player_color);
                    mesh.material.color = mesh.info.color;
                    mesh.material.color_source = 0;
                }
                preview.meshes.push(mesh);
            }
            for &(target, index, paint) in &paints {
                if target == 0
                    && let FramePaint::Solid(color) = paint
                    && let Some(mesh) = preview.meshes.get_mut(first + index as usize)
                {
                    mesh.info.color = rgb(color);
                    mesh.material.color = mesh.info.color;
                    mesh.material.color_source = 0;
                }
            }
            if let Swing::Playing(cycle) = swing
                && visible
            {
                ribbons.extend(self.trails.iter().enumerate().filter_map(|(index, trail)| {
                    let info = trail.info;
                    if info.visible == 0 {
                        return None;
                    }
                    let kind = match info.kind {
                        0 => TrailKind::Stock,
                        1 => TrailKind::Plane,
                        _ => TrailKind::Line,
                    };
                    let paint = trail_paint(&paints, index as u32);
                    build_trail(
                        cycle,
                        saber,
                        TrailAppearance {
                            name: &trail.name,
                            kind,
                            settings: trail.preview_settings(self.blade_length),
                            width: info.width_m,
                            blend: if info.blend == 0 {
                                TrailBlend::Additive
                            } else {
                                TrailBlend::Alpha
                            },
                            emission: info.emission,
                            paint: paint.as_ref().unwrap_or(&trail.color),
                            player_color,
                        },
                    )
                }));
            }
        }
        let (eye, up) = axial_drag.camera().basis();
        ribbons.sort_by(|a, b| b.depth().total_cmp(&a.depth()));
        preview.trails.extend(
            ribbons
                .iter()
                .map(|ribbon| PreviewTrail::from_ribbon(ribbon, eye, up)),
        );
        let mut scene = if camera.is_some() {
            rendered_bounds.include_preview_trails(&preview.trails);
            preview.fit.view_from(bounds, rendered_bounds, clip, camera)
        } else {
            preview.fit.view(bounds, clip)
        };
        scene.visible = u32::from(visible);
        scene.speed_mps = speed_mps;
        scene.mesh_count = preview.meshes.len() as u32;
        scene.trail_count = preview.trails.len() as u32;
        preview.scene = scene;
    }

    pub fn trail(&self, index: u32) -> Option<TrailInfo> {
        self.trails.get(index as usize).map(|trail| trail.info)
    }

    pub fn trail_name(&self, index: u32) -> Option<&str> {
        self.trails
            .get(index as usize)
            .map(|trail| trail.name.as_str())
    }

    pub fn trail_pose_count(&self, hand: FrameHand, index: u32) -> Option<u32> {
        self.trails
            .get(index as usize)
            .map(|trail| trail.history[hand as usize].state.sample_count as u32)
    }

    pub fn fire_trial(&mut self, index: usize) -> Result<(), AppError> {
        let kind = FrameEvent::KINDS[index];
        let notification = if kind == FrameEvent::FullCombo {
            FrameNotification::FullCombo
        } else {
            FrameNotification::Cut {
                hand: FrameHand::Right,
                kind,
            }
        };
        self.notify_trial(notification)
    }

    pub fn trial_combo(&self) -> u32 {
        self.trial_combo
    }

    pub fn set_trial_combo(&mut self, combo: u32) -> Result<(), AppError> {
        self.notify_trial(FrameNotification::Combo(combo))?;
        self.trial_combo = combo;
        Ok(())
    }

    fn notify_trial(&mut self, notification: FrameNotification) -> Result<(), AppError> {
        let time = self.trial_time.unwrap_or_default();
        self.update_trial_histories(|history| history.notify(time, notification))?;
        if self.programs.iter().any(Option::is_some) {
            self.trial_time = Some(time);
        }
        Ok(())
    }

    fn update_trial_histories(
        &mut self,
        mut update: impl FnMut(&mut FrameHistory<'static>) -> Result<(), FrameEvaluationError>,
    ) -> Result<(), AppError> {
        let mut histories = self
            .programs
            .each_ref()
            .map(|program| program.as_ref().map(|p| p.preview_history.clone()));
        for history in histories.iter_mut().flatten() {
            update(history).map_err(|_| AppError::InvalidSource)?;
        }
        for (program, history) in self.programs.iter_mut().zip(histories) {
            if let (Some(program), Some(history)) = (program, history) {
                program.preview_history = history;
            }
        }
        Ok(())
    }

    pub fn reset_trials(&mut self) -> Result<(), AppError> {
        if self.trial_time.is_some() {
            self.update_trial_histories(FrameHistory::reset)?;
        }
        self.trial_time = None;
        self.trial_combo = 0;
        Ok(())
    }

    pub fn advance_trials(&mut self, dt: f64) -> bool {
        if let Some(time) = &mut self.trial_time {
            *time += dt;
            true
        } else {
            false
        }
    }

    pub fn notify(&mut self, time: f64, notification: FrameNotification) -> Result<(), AppError> {
        let mut song = self.song;
        if !song.notify(time, notification, self.mask) {
            return Err(AppError::InvalidArgument);
        }
        let mut histories = self
            .programs
            .each_ref()
            .map(|program| program.as_ref().map(|p| p.history.clone()));
        for history in histories.iter_mut().flatten() {
            history
                .notify(time, notification)
                .map_err(|_| AppError::InvalidSource)?;
        }
        for (program, history) in self.programs.iter_mut().zip(histories) {
            if let (Some(program), Some(history)) = (program, history) {
                program.history = history;
            }
        }
        self.song = song;
        Ok(())
    }

    pub fn reset_song(&mut self) -> Result<(), AppError> {
        let mut histories = self
            .programs
            .each_ref()
            .map(|program| program.as_ref().map(|p| p.history.clone()));
        for history in histories.iter_mut().flatten() {
            history.reset().map_err(|_| AppError::InvalidSource)?;
        }
        self.reset_trials()?;
        for (program, history) in self.programs.iter_mut().zip(histories) {
            if let (Some(program), Some(history)) = (program, history) {
                program.history = history;
            }
        }
        self.song = SongEventHistory::default();
        self.reset_trails();
        Ok(())
    }

    pub fn song_time(&self) -> f64 {
        self.song.time()
    }

    pub fn song_context(
        &self,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Option<scriptsaber_core::FrameContext> {
        self.song.context_masked(time, hand, speed, self.mask)
    }

    pub fn reset_trails(&mut self) {
        for trail in &mut self.trails {
            for history in &mut trail.history {
                history.state = TrailState::default();
            }
        }
    }

    fn paints(
        &self,
        hand: FrameHand,
        time: f64,
        speed: f32,
        preview: bool,
    ) -> Result<Vec<(u32, u32, FramePaint)>, AppError> {
        if !time.is_finite()
            || (!preview && time < self.song.time())
            || !speed.is_finite()
            || speed < 0.0
        {
            return Err(AppError::InvalidArgument);
        }
        let mut paints = Vec::new();
        for program in self.programs.iter().flatten() {
            let mut updates = vec![FrameUpdate::default(); program.program.update_count()];
            let history = if preview {
                &program.preview_history
            } else {
                &program.history
            };
            let count = history
                .evaluate(time, hand, speed, &mut updates)
                .map_err(|_| AppError::InvalidSource)?;
            for update in &updates[..count] {
                match update.target {
                    FrameTarget::Mesh(index) => paints.push((0, index as u32, update.paint)),
                    FrameTarget::Trail(index)
                        if self.trails[index].info.has_color_override == 0 =>
                    {
                        paints.push((1, index as u32, update.paint));
                    }
                    FrameTarget::Trail(_) => {}
                }
            }
        }
        Ok(paints)
    }

    pub fn evaluate(
        &self,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Result<Vec<EvaluatedPaint>, AppError> {
        Ok(self
            .paints(hand, time, speed, false)?
            .into_iter()
            .map(|(target, index, paint)| EvaluatedPaint {
                target,
                index,
                paint: PaintInfo::from_paint(paint),
            })
            .collect())
    }

    pub fn trail_colors(
        &self,
        index: u32,
        frame: Option<(FrameHand, f64, f32)>,
        player: [u8; 3],
        ages: &[f32],
    ) -> Result<Vec<TrailColorSample>, AppError> {
        let trail = self.trails.get(index as usize).ok_or(AppError::NotFound)?;
        if !ages.iter().all(|age| age.is_finite()) {
            return Err(AppError::InvalidArgument);
        }
        let paints = if let Some((hand, time, speed)) = frame {
            self.paints(hand, time, speed, false)?
        } else {
            Vec::new()
        };
        let paint = trail_paint(&paints, index);
        let color = paint.as_ref().unwrap_or(&trail.color);
        Ok(ages
            .iter()
            .map(|&age| {
                let color = color.sample(age, player, trail.info.emission);
                TrailColorSample {
                    color: rgb(color.color_srgb),
                    bloom_alpha: color.bloom_alpha,
                }
            })
            .collect())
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
        if !projection.width.is_finite()
            || !projection.height.is_finite()
            || !projection.matrix.iter().flatten().all(|v| v.is_finite())
        {
            return Err(AppError::InvalidArgument);
        }
        let trail = self
            .trails
            .get_mut(index as usize)
            .ok_or(AppError::NotFound)?;
        let info = trail.info;
        if info.kind == TrailKind::Stock as u32 || info.visible == 0 {
            return Ok(Ok(&[]));
        }
        let history = &mut trail.history[hand as usize];
        let mut staged;
        let history = if commit {
            history
        } else {
            staged = history.clone();
            &mut staged
        };
        history
            .poses
            .resize(MAX_TRAIL_SAMPLES, TrailHistorySample::default());
        self.geometry_scratch
            .resize(capacity.min(MAX_TRAIL_SECTIONS), TrailSection::default());
        let settings = TrailSettings {
            kind: info.kind,
            bottom: info.bottom_m,
            top: info.top_m,
            z: info.z_m,
            duration: info.duration_s,
            opacity: info.opacity,
        };
        match update_trail_geometry(
            &mut history.state,
            &mut history.poses,
            frame,
            settings,
            projection,
            &mut self.geometry_scratch,
        ) {
            Ok(count) => Ok(Ok(&self.geometry_scratch[..count])),
            Err(TrailGeometryError::BufferTooSmall { sections, .. }) => Ok(Err(sections)),
            Err(TrailGeometryError::InvalidArgument) => Err(AppError::InvalidArgument),
        }
    }
}

#[derive(Default)]
pub(crate) struct ViewerPreview {
    pub scene: PreviewScene,
    pub meshes: Vec<PreviewMesh>,
    pub trails: Vec<PreviewTrail>,
    fit: PreviewFit,
}

fn trail_paint(paints: &[(u32, u32, FramePaint)], index: u32) -> Option<TrailColor> {
    paints
        .iter()
        .rfind(|&&(target, trail, _)| target == 1 && trail == index)
        .map(|(_, _, paint)| match paint {
            FramePaint::Solid(color) => TrailColor::Solid(BladeColor::FixedSrgb(*color)),
            FramePaint::Gradient(gradient) => TrailColor::Gradient(gradient.stops().to_vec()),
        })
}

fn frame_error(error: scriptsaber_core::FrameEvaluationError) -> (AppError, String) {
    (AppError::InvalidSource, error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        App, Pane,
        ui::views::{Page, UiAction},
        widgets::Widget,
    };

    #[test]
    fn event_rows_use_only_the_selected_part_from_each_program() {
        let mut app = App::new().unwrap();
        let blade_work = Work::read(
            b"blade {
                event hit = when events.noteCut.count > 0
                let body = box(1mm, 1mm, 1mm)
            }
            grip { event hit = when events.wrongDirection.count > 0 }
            trail { event unused = when events.combo > 0 }",
        )
        .unwrap();
        app.assembly
            .rebuild(Some(blade_work), true, 31, false)
            .unwrap();

        let grip_work = Work::read(
            b"blade {
                event hit = when events.wrongHand.count > 0
                let body = box(1mm, 1mm, 1mm)
            }
            grip {
                event hit = when events.bombCut.count > 0
                let handle = box(1mm, 1mm, 1mm).onFrame {
                    self.color(if events.combo == 100 { #FF0000 } else { #000000 })
                }
            }
            trail {}",
        )
        .unwrap();
        let mut other = Assembly::default();
        other.rebuild(Some(grip_work), true, 31, false).unwrap();
        app.page = Page::Events;
        let combo = UiAction::TrialCombo(100);
        app.assembly.programs[FramePart::Trail as usize] = None;
        assert!(app.layout(Pane::Main).action_rect(combo).is_none());

        app.assembly.programs[FramePart::Grip as usize] =
            other.programs[FramePart::Grip as usize].take();

        let indices: Vec<_> = app
            .widgets()
            .into_iter()
            .map(|row| {
                let Widget::Event(index) = row.widget else {
                    panic!("expected event row")
                };
                index
            })
            .collect();
        assert_eq!(indices, [0, 3]);
        assert!(app.layout(Pane::Main).action_rect(combo).is_some());
        app.assembly.set_trial_combo(100).unwrap();
        assert_eq!(
            app.assembly
                .paints(FrameHand::Right, 0.0, 0.0, true)
                .unwrap(),
            [(0, 1, FramePaint::Solid([255, 0, 0]))],
        );
    }
}
