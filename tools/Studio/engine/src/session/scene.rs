use std::{collections::HashMap, ops::Range, sync::Arc};

use scriptsaber_core::{
    BladeColor, ColorTexture, FrameEvaluationError, FramePaint, FrameTarget, FrameUpdate,
    GeometryHalt, GeometryScene, GeometryStep, SceneFrameProgram, SceneHandle, SceneMesh,
    SceneSection, Surface, TextureAxis, TrailBlend, TrailColor, TrailKind,
};
use serde_json::{Value, json};

use crate::{Camera, Rotation, SaberView, Swing, ViewSettings, editing};

use super::{Session, cursor_position, preview::StopRequest};

const PLAYER_COLORS_SRGB: [[u8; 3]; 2] = [[255, 50, 65], [45, 127, 255]];
const SWING_ANGLE_DEG: f64 = 120.0;
const SWING_SAMPLE_INTERVAL_S: f64 = 1.0 / 120.0;
const SWING_MAX_SAMPLES: usize = 240;

/// A renderable read of the active Studio preview in saber-local meters.
pub struct RenderScene<'a> {
    pub source: SceneSource,
    pub camera: Camera,
    /// Left hand, then right hand. Hidden hands retain their meshes for inspection.
    pub hands: [RenderHand<'a>; 2],
    pub swing: Swing,
    pub frame_enabled: bool,
    pub frame_program_available: bool,
    pub section: Option<&'a SceneSection>,
    pub section_provenance: Vec<SceneOperation<'a>>,
    pub highlight: Option<SceneOperation<'a>>,
    /// The failure in the editing source, which may belong to a different version.
    pub evaluation_stopped: Option<SceneHalt<'a>>,
}

/// Revision and stop identifiers for interpreting the source ranges in a scene.
pub struct SceneSource {
    pub displayed_revision: u64,
    pub current_revision: u64,
    pub draft_revision: Option<u64>,
    pub stop: usize,
    pub total_steps: usize,
    pub requested_stop: usize,
    pub requested_revision: u64,
    pub stale: bool,
    pub stop_reset_reason: Option<&'static str>,
    /// The editing cursor in the displayed source, when both use the same revision.
    pub cursor_byte_offset: Option<usize>,
}

/// A completed source operation contributing to the scene.
#[derive(Clone, Copy)]
pub struct SceneOperation<'a> {
    pub revision: u64,
    pub stop: usize,
    pub step: &'a GeometryStep,
}

/// A source failure encountered while evaluating the current edit.
pub struct SceneHalt<'a> {
    pub revision: u64,
    pub line: usize,
    pub column: usize,
    pub halt: &'a GeometryHalt,
}

pub struct RenderHand<'a> {
    pub pose: SaberView,
    /// The configured view settings, independent of the swing time.
    pub configured_pose: SaberView,
    pub meshes: Vec<RenderMesh<'a>>,
    /// On failure the hand uses its static colors.
    pub frame_error: Option<FrameEvaluationError>,
    /// Swing ribbons sampled from the trail definitions at the displayed time.
    pub trails: Vec<RenderTrail>,
}

/// A sampled trail ribbon in preview space.
pub struct RenderTrail {
    pub name: String,
    pub kind: TrailKind,
    pub blend: TrailBlend,
    /// Distant-to-near draw order across both hands.
    pub order: u32,
    pub colors_srgb: Vec<[u8; 3]>,
    pub emission: f32,
    pub bloom_alphas: Vec<f32>,
    pub intensity: Vec<f64>,
    pub points: TrailPoints,
}

pub enum TrailPoints {
    Ribbon {
        bottom_m: Vec<[f64; 3]>,
        top_m: Vec<[f64; 3]>,
    },
    Line {
        center_m: Vec<[f64; 3]>,
        width_m: f64,
    },
}

pub struct RenderMesh<'a> {
    /// Geometry, static material and surface at the displayed stop.
    pub mesh: &'a SceneMesh,
    pub base_color_srgb: [u8; 3],
    pub frame_color_srgb: Option<[u8; 3]>,
    /// Construction and subsequent static operations during this mesh's lifetime.
    pub provenance: Arc<[SceneOperation<'a>]>,
}

impl RenderMesh<'_> {
    /// The effective sRGB color before surface effects and emission.
    pub fn color_srgb(&self) -> [u8; 3] {
        self.frame_color_srgb.unwrap_or(self.base_color_srgb)
    }
}

impl Session {
    /// Reads the exact geometry displayed by the preview, including stale and draft views.
    pub fn render_scene(&self) -> RenderScene<'_> {
        let preview = self.active_preview();
        let displayed = &preview.displayed;
        let revision = displayed.revision;
        let stop = displayed.stop();
        let steps = &displayed.geometry.steps[..stop];
        let geometry = &displayed.geometry.scene;
        let operation = |index, step| SceneOperation {
            revision,
            stop: index + 1,
            step,
        };
        let highlight = steps.last().map(|step| operation(stop - 1, step));
        let mut mesh_operations: HashMap<_, _> = geometry
            .meshes
            .iter()
            .map(|mesh| (mesh.name.as_str(), (mesh.creation_stop, Vec::new())))
            .collect();
        let mut section_provenance = Vec::new();
        let section_target = geometry
            .section
            .as_ref()
            .and_then(|_| highlight.map(|op| &op.step.target));
        for (index, step) in steps.iter().enumerate() {
            let target = step.target.as_ref();
            if let Some((creation_stop, operations)) = mesh_operations.get_mut(target)
                && index + 1 >= *creation_stop
            {
                operations.push(operation(index, step));
            }
            // The trace shares the target Arc across calls on the same binding.
            if section_target.is_some_and(|section| Arc::ptr_eq(section, &step.target)) {
                section_provenance.push(operation(index, step));
            }
        }
        let provenance: Vec<Arc<[_]>> = geometry
            .meshes
            .iter()
            .map(|mesh| {
                let (_, operations) = mesh_operations.remove(mesh.name.as_str()).unwrap();
                operations.into()
            })
            .collect();
        let frame = displayed.geometry.frame.as_ref();
        let settings = self.view_settings();
        let blade_length = blade_length(geometry);
        let swing_time = settings.swing.enabled.then_some(settings.swing.time_s);
        let mut hands = std::array::from_fn(|index| {
            let hand = evaluate_hand(index, settings, frame, geometry, swing_time, blade_length);
            let meshes = geometry
                .meshes
                .iter()
                .zip(&provenance)
                .map(|(mesh, provenance)| RenderMesh {
                    mesh,
                    base_color_srgb: match mesh.material.color {
                        BladeColor::PlayerColor => PLAYER_COLORS_SRGB[index],
                        BladeColor::FixedSrgb(color) => color,
                    },
                    frame_color_srgb: hand
                        .frame_colors
                        .as_ref()
                        .and_then(|colors| colors.get(&mesh.creation_stop).copied()),
                    provenance: provenance.clone(),
                })
                .collect();
            RenderHand {
                pose: hand.pose,
                configured_pose: [settings.left, settings.right][index],
                meshes,
                frame_error: hand.frame_error,
                trails: hand.trails,
            }
        });
        assign_trail_order(&mut hands, settings.camera);
        let (requested_revision, stop_reset_reason) = match &preview.request {
            StopRequest::Operation(anchor) => (anchor.origin.revision, None),
            StopRequest::Zero(reason) => (preview.current.revision, reason.map(|r| r.reason())),
        };
        let stale = preview.is_stale();
        let evaluation_stopped = preview.current.geometry.halt.as_ref().map(|halt| {
            let (line, column) = cursor_position(&preview.current.text, halt.span.start);
            SceneHalt {
                revision: preview.current.revision,
                line,
                column,
                halt,
            }
        });
        RenderScene {
            source: SceneSource {
                displayed_revision: revision,
                current_revision: self.revision,
                draft_revision: self.draft().map(|draft| draft.preview.current.revision),
                stop,
                total_steps: displayed.geometry.steps.len(),
                requested_stop: preview.requested_stop(),
                requested_revision,
                stale,
                stop_reset_reason,
                cursor_byte_offset: (!stale).then(|| self.editing_cursor_offset()),
            },
            camera: settings.camera,
            hands,
            swing: settings.swing,
            frame_enabled: settings.frame_enabled,
            frame_program_available: frame.is_some(),
            section: geometry.section.as_ref(),
            section_provenance,
            highlight,
            evaluation_stopped,
        }
    }
}

fn frame_updates(
    frame: &SceneFrameProgram,
    speed_mps: f32,
) -> Result<FrameUpdates, FrameEvaluationError> {
    let mut updates = vec![FrameUpdate::default(); frame.program.update_count()];
    let count = frame.program.evaluate(speed_mps, &mut updates)?;
    let mut meshes = HashMap::new();
    let mut trails = HashMap::new();
    for update in &updates[..count] {
        match update.target {
            FrameTarget::Mesh(index) => {
                if let FramePaint::Solid(color) = update.paint {
                    meshes.insert(frame.target_creation_stops[index], color);
                }
            }
            FrameTarget::Trail(index) => {
                let paint = match update.paint {
                    FramePaint::Solid([red, green, blue]) => {
                        TrailColor::Solid(BladeColor::FixedSrgb([red, green, blue]))
                    }
                    FramePaint::Gradient(gradient) => {
                        TrailColor::Gradient(gradient.stops().to_vec())
                    }
                };
                trails.insert(frame.trail_target_creation_stops[index], paint);
            }
        }
    }
    Ok(FrameUpdates { meshes, trails })
}

impl Session {
    /// The swing frame at a given time without modifying the session.
    pub fn motion(&self, time_s: f64) -> Value {
        let preview = self.active_preview();
        let geometry = &preview.displayed.geometry.scene;
        let frame = preview.displayed.geometry.frame.as_ref();
        let settings = self.view_settings();
        let blade_length = blade_length(geometry);
        let swing_time = settings.swing.enabled.then_some(time_s);
        let hands: [Value; 2] = std::array::from_fn(|index| {
            let hand = evaluate_hand(index, settings, frame, geometry, swing_time, blade_length);
            let frame_colors: Vec<_> = geometry
                .meshes
                .iter()
                .filter_map(|mesh| {
                    let color = hand
                        .frame_colors
                        .as_ref()
                        .and_then(|colors| colors.get(&mesh.creation_stop))?;
                    Some(json!({"creationStop": mesh.creation_stop, "colorSrgb": color}))
                })
                .collect();
            json!({
                "pose": hand.pose.json(),
                "frameColors": frame_colors,
                "frameError": hand.frame_error.map(|error| error.to_string()),
                "trails": hand.trails.iter().map(RenderTrail::to_json).collect::<Vec<_>>(),
            })
        });
        json!({
            "timeS": time_s,
            "hands": {"left": hands[0], "right": hands[1]},
        })
    }
}

struct HandEvaluation {
    pose: SaberView,
    frame_error: Option<FrameEvaluationError>,
    frame_colors: Option<HashMap<usize, [u8; 3]>>,
    trails: Vec<RenderTrail>,
}

struct FrameUpdates {
    meshes: HashMap<usize, [u8; 3]>,
    trails: HashMap<usize, TrailColor>,
}

fn evaluate_hand(
    index: usize,
    settings: &ViewSettings,
    frame: Option<&SceneFrameProgram>,
    geometry: &GeometryScene,
    swing_time: Option<f64>,
    blade_length: f64,
) -> HandEvaluation {
    let saber = [settings.left, settings.right][index];
    let (pose, speed_mps) = match swing_time {
        Some(time) => {
            let (theta_deg, angular_rad_s) = swing_angle(time, settings.swing.ebpm);
            let mut pose = saber;
            pose.rotation_deg[0] += theta_deg;
            pose.speed_mps = (blade_length * angular_rad_s.abs()) as f32;
            (pose, pose.speed_mps)
        }
        None => (saber, saber.speed_mps),
    };
    let updates = frame
        .filter(|_| settings.frame_enabled)
        .map(|frame| frame_updates(frame, speed_mps))
        .transpose();
    let (frame_colors, frame_trail_colors, frame_error) = match updates {
        Ok(Some(updates)) => (Some(updates.meshes), Some(updates.trails), None),
        Ok(None) => (None, None, None),
        Err(error) => (None, None, Some(error)),
    };
    let trails = swing_time.map_or_else(Vec::new, |time| {
        build_trails(
            geometry,
            time,
            settings.swing.ebpm,
            blade_length,
            index,
            saber,
            frame_trail_colors.as_ref(),
        )
    });
    HandEvaluation {
        pose,
        frame_error,
        frame_colors,
        trails,
    }
}

fn blade_length(geometry: &GeometryScene) -> f64 {
    let length = geometry
        .meshes
        .iter()
        .flat_map(|mesh| &mesh.positions_m)
        .map(|position| f64::from(position[2]))
        .fold(f64::NEG_INFINITY, f64::max);
    if length > 0.0 { length } else { 1.0 }
}

fn camera_position(camera: Camera) -> [f64; 3] {
    let (sy, cy) = camera.yaw_deg.to_radians().sin_cos();
    let (sp, cp) = camera.pitch_deg.to_radians().sin_cos();
    std::array::from_fn(|axis| {
        let toward_viewer = [-cp * cy, sp, -cp * sy][axis];
        toward_viewer.mul_add(camera.distance_m, camera.target_m[axis])
    })
}

fn trail_center(points: &TrailPoints) -> [f64; 3] {
    let mut minimum = [f64::INFINITY; 3];
    let mut maximum = [f64::NEG_INFINITY; 3];
    let mut include = |point: &[f64; 3]| {
        for (axis, value) in point.iter().enumerate() {
            minimum[axis] = minimum[axis].min(*value);
            maximum[axis] = maximum[axis].max(*value);
        }
    };
    match points {
        TrailPoints::Ribbon { bottom_m, top_m } => {
            for point in bottom_m.iter().chain(top_m) {
                include(point);
            }
        }
        TrailPoints::Line { center_m, .. } => {
            for point in center_m {
                include(point);
            }
        }
    }
    std::array::from_fn(|axis| {
        if minimum[axis].is_finite() && maximum[axis].is_finite() {
            (minimum[axis] + maximum[axis]) * 0.5
        } else {
            0.0
        }
    })
}

/// Assigns a distant-to-near draw order across both hands. Equal distances keep
/// the left hand first and then the definition order.
fn assign_trail_order(hands: &mut [RenderHand<'_>; 2], camera: Camera) {
    let eye = camera_position(camera);
    let mut entries: Vec<(f64, usize, usize)> = Vec::new();
    for (hand_index, hand) in hands.iter().enumerate() {
        for (trail_index, trail) in hand.trails.iter().enumerate() {
            let center = trail_center(&trail.points);
            let distance = center
                .iter()
                .zip(eye)
                .map(|(value, eye)| (value - eye).powi(2))
                .sum::<f64>();
            entries.push((distance, hand_index, trail_index));
        }
    }
    entries.sort_by(|first, second| {
        second
            .0
            .total_cmp(&first.0)
            .then_with(|| first.1.cmp(&second.1))
            .then_with(|| first.2.cmp(&second.2))
    });
    for (order, (_, hand_index, trail_index)) in entries.into_iter().enumerate() {
        hands[hand_index].trails[trail_index].order = order as u32;
    }
}

fn swing_angle(time_s: f64, ebpm: f64) -> (f64, f64) {
    let period = 60.0 / ebpm;
    let phase = time_s / period;
    let cycle = phase.floor();
    let u = phase - cycle;
    let sweep = (1.0 - (std::f64::consts::PI * u).cos()) / 2.0;
    let half_angle = SWING_ANGLE_DEG / 2.0;
    let theta_deg = if cycle.rem_euclid(2.0) < 1.0 {
        half_angle - SWING_ANGLE_DEG * sweep
    } else {
        -half_angle + SWING_ANGLE_DEG * sweep
    };
    let angular_rad_s = SWING_ANGLE_DEG.to_radians() * std::f64::consts::PI / (2.0 * period)
        * (std::f64::consts::PI * u).sin();
    (theta_deg, angular_rad_s)
}

fn build_trails(
    geometry: &GeometryScene,
    time_s: f64,
    ebpm: f64,
    blade_length: f64,
    hand_index: usize,
    saber: SaberView,
    frame_trail_colors: Option<&HashMap<usize, TrailColor>>,
) -> Vec<RenderTrail> {
    geometry
        .trails
        .iter()
        .zip(&geometry.trail_creation_stops)
        .filter_map(|(definition, creation_stop)| {
            let duration = f64::from(definition.duration_s());
            let count = if duration > 0.0 {
                ((duration / SWING_SAMPLE_INTERVAL_S) + 1e-9).floor() as usize + 1
            } else {
                1
            }
            .min(SWING_MAX_SAMPLES);
            if count < 2 {
                return None;
            }
            let paint = frame_trail_colors
                .and_then(|colors| colors.get(creation_stop))
                .unwrap_or_else(|| definition.color());
            let mut colors_srgb = Vec::with_capacity(count);
            let mut bloom_alphas = Vec::with_capacity(count);
            let mut intensity = Vec::with_capacity(count);
            let mut bottom = Vec::new();
            let mut top = Vec::new();
            let mut center = Vec::new();
            for step in 0..count {
                let sample_time = time_s - step as f64 * SWING_SAMPLE_INTERVAL_S;
                let (theta_deg, _) = swing_angle(sample_time, ebpm);
                let rotation = Rotation::new([
                    saber.rotation_deg[0] + theta_deg,
                    saber.rotation_deg[1],
                    saber.rotation_deg[2],
                ]);
                let point = |z| {
                    let local = rotation.apply([0.0, 0.0, z]);
                    [
                        local[0] + saber.position_m[0],
                        local[1] + saber.position_m[1],
                        local[2] + saber.position_m[2],
                    ]
                };
                let newness = if duration > 0.0 {
                    ((sample_time - (time_s - duration)) / duration).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let age = 1.0 - newness;
                let sample = paint.sample(
                    age as f32,
                    PLAYER_COLORS_SRGB[hand_index],
                    definition.emission(),
                );
                colors_srgb.push(sample.color_srgb);
                bloom_alphas.push(sample.bloom_alpha);
                intensity.push(newness * f64::from(definition.opacity()));
                match definition.kind() {
                    TrailKind::Line => center.push(point(f64::from(definition.z_m()))),
                    TrailKind::Stock => {
                        bottom.push(point(0.0));
                        top.push(point(blade_length));
                    }
                    TrailKind::Plane => {
                        bottom.push(point(f64::from(definition.bottom_m())));
                        top.push(point(f64::from(definition.top_m())));
                    }
                }
            }
            colors_srgb.reverse();
            bloom_alphas.reverse();
            intensity.reverse();
            bottom.reverse();
            top.reverse();
            center.reverse();
            let points = match definition.kind() {
                TrailKind::Line => TrailPoints::Line {
                    center_m: center,
                    width_m: f64::from(definition.width_m()),
                },
                TrailKind::Plane | TrailKind::Stock => TrailPoints::Ribbon {
                    bottom_m: bottom,
                    top_m: top,
                },
            };
            Some(RenderTrail {
                name: definition.name().to_owned(),
                kind: definition.kind(),
                blend: definition.blend(),
                order: 0,
                colors_srgb,
                emission: definition.emission(),
                bloom_alphas,
                intensity,
                points,
            })
        })
        .collect()
}

impl RenderScene<'_> {
    /// JSON view of the same scene consumed by native renderers.
    pub fn to_json(&self) -> Value {
        let [left, right] = &self.hands;
        let source = &self.source;
        json!({
            "source": {
                "displayedRevision": source.displayed_revision,
                "currentRevision": source.current_revision,
                "draftRevision": source.draft_revision,
                "stop": source.stop,
                "totalSteps": source.total_steps,
                "requestedStop": source.requested_stop,
                "requestedRevision": source.requested_revision,
                "stale": source.stale,
                "readOnly": source.stale,
                "stopResetReason": source.stop_reset_reason,
                "cursorByteOffset": source.cursor_byte_offset,
            },
            "camera": self.camera.json(),
            "hands": {"left": left.to_json(), "right": right.to_json()},
            "swing": self.swing.json(),
            "frameEnabled": self.frame_enabled,
            "frameProgramAvailable": self.frame_program_available,
            "section": self.section.map(|section| json!({
                "name": self.highlight.map(|op| op.step.target.as_ref()),
                "pointsM": section.points_m,
                "closed": section.closed,
                "controls": section.handles.iter().map(|handle| control_json(handle, source)).collect::<Vec<_>>(),
                "provenance": self.section_provenance.iter().map(SceneOperation::json).collect::<Vec<_>>(),
            })),
            "highlight": self.highlight.as_ref().map(SceneOperation::json),
            "evaluationStopped": self.evaluation_stopped.as_ref().map(SceneHalt::to_json),
        })
    }
}

impl RenderHand<'_> {
    fn to_json(&self) -> Value {
        json!({
            "pose": self.pose.json(),
            "configuredPose": self.configured_pose.json(),
            "frameError": self.frame_error.map(|error| error.to_string()),
            "meshes": self.meshes.iter().map(RenderMesh::to_json).collect::<Vec<_>>(),
            "trails": self.trails.iter().map(RenderTrail::to_json).collect::<Vec<_>>(),
        })
    }
}

impl RenderTrail {
    fn to_json(&self) -> Value {
        let kind = match self.kind {
            TrailKind::Stock => "stock",
            TrailKind::Plane => "plane",
            TrailKind::Line => "line",
        };
        let mut value = json!({
            "name": self.name,
            "kind": kind,
            "blend": match self.blend {
                TrailBlend::Additive => "additive",
                TrailBlend::Alpha => "alpha",
            },
            "order": self.order,
            "colorsSrgb": self.colors_srgb,
            "emission": self.emission,
            "bloomAlphas": self.bloom_alphas,
            "intensity": self.intensity,
        });
        match &self.points {
            TrailPoints::Ribbon { bottom_m, top_m } => {
                value["bottomM"] = json!(bottom_m);
                value["topM"] = json!(top_m);
            }
            TrailPoints::Line { center_m, width_m } => {
                value["centerM"] = json!(center_m);
                value["widthM"] = json!(width_m);
            }
        }
        value
    }
}

impl RenderMesh<'_> {
    fn to_json(&self) -> Value {
        let mesh = self.mesh;
        json!({
            "name": mesh.name,
            "creationStop": mesh.creation_stop,
            "positionsM": mesh.positions_m,
            "normals": mesh.normals,
            "uvs": mesh.uvs,
            "indices": mesh.indices,
            "baseColorSource": match mesh.material.color {
                BladeColor::PlayerColor => "playerColor",
                BladeColor::FixedSrgb(_) => "fixedSrgb",
            },
            "baseColorSrgb": self.base_color_srgb,
            "frameColorSrgb": self.frame_color_srgb,
            "colorSrgb": self.color_srgb(),
            "emission": mesh.material.emission,
            "surface": mesh.surface.map(surface_json),
            "provenance": self.provenance.iter().map(SceneOperation::json).collect::<Vec<_>>(),
        })
    }
}

impl SceneOperation<'_> {
    fn json(&self) -> Value {
        let step = self.step;
        json!({
            "revision": self.revision,
            "stop": self.stop,
            "line": step.line,
            "column": step.column,
            "target": step.target.as_ref(),
            "operation": step.operation,
            "nameSpan": range_json(self.revision, &step.name_span),
            "callSpan": range_json(self.revision, &step.call_span),
        })
    }
}

impl SceneHalt<'_> {
    fn to_json(&self) -> Value {
        json!({
            "revision": self.revision,
            "range": range_json(self.revision, &self.halt.span),
            "line": self.line,
            "column": self.column,
            "message": self.halt.diagnostic.message,
            "operation": self.halt.operation.as_ref().map(|operation| json!({
                "name": operation.name,
                "nameRange": range_json(self.revision, &operation.name_span),
                "target": operation.target.as_deref(),
            })),
        })
    }
}

fn control_json(handle: &SceneHandle, source: &SceneSource) -> Value {
    let mut control = editing::control(handle);
    control["revision"] = json!(source.displayed_revision);
    control["positionM"] = json!(handle.position_m);
    control["readOnly"] = json!(source.stale || handle.coordinates.iter().all(Option::is_none));
    control
}

fn range_json(revision: u64, range: &Range<usize>) -> Value {
    json!({"revision": revision, "start": range.start, "end": range.end})
}

fn surface_json(surface: Surface) -> Value {
    json!({
        "texture": surface.texture.map(|texture| match texture {
            ColorTexture::Stripes(stripes) => json!({
                "kind": "stripes",
                "axis": match stripes.axis { TextureAxis::U => "u", TextureAxis::V => "v" },
                "repeat": stripes.repeat,
                "colorsSrgb": stripes.colors,
            }),
            ColorTexture::Noise {noise, range} => json!({
                "kind": "noise",
                "scaleM": noise.scale,
                "seed": noise.seed,
                "range": range,
            }),
        }),
        "normalMap": surface.normal_map.map(|normal| json!({
            "scaleM": normal.noise.scale,
            "seed": normal.noise.seed,
            "heightM": normal.height,
        })),
        "matcap": surface.matcap.map(|matcap| json!({
            "colorSrgb": matcap.color,
            "lights": matcap.lights().iter().map(|light| json!({
                "direction": light.direction,
                "cosWidth": light.cos_width,
                "intensity": light.intensity,
                "colorSrgb": light.color,
            })).collect::<Vec<_>>(),
        })),
    })
}
