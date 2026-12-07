use std::sync::{Arc, OnceLock};

pub use scriptsaber_core::trail::{TrailFrame, TrailProjection, TrailSection};
use scriptsaber_core::{
    BladeColor, FrameHand, FrameHistory, FrameNotification, FramePaint, FramePart, FrameProgram,
    FrameTarget, FrameUpdate, SaberDefinition, SongEventHistory, TrailBlend, TrailColor,
    TrailDefinition, TrailKind, open,
    trail::{
        MAX_TRAIL_SAMPLES, MAX_TRAIL_SECTIONS, TrailGeometryError, TrailHistorySample,
        TrailSettings, TrailState, update_trail_geometry,
    },
};

use crate::{
    AppError,
    authoring::{SaberView, Swing, TrailAppearance, build_trail},
    catalog::{STOCK, Work},
    render_data::{EvaluatedPaint, PaintInfo, SaberInfo, TrailColorSample, TrailInfo, rgb},
    scene::{AxialDrag, Bounds, PreviewMesh, PreviewScene, PreviewTrail, build, percent},
    settings::{Adjustments, Settings},
};

pub(crate) const PARTS: [FramePart; 3] = [FramePart::Blade, FramePart::Grip, FramePart::Trail];
pub(crate) const VIEWER_PLAYER_COLOR: [u8; 3] = [95, 190, 255];

const STOCK_PREVIEW: &[u8] = br#"
blade { let blade = cylinder(12mm, 680mm).move(z = 340mm) }
grip { let grip = cylinder(23mm, 220mm).move(z = -110mm).color(#343E48) }
trail {}
"#;

struct SelectedProgram {
    content_id: String,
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
    origin: Option<usize>,
    info: TrailInfo,
    color: TrailColor,
    history: [TrailBuffer; 2],
}

impl ActiveTrail {
    fn new(
        origin: Option<usize>,
        definition: Option<&TrailDefinition>,
        adjust: &Adjustments,
    ) -> Self {
        let length = percent(adjust.length);
        let life = percent(adjust.trail_length);
        let opacity = percent(adjust.trail_opacity);
        let authored_color = definition.map_or(TrailColor::Solid(BladeColor::PlayerColor), |d| {
            d.color().clone()
        });
        let color = adjust.trail_color.map_or(authored_color, |color| {
            TrailColor::Solid(BladeColor::FixedSrgb(color))
        });
        // Stock uses the host's original dimensions, lifetime and opacity as the base values.
        let mut info = TrailInfo {
            kind: TrailKind::Stock as u32,
            visible: u32::from(adjust.trail_visible),
            blend: 0,
            bottom_m: 0.0,
            top_m: 0.0,
            z_m: 0.0,
            width_m: 0.0,
            duration_s: 0.0,
            opacity: 0.0,
            emission: 1.0,
            length_scale: length,
            duration_scale: life,
            opacity_scale: opacity,
            has_color_override: u32::from(adjust.trail_color.is_some()),
            paint: PaintInfo::from_trail(&color),
        };
        if let Some(trail) = definition.filter(|d| d.kind() != TrailKind::Stock) {
            info.kind = trail.kind() as u32;
            info.blend = trail.blend() as u32;
            info.bottom_m = trail.bottom_m() * length;
            info.top_m = trail.top_m() * length;
            info.z_m = trail.z_m() * length;
            info.width_m = trail.width_m() * percent(adjust.thickness);
            info.duration_s = trail.duration_s() * life;
            info.opacity = (trail.opacity() * opacity).min(1.0);
            info.emission = trail.emission();
        }
        Self {
            name: definition.map_or("stock", TrailDefinition::name).to_owned(),
            origin,
            info,
            color,
            history: Default::default(),
        }
    }

    fn preview_settings(&self, blade_length: f64, follows_blade_length: bool) -> TrailSettings {
        let info = self.info;
        if info.kind == TrailKind::Stock as u32 {
            let length_scale = if follows_blade_length {
                1.0
            } else {
                info.length_scale
            };
            return TrailSettings {
                kind: TrailKind::Plane as u32,
                top: blade_length as f32 * length_scale,
                duration: 0.15 * info.duration_scale,
                opacity: info.opacity_scale.min(1.0),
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

const VIEWER_POSE: SaberView = SaberView {
    visible: true,
    speed_mps: 0.0,
    position_m: [0.0; 3],
    rotation_deg: [0.0; 3],
};

#[derive(Default)]
pub(crate) struct Assembly {
    stock_body: Option<[f32; 2]>,
    stock_preview: Vec<PreviewMesh>,
    pub bounds: [Bounds; 2],
    blade_length: f64,
    stock_trail_follows_blade_length: bool,
    meshes: [Vec<PreviewMesh>; 2],
    mesh_origins: Vec<(FramePart, usize)>,
    trails: Vec<ActiveTrail>,
    programs: [Option<SelectedProgram>; 3],
    song: SongEventHistory,
    mask: u32,
    geometry_scratch: Vec<TrailSection>,
}

impl Assembly {
    pub fn rebuild(
        &mut self,
        works: &[Option<Arc<Work>>; 3],
        settings: &Settings,
    ) -> Result<(), (AppError, String)> {
        let stock_adjust = settings.adjustments.get(STOCK).cloned().unwrap_or_default();
        let explicit_stock = settings.parts[0] == STOCK;
        let stock_body = if explicit_stock {
            Some([
                percent(stock_adjust.length),
                percent(stock_adjust.thickness),
            ])
        } else if works[0].is_none() {
            Some([1.0, 1.0])
        } else {
            None
        };
        let mut stock_preview = Vec::new();
        if explicit_stock {
            static DISPLAY: OnceLock<SaberDefinition> = OnceLock::new();
            let definition =
                DISPLAY.get_or_init(|| open(STOCK_PREVIEW).expect("valid stock preview"));
            stock_preview.extend(
                definition
                    .meshes()
                    .iter()
                    .map(|mesh| build(mesh, &stock_adjust, FrameHand::Right)),
            );
        }
        let mut meshes = [Vec::new(), Vec::new()];
        let mut mesh_origins = Vec::new();
        let mut trails = Vec::new();
        let mut programs = [None, None, None];
        let mut evaluated: [Option<SaberDefinition>; 3] = [None, None, None];
        let mask = settings.mask();
        for (slot, part) in PARTS.into_iter().enumerate() {
            if part != FramePart::Trail && stock_body.is_some() {
                continue;
            }
            if part == FramePart::Trail && settings.parts[slot] == STOCK {
                trails.push(ActiveTrail::new(None, None, &stock_adjust));
            }
            let Some(work) = &works[slot] else {
                continue;
            };
            let adjust = settings
                .adjustments
                .get(&work.content_id)
                .cloned()
                .unwrap_or_default();
            let first = (0..slot)
                .find(|&previous| {
                    works[previous]
                        .as_ref()
                        .is_some_and(|other| other.content_id == work.content_id)
                })
                .unwrap_or(slot);
            if first == slot {
                evaluated[slot] = work
                    .adjusted(&adjust)
                    .map_err(|error| (AppError::InvalidSource, error.to_string()))?;
            }
            let definition = evaluated[first].as_ref().unwrap_or(&work.default);
            if let Some(program) = definition.frame_program() {
                let previous = self.programs[slot].as_ref().filter(|old| {
                    old.content_id == work.content_id && old.program.as_ref() == program
                });
                let program =
                    previous.map_or_else(|| Arc::new(program.clone()), |old| old.program.clone());
                let mut history = match previous {
                    Some(old) => Ok(old.history.clone()),
                    None => program.clone().shared_history_for(part, self.song, mask),
                }
                .map_err(frame_error)?;
                if self.mask != mask && previous.is_some() {
                    history.set_event_mask(mask).map_err(frame_error)?;
                }
                let preview_history = program
                    .clone()
                    .shared_history_for(part, SongEventHistory::default(), mask)
                    .map_err(frame_error)?;
                programs[slot] = Some(SelectedProgram {
                    content_id: work.content_id.clone(),
                    program,
                    history,
                    preview_history,
                });
            }
            if part == FramePart::Trail {
                trails.extend(
                    definition
                        .trails()
                        .iter()
                        .enumerate()
                        .map(|(index, trail)| ActiveTrail::new(Some(index), Some(trail), &adjust)),
                );
            } else {
                for (index, mesh) in definition
                    .meshes()
                    .iter()
                    .enumerate()
                    .filter(|(_, mesh)| FramePart::from(mesh.kind()) == part)
                {
                    mesh_origins.push((part, index));
                    for hand in [FrameHand::Left, FrameHand::Right] {
                        meshes[hand as usize].push(build(mesh, &adjust, hand));
                    }
                }
            }
        }
        // Preserve motion history only while the selected trail definition and geometry settings remain the same.
        if trails.len() == self.trails.len()
            && trails
                .iter()
                .zip(&self.trails)
                .all(|(new, old)| new.info == old.info)
        {
            for (new, old) in trails.iter_mut().zip(&mut self.trails) {
                std::mem::swap(&mut new.history, &mut old.history);
            }
        }
        let exhibit = if stock_body.is_some() {
            &stock_preview
        } else {
            &meshes[FrameHand::Right as usize]
        };
        let blade_length = exhibit
            .iter()
            .filter(|mesh| mesh.info.part == scriptsaber_core::MeshKind::Blade as u32)
            .flat_map(|mesh| &mesh.vertices)
            .map(|vertex| f64::from(vertex.position[2]))
            .fold(0.0, f64::max);
        self.blade_length = blade_length;
        let follows_blade_length = (explicit_stock && settings.parts[2] == STOCK)
            || works[0]
                .as_ref()
                .zip(works[2].as_ref())
                .is_some_and(|(blade, trail)| blade.content_id == trail.content_id);
        self.stock_trail_follows_blade_length = follows_blade_length;
        let mut body = Bounds::default();
        body.include_body(
            VIEWER_POSE,
            exhibit
                .iter()
                .flat_map(|mesh| &mesh.vertices)
                .map(|vertex| vertex.position),
        );
        let mut with_trails = body;
        for trail in trails.iter().filter(|trail| trail.info.visible != 0) {
            with_trails.include_trail(
                VIEWER_POSE,
                trail.preview_settings(blade_length, follows_blade_length),
                trail.info.width_m,
            );
        }
        self.bounds = [body, with_trails];
        self.stock_body = stock_body;
        self.stock_preview = stock_preview;
        self.meshes = meshes;
        self.mesh_origins = mesh_origins;
        self.trails = trails;
        self.programs = programs;
        self.mask = mask;
        Ok(())
    }

    pub fn info(&self, hand: FrameHand) -> SaberInfo {
        let [length, thickness] = self.stock_body.unwrap_or([1.0, 1.0]);
        SaberInfo {
            mesh_count: self.meshes[hand as usize].len() as u32,
            trail_count: self.trails.len() as u32,
            stock_body: u32::from(self.stock_body.is_some()),
            stock_trail: u32::from(self.trails.iter().any(|trail| {
                trail.info.kind == TrailKind::Stock as u32 && trail.info.visible != 0
            })),
            stock_body_length_scale: length,
            stock_body_thickness_scale: thickness,
            event_mask: self.mask,
            reserved: 0,
        }
    }

    pub fn meshes(&self, hand: FrameHand) -> &[PreviewMesh] {
        &self.meshes[hand as usize]
    }

    pub fn preview_meshes(&self) -> &[PreviewMesh] {
        if self.stock_body.is_some() {
            &self.stock_preview
        } else {
            self.meshes(FrameHand::Right)
        }
    }

    pub fn build_preview(
        &self,
        swing: Swing,
        axial_drag: &AxialDrag,
        player_color: [u8; 3],
        mut scene: PreviewScene,
        preview: &mut ViewerPreview,
    ) {
        let saber = VIEWER_POSE;
        let pose = swing.pose(saber, self.blade_length);
        scene.speed_mps = pose.speed_mps;
        let paints = self
            .paints(FrameHand::Right, 0.0, scene.speed_mps, true)
            .unwrap_or_default();
        let rotation = axial_drag.rotation(pose);
        preview.meshes.clear();
        for source in self.preview_meshes() {
            let mut mesh = source.clone();
            for vertex in &mut mesh.vertices {
                vertex.position = rotation
                    .apply(vertex.position.map(f64::from))
                    .map(|v| v as f32);
                vertex.normal = rotation
                    .apply(vertex.normal.map(f64::from))
                    .map(|v| v as f32);
            }
            if mesh.material.color_source != 0 {
                mesh.info.color = rgb(player_color);
            }
            preview.meshes.push(mesh);
        }
        for &(target, index, paint) in &paints {
            if target == 0
                && let FramePaint::Solid(color) = paint
                && let Some(mesh) = preview.meshes.get_mut(index as usize)
            {
                mesh.info.color = rgb(color);
                mesh.material.color = mesh.info.color;
                mesh.material.color_source = 0;
            }
        }
        preview.trails.clear();
        if let Swing::Playing(cycle) = swing
            && scene.visible != 0
        {
            let mut ribbons: Vec<_> = self
                .trails
                .iter()
                .enumerate()
                .filter_map(|(index, trail)| {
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
                            settings: trail.preview_settings(
                                self.blade_length,
                                self.stock_trail_follows_blade_length,
                            ),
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
                })
                .collect();
            let eye = scene.eye.map(f64::from);
            let up = scene.up.map(f64::from);
            ribbons.sort_by(|a, b| b.depth().total_cmp(&a.depth()));
            preview.trails.extend(
                ribbons
                    .iter()
                    .map(|ribbon| PreviewTrail::from_ribbon(ribbon, eye, up)),
            );
        }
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
        for (part, program) in PARTS.into_iter().zip(&self.programs) {
            let Some(program) = program else { continue };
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
                let (target, index) = match update.target {
                    FrameTarget::Mesh(local) => (
                        0,
                        self.mesh_origins
                            .iter()
                            .position(|&origin| origin == (part, local)),
                    ),
                    FrameTarget::Trail(local) => (
                        1,
                        self.trails.iter().position(|trail| {
                            trail.origin == Some(local) && trail.info.has_color_override == 0
                        }),
                    ),
                };
                if let Some(index) = index {
                    paints.push((target, index as u32, update.paint));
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
