use std::sync::Arc;

use scriptsaber_geometry::trail::{
    MAX_TRAIL_SAMPLES, MAX_TRAIL_SECTIONS, TrailFrame, TrailGeometryError, TrailHistorySample,
    TrailProjection, TrailSection, TrailSettings, TrailState, sample_trail_color,
    update_trail_geometry,
};
use scriptsaber_model::{
    BladeColor, FrameHand, FramePaint, FrameProgram, SaberAdjustments, TrailBlend, TrailColor,
    TrailDefinition, TrailKind,
};

use crate::{
    AppError, EvaluatedPaint, PaintInfo, PreviewMesh, SaberInfo, TrailColorSample, TrailInfo,
    authoring::{RenderTrail, SaberView, SwingCycle, TrailAppearance, build_trail},
    render_data::rgb,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentKind {
    Active,
    Preview,
}

pub(crate) const HANDS: [FrameHand; 2] = [FrameHand::Left, FrameHand::Right];

pub(crate) type ContentPaint = (u32, u32, FramePaint);

pub(crate) fn evaluated(paints: Vec<ContentPaint>) -> Vec<EvaluatedPaint> {
    paints
        .into_iter()
        .map(|(target, index, paint)| EvaluatedPaint {
            target,
            index,
            paint: PaintInfo::from_paint(paint),
        })
        .collect()
}

#[derive(Default, PartialEq)]
pub(crate) struct SaberContent {
    pub meshes: [Vec<PreviewMesh>; 2],
    pub trails: Vec<SaberTrail>,
    pub frame: Option<FrameBindings>,
}

#[derive(PartialEq)]
pub(crate) struct FrameBindings {
    pub program: Arc<FrameProgram>,
    pub meshes: Vec<Option<usize>>,
    pub trails: Vec<Option<usize>>,
}

impl SaberContent {
    pub fn info(&self, hand: FrameHand, enabled: bool, mask: u32) -> SaberInfo {
        SaberInfo {
            mesh_count: self.meshes(hand).len() as u32,
            trail_count: self.trails.len() as u32,
            enabled: u32::from(enabled),
            stock_trail: u32::from(
                self.trails
                    .iter()
                    .any(|trail| trail.kind == TrailKind::Stock && trail.info.visible != 0),
            ),
            event_mask: mask,
            reserved: 0,
        }
    }

    pub fn meshes(&self, hand: FrameHand) -> &[PreviewMesh] {
        &self.meshes[hand as usize]
    }

    pub fn trail(&self, index: u32) -> Result<&SaberTrail, AppError> {
        self.trails.get(index as usize).ok_or(AppError::NotFound)
    }
}

#[derive(PartialEq)]
pub(crate) struct SaberTrail {
    pub name: String,
    pub info: TrailInfo,
    color: TrailColor,
    kind: TrailKind,
    blend: TrailBlend,
}

impl SaberTrail {
    pub fn new(trail: &TrailDefinition, adjust: SaberAdjustments) -> Self {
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
            kind: trail.kind(),
            blend: trail.blend(),
        }
    }

    pub fn preview_settings(&self, blade_length: f64) -> TrailSettings {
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

    pub fn ribbon(
        &self,
        cycle: SwingCycle,
        saber: SaberView,
        blade_length: f64,
        player_color: [u8; 3],
        paint: Option<&TrailColor>,
    ) -> Option<RenderTrail> {
        if self.info.visible == 0 {
            return None;
        }
        build_trail(
            cycle,
            saber,
            TrailAppearance {
                name: &self.name,
                kind: self.kind,
                settings: self.preview_settings(blade_length),
                width: self.info.width_m,
                blend: self.blend,
                emission: self.info.emission,
                paint: paint.unwrap_or(&self.color),
                player_color,
            },
        )
    }

    pub fn colors(
        &self,
        index: u32,
        paints: &[ContentPaint],
        player: [u8; 3],
        ages: &[f32],
    ) -> Vec<TrailColorSample> {
        let paint = trail_paint(paints, index);
        let color = paint.as_ref().unwrap_or(&self.color);
        ages.iter()
            .map(|&age| {
                let color = sample_trail_color(color, age, player, self.info.emission);
                TrailColorSample {
                    color: rgb(color.color_srgb),
                    bloom_alpha: color.bloom_alpha,
                }
            })
            .collect()
    }
}

pub(crate) fn trail_paint(paints: &[ContentPaint], index: u32) -> Option<TrailColor> {
    paints
        .iter()
        .rfind(|&&(target, trail, _)| target == 1 && trail == index)
        .map(|(_, _, paint)| match paint {
            FramePaint::Solid(color) => TrailColor::Solid(BladeColor::FixedSrgb(*color)),
            FramePaint::Gradient(gradient) => TrailColor::Gradient(gradient.stops().to_vec()),
        })
}

#[derive(Default, Clone)]
struct TrailBuffer {
    state: TrailState,
    poses: Vec<TrailHistorySample>,
}

#[derive(Default)]
pub(crate) struct TrailPlayback {
    poses: Vec<[TrailBuffer; 2]>,
    geometry_scratch: Vec<TrailSection>,
}

impl TrailPlayback {
    pub fn replace(&mut self, content: &SaberContent, previous: Option<&SaberContent>) {
        let mut poses = vec![Default::default(); content.trails.len()];
        if let Some(previous) = previous {
            for (((new, old), slot), previous_slot) in content
                .trails
                .iter()
                .zip(&previous.trails)
                .zip(&mut poses)
                .zip(&mut self.poses)
            {
                if new == old {
                    std::mem::swap(slot, previous_slot);
                }
            }
        }
        self.poses = poses;
    }

    pub fn reset(&mut self) {
        for history in self.poses.iter_mut().flatten() {
            history.state = TrailState::default();
        }
    }

    pub fn pose_count(&self, hand: FrameHand, index: u32) -> Option<u32> {
        self.poses
            .get(index as usize)
            .map(|poses| poses[hand as usize].state.sample_count as u32)
    }

    pub fn trail_geometry(
        &mut self,
        content: &SaberContent,
        slot: (FrameHand, u32),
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
        let trail = content.trail(slot.1)?;
        let info = trail.info;
        if info.kind == TrailKind::Stock as u32 || info.visible == 0 {
            return Ok(Ok(&[]));
        }
        let (hand, index) = slot;
        let history = &mut self.poses[index as usize][hand as usize];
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
