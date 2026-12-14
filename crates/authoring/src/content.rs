use scriptsaber_abi::{TrailFrame, TrailProjection, TrailSection};
use std::sync::Arc;

use scriptsaber_geometry::trail::{
    MAX_TRAIL_SAMPLES, MAX_TRAIL_SECTIONS, TrailGeometryError, TrailHistorySample, TrailSettings,
    TrailState, sample_frame_color, sample_trail_color, update_trail_geometry,
};
use scriptsaber_model::{
    BladeColor, FrameHand, FramePaint, FrameProgram, SaberAdjustments, TrailColor, TrailDefinition,
    TrailKind, TrailSample,
};

use crate::{RenderTrail, Rotation, SaberView, SwingCycle, TrailVertex};

const SWING_SAMPLE_INTERVAL_S: f64 = 1.0 / 120.0;
const SWING_MAX_SAMPLES: usize = 240;

pub const HANDS: [FrameHand; 2] = [FrameHand::Left, FrameHand::Right];

/// Paint for a displayed slot. The tuple contains the target (0 for a mesh,
/// 1 for a trail), its index, and the evaluated paint.
pub type ContentPaint = (u32, u32, FramePaint);

#[derive(PartialEq)]
pub struct FrameBindings {
    pub program: Arc<FrameProgram>,
    pub meshes: Vec<Option<usize>>,
    pub trails: Vec<Option<usize>>,
}

#[derive(PartialEq)]
pub struct SaberTrail {
    pub definition: TrailDefinition,
    pub length_scale: f32,
    pub duration_scale: f32,
    pub opacity_scale: f32,
}

impl SaberTrail {
    pub fn new(trail: &TrailDefinition, adjust: SaberAdjustments) -> Self {
        Self {
            definition: trail.clone(),
            length_scale: adjust.length,
            duration_scale: adjust.trail_length,
            opacity_scale: adjust.trail_opacity,
        }
    }

    pub fn preview_settings(&self, blade_length: f64) -> TrailSettings {
        let trail = &self.definition;
        if trail.kind == TrailKind::Stock {
            return TrailSettings {
                kind: TrailKind::Plane as u32,
                top: blade_length as f32,
                duration: trail.duration * self.duration_scale,
                opacity: (trail.opacity * self.opacity_scale).min(1.0),
                ..TrailSettings::default()
            };
        }
        TrailSettings {
            kind: trail.kind as u32,
            bottom: trail.bottom,
            top: trail.top,
            z: trail.z,
            duration: trail.duration,
            opacity: trail.opacity,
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
        let trail = &self.definition;
        if !trail.visible {
            return None;
        }
        let settings = self.preview_settings(blade_length);
        let paint = paint.unwrap_or(&trail.color);
        let duration = f64::from(settings.duration);
        let intervals =
            ((duration / SWING_SAMPLE_INTERVAL_S).ceil() as usize).clamp(1, SWING_MAX_SAMPLES - 1);
        let span = duration.min(intervals as f64 * SWING_SAMPLE_INTERVAL_S);
        let mut state = TrailState::default();
        let mut history = vec![TrailHistorySample::default(); MAX_TRAIL_SAMPLES];
        let mut sections = vec![TrailSection::default(); MAX_TRAIL_SECTIONS];
        let mut count = 0;
        for step in 0..=intervals {
            let relative = span * step as f64 / intervals as f64;
            let theta_deg = cycle.angle_deg(relative - span);
            let axis = Rotation::new([
                saber.rotation_deg[0] + theta_deg,
                saber.rotation_deg[1],
                saber.rotation_deg[2],
            ])
            .apply([0.0, 0.0, 1.0]);
            count = update_trail_geometry(
                &mut state,
                &mut history,
                TrailFrame {
                    time: relative as f32,
                    bottom: [0.0; 3],
                    tip: axis.map(|v| v as f32),
                },
                settings,
                TrailProjection::default(),
                &mut sections,
            )
            .ok()?;
        }
        let mut vertices = Vec::with_capacity(count * 2);
        let mut indices = Vec::new();
        for section in &sections[..count] {
            let sample = sample_trail_color(paint, section.age, player_color, trail.emission);
            let base = vertices.len() as u32;
            if section.joins_previous != 0 && base >= 2 {
                indices.extend_from_slice(&[base - 2, base - 1, base, base, base - 1, base + 1]);
            }
            for (point, sign) in [(section.first, -1.0), (section.second, 1.0)] {
                vertices.push(TrailVertex {
                    position_m: std::array::from_fn(|i| f64::from(point[i]) + saber.position_m[i]),
                    direction: section.direction,
                    half_width_m: if trail.kind == TrailKind::Line {
                        sign * trail.width * 0.5
                    } else {
                        0.0
                    },
                    color_srgb: sample.color_srgb,
                    bloom_alpha: sample.bloom_alpha,
                    intensity: section.intensity,
                });
            }
        }
        if indices.is_empty() {
            return None;
        }
        Some(RenderTrail {
            name: trail.name.clone(),
            kind: trail.kind,
            blend: trail.blend,
            order: 0,
            emission: trail.emission,
            vertices,
            indices,
        })
    }

    pub fn colors<'a>(
        &'a self,
        paint: Option<FramePaint>,
        player: [u8; 3],
        ages: &'a [f32],
    ) -> impl ExactSizeIterator<Item = TrailSample> + 'a {
        let trail = &self.definition;
        ages.iter().map(move |&age| match &paint {
            Some(paint) => sample_frame_color(paint, age, player, trail.emission),
            None => sample_trail_color(&trail.color, age, player, trail.emission),
        })
    }
}

pub fn trail_frame_paint(paints: &[ContentPaint], index: u32) -> Option<FramePaint> {
    paints
        .iter()
        .rfind(|&&(target, trail, _)| target == scriptsaber_abi::PAINT_TRAIL && trail == index)
        .map(|&(_, _, paint)| paint)
}

pub fn trail_paint(paints: &[ContentPaint], index: u32) -> Option<TrailColor> {
    trail_frame_paint(paints, index)
        .as_ref()
        .map(frame_trail_color)
}

pub(crate) fn frame_trail_color(paint: &FramePaint) -> TrailColor {
    match paint {
        FramePaint::Solid(color) => TrailColor::Solid(BladeColor::FixedSrgb(*color)),
        FramePaint::Gradient(gradient) => TrailColor::Gradient(gradient.stops().to_vec()),
    }
}

#[derive(Default, Clone)]
struct TrailBuffer {
    state: TrailState,
    poses: Vec<TrailHistorySample>,
}

#[derive(Default)]
pub struct TrailPlayback {
    poses: Vec<[TrailBuffer; 2]>,
    geometry_scratch: Vec<TrailSection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailPlaybackError {
    InvalidArgument,
    NotFound,
}

impl TrailPlayback {
    pub fn replace(&mut self, trails: &[SaberTrail], previous: Option<&[SaberTrail]>) {
        let mut poses = vec![Default::default(); trails.len()];
        if let Some(previous) = previous {
            for (((new, old), slot), previous_slot) in trails
                .iter()
                .zip(previous)
                .zip(&mut poses)
                .zip(&mut self.poses)
            {
                if new == old {
                    std::mem::swap(slot, previous_slot);
                }
            }
        }
        let mut capacity = 0;
        for (trail, hands) in trails.iter().zip(&mut poses) {
            if trail.definition.visible && trail.definition.kind != TrailKind::Stock {
                capacity = MAX_TRAIL_SECTIONS;
                for hand in hands {
                    hand.poses
                        .resize(MAX_TRAIL_SAMPLES, TrailHistorySample::default());
                }
            }
        }
        self.geometry_scratch
            .resize(capacity, TrailSection::default());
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
        trails: &[SaberTrail],
        slot: (FrameHand, u32),
        frame: TrailFrame,
        projection: TrailProjection,
        capacity: usize,
        commit: bool,
    ) -> Result<Result<&[TrailSection], usize>, TrailPlaybackError> {
        if !projection.width.is_finite()
            || !projection.height.is_finite()
            || !projection.matrix.iter().flatten().all(|v| v.is_finite())
        {
            return Err(TrailPlaybackError::InvalidArgument);
        }
        let (hand, index) = slot;
        let trail = trails
            .get(index as usize)
            .ok_or(TrailPlaybackError::NotFound)?;
        if trail.definition.kind == TrailKind::Stock || !trail.definition.visible {
            return Ok(Ok(&[]));
        }
        let history = &mut self
            .poses
            .get_mut(index as usize)
            .ok_or(TrailPlaybackError::NotFound)?[hand as usize];
        let mut staged;
        let history = if commit {
            history
        } else {
            staged = history.clone();
            &mut staged
        };
        match update_trail_geometry(
            &mut history.state,
            &mut history.poses,
            frame,
            trail.preview_settings(0.0),
            projection,
            &mut self.geometry_scratch[..capacity.min(MAX_TRAIL_SECTIONS)],
        ) {
            Ok(count) => Ok(Ok(&self.geometry_scratch[..count])),
            Err(TrailGeometryError::BufferTooSmall { sections, .. }) => Ok(Err(sections)),
            Err(TrailGeometryError::InvalidArgument) => Err(TrailPlaybackError::InvalidArgument),
        }
    }
}
