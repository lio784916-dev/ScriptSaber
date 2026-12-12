use std::{collections::HashMap, ops::Range, sync::Arc};

use scriptsaber_frame::FrameHistory;
use scriptsaber_geometry::trail::{
    MAX_TRAIL_SAMPLES, MAX_TRAIL_SECTIONS, TrailFrame, TrailHistorySample, TrailProjection,
    TrailSection, TrailSettings, TrailState, sample_trail_color, update_trail_geometry,
};
use scriptsaber_lang::{
    GeometryHalt, GeometryScene, GeometryStep, SceneFrameProgram, SceneHandle, SceneMesh,
    SceneSection,
};
use scriptsaber_model::{
    BladeColor, ColorTexture, FrameEvaluationError, FrameHand, FramePaint, FrameTarget,
    FrameUpdate, MeshMaterial, TextureAxis, TrailBlend, TrailColor, TrailKind,
};
use serde_json::{Value, json};

use crate::authoring::{
    PLAYER_COLORS_SRGB, Rotation, SaberView, Swing, SwingCycle, ViewSettings, editing,
};

use super::{Session, cursor_position, events::EventTimeline, preview::StopRequest};

const SWING_SAMPLE_INTERVAL_S: f64 = 1.0 / 120.0;
const SWING_MAX_SAMPLES: usize = 240;

/// A renderable read of the active Studio preview in saber-local meters.
pub struct RenderScene<'a> {
    pub source: SceneSource,
    /// Left hand, then right hand. Hidden hands retain their meshes for inspection.
    pub hands: [RenderHand<'a>; 2],
    pub swing: Swing,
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
    pub emission: f32,
    pub vertices: Vec<TrailVertex>,
    pub indices: Vec<u32>,
}

pub struct TrailVertex {
    pub position_m: [f64; 3],
    pub direction: [f32; 3],
    pub half_width_m: f32,
    pub color_srgb: [u8; 3],
    pub bloom_alpha: f32,
    pub intensity: f32,
}

pub struct RenderMesh<'a> {
    /// Geometry and static material at the displayed stop.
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
        self.render_scene_with_player_colors(PLAYER_COLORS_SRGB)
    }

    pub(crate) fn render_scene_with_player_colors(
        &self,
        player_colors: [[u8; 3]; 2],
    ) -> RenderScene<'_> {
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
            .and_then(|section| section.handles.first())
            .map(|handle| &steps[handle.step - 1].target);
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
        let [left, right] = evaluate_hands(
            settings,
            frame,
            geometry,
            self.preview_time_s,
            &self.events,
            player_colors,
        );
        let hands = [(0, left), (1, right)].map(|(index, hand)| {
            let meshes = (if index == 0 {
                &displayed.left_meshes[..]
            } else {
                &geometry.meshes[..]
            })
            .iter()
            .zip(&provenance)
            .map(|(mesh, provenance)| RenderMesh {
                mesh,
                base_color_srgb: match mesh.material.color {
                    BladeColor::PlayerColor => player_colors[index],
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
            hands,
            swing: settings.swing,
            frame_program_available: frame.is_some(),
            section: geometry.section.as_ref(),
            section_provenance,
            highlight,
            evaluation_stopped,
        }
    }
}

impl Session {
    pub(crate) fn preview_meshes(&self, hand: FrameHand) -> &[SceneMesh] {
        let displayed = &self.active_preview().displayed;
        match hand {
            FrameHand::Left => &displayed.left_meshes,
            FrameHand::Right => &displayed.geometry.scene.meshes,
        }
    }

    pub(crate) fn preview_paints(
        &self,
        content: &crate::content::SaberContent,
        hand: FrameHand,
        time: f64,
        speed: f32,
    ) -> Result<Vec<crate::content::ContentPaint>, FrameEvaluationError> {
        let Some(frame) = &content.frame else {
            return Ok(Vec::new());
        };
        let history = self.events.frame_history(&frame.program, time)?;
        Ok(
            evaluate_updates(&frame.program, &history, hand, time, speed)?
                .into_iter()
                .filter_map(|update| match update.target {
                    FrameTarget::Mesh(index) => {
                        Some((0, frame.meshes[index]? as u32, update.paint))
                    }
                    FrameTarget::Trail(index) => {
                        let index = frame.trails[index]?;
                        (content.trails[index].info.has_color_override == 0).then_some((
                            1,
                            index as u32,
                            update.paint,
                        ))
                    }
                })
                .collect(),
        )
    }
}

fn evaluate_updates(
    program: &scriptsaber_model::FrameProgram,
    history: &FrameHistory<'_>,
    hand: FrameHand,
    time: f64,
    speed: f32,
) -> Result<Vec<FrameUpdate>, FrameEvaluationError> {
    let mut updates = vec![FrameUpdate::default(); program.update_count()];
    let count = history.evaluate(time.max(0.0), hand, speed, &mut updates)?;
    updates.truncate(count);
    Ok(updates)
}

fn frame_updates(
    frame: &SceneFrameProgram,
    history: &FrameHistory<'_>,
    hand: FrameHand,
    time: f64,
    speed: f32,
) -> Result<FrameUpdates, FrameEvaluationError> {
    let updates = evaluate_updates(&frame.program, history, hand, time, speed)?;
    let mut meshes = HashMap::new();
    let mut trails = HashMap::new();
    for update in updates {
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
    /// The preview at a given time without modifying the session.
    pub fn sample_preview(&self, time_s: f64) -> Value {
        let preview = self.active_preview();
        let geometry = &preview.displayed.geometry.scene;
        let frame = preview.displayed.geometry.frame.as_ref();
        let mut settings = *self.view_settings();
        settings.swing = settings.swing.at_time(time_s);
        let hands = evaluate_hands(
            &settings,
            frame,
            geometry,
            time_s,
            &self.events,
            PLAYER_COLORS_SRGB,
        )
        .map(|hand| {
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

fn evaluate_hands(
    settings: &ViewSettings,
    frame: Option<&SceneFrameProgram>,
    geometry: &GeometryScene,
    time_s: f64,
    events: &EventTimeline,
    player_colors: [[u8; 3]; 2],
) -> [HandEvaluation; 2] {
    let blade_length = blade_length(geometry);
    let history = frame
        .map(|frame| events.frame_history(&frame.program, time_s))
        .transpose();
    let swing = settings.swing;
    let mut hands = std::array::from_fn(|index| {
        let saber = [settings.left, settings.right][index];
        let pose = swing.pose(saber, blade_length);
        let hand = [FrameHand::Left, FrameHand::Right][index];
        let updates = history.as_ref().map_err(Clone::clone).and_then(|history| {
            frame
                .zip(history.as_ref())
                .map(|(frame, history)| frame_updates(frame, history, hand, time_s, pose.speed_mps))
                .transpose()
        });
        let (frame_colors, frame_trail_colors, frame_error) = match updates {
            Ok(Some(updates)) => (Some(updates.meshes), Some(updates.trails), None),
            Ok(None) => (None, None, None),
            Err(error) => (None, None, Some(error)),
        };
        let trails = if let Swing::Playing(cycle) = swing {
            build_trails(
                geometry,
                cycle,
                blade_length,
                player_colors[index],
                saber,
                frame_trail_colors.as_ref(),
            )
        } else {
            Vec::new()
        };
        HandEvaluation {
            pose,
            frame_error,
            frame_colors,
            trails,
        }
    });
    assign_trail_order(&mut hands);
    hands
}

pub(crate) fn blade_length(geometry: &GeometryScene) -> f64 {
    let length = geometry
        .meshes
        .iter()
        .flat_map(|mesh| &mesh.positions_m)
        .map(|position| f64::from(position[2]))
        .fold(f64::NEG_INFINITY, f64::max);
    if length > 0.0 { length } else { 1.0 }
}

fn trail_center(vertices: &[TrailVertex]) -> [f64; 3] {
    let mut minimum = [f64::INFINITY; 3];
    let mut maximum = [f64::NEG_INFINITY; 3];
    for vertex in vertices {
        for axis in 0..3 {
            minimum[axis] = minimum[axis].min(vertex.position_m[axis]);
            maximum[axis] = maximum[axis].max(vertex.position_m[axis]);
        }
    }
    std::array::from_fn(|axis| (minimum[axis] + maximum[axis]) * 0.5)
}

/// Assigns a distant-to-near draw order across both hands. Equal distances keep
/// the left hand first and then the definition order.
fn assign_trail_order(hands: &mut [HandEvaluation; 2]) {
    let mut entries: Vec<(f64, usize, usize)> = Vec::new();
    for (hand_index, hand) in hands.iter().enumerate() {
        for (trail_index, trail) in hand.trails.iter().enumerate() {
            let distance = trail.depth();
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

impl RenderTrail {
    pub(crate) fn depth(&self) -> f64 {
        trail_center(&self.vertices)[0]
    }
}

fn build_trails(
    geometry: &GeometryScene,
    cycle: SwingCycle,
    blade_length: f64,
    player_color: [u8; 3],
    saber: SaberView,
    frame_trail_colors: Option<&HashMap<usize, TrailColor>>,
) -> Vec<RenderTrail> {
    geometry
        .trails
        .iter()
        .zip(&geometry.trail_creation_stops)
        .filter(|(definition, _)| definition.visible())
        .filter_map(|(definition, creation_stop)| {
            crate::content::SaberTrail::new(definition, geometry.adjustments()).ribbon(
                cycle,
                saber,
                blade_length,
                player_color,
                frame_trail_colors
                    .filter(|_| !definition.has_color_override())
                    .and_then(|colors| colors.get(creation_stop)),
            )
        })
        .collect()
}

pub(crate) struct TrailAppearance<'a> {
    pub name: &'a str,
    pub kind: TrailKind,
    pub settings: TrailSettings,
    pub width: f32,
    pub blend: TrailBlend,
    pub emission: f32,
    pub paint: &'a TrailColor,
    pub player_color: [u8; 3],
}

pub(crate) fn build_trail(
    cycle: SwingCycle,
    saber: SaberView,
    appearance: TrailAppearance<'_>,
) -> Option<RenderTrail> {
    let duration = f64::from(appearance.settings.duration);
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
            appearance.settings,
            TrailProjection::default(),
            &mut sections,
        )
        .ok()?;
    }
    let mut vertices = Vec::with_capacity(count * 2);
    let mut indices = Vec::new();
    for section in &sections[..count] {
        let sample = sample_trail_color(
            appearance.paint,
            section.age,
            appearance.player_color,
            appearance.emission,
        );
        let base = vertices.len() as u32;
        if section.joins_previous != 0 && base >= 2 {
            indices.extend_from_slice(&[base - 2, base - 1, base, base, base - 1, base + 1]);
        }
        for (point, sign) in [(section.first, -1.0), (section.second, 1.0)] {
            vertices.push(TrailVertex {
                position_m: std::array::from_fn(|i| f64::from(point[i]) + saber.position_m[i]),
                direction: section.direction,
                half_width_m: if appearance.kind == TrailKind::Line {
                    sign * appearance.width * 0.5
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
        name: appearance.name.to_owned(),
        kind: appearance.kind,
        blend: appearance.blend,
        order: 0,
        emission: appearance.emission,
        vertices,
        indices,
    })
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
            "hands": {"left": left.to_json(), "right": right.to_json()},
            "swingPlayback": self.swing.json(),
            "frameProgramAvailable": self.frame_program_available,
            "section": self.section.map(|section| json!({
                "name": self.section_provenance.first().map(|op| op.step.target.as_ref()),
                "axes": section.plane.axes(),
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
        json!({
            "name": self.name, "kind": kind,
            "blend": match self.blend { TrailBlend::Additive => "additive", TrailBlend::Alpha => "alpha" },
            "order": self.order, "emission": self.emission,
            "vertices": self.vertices.iter().map(|v| json!({
                "positionM": v.position_m, "direction": v.direction, "halfWidthM": v.half_width_m,
                "colorSrgb": v.color_srgb, "bloomAlpha": v.bloom_alpha, "intensity": v.intensity,
            })).collect::<Vec<_>>(),
            "indices": self.indices,
        })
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
            "material": material_json(mesh.material, self.base_color_srgb),
            "frameColorSrgb": self.frame_color_srgb,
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

fn material_json(material: MeshMaterial, base_color_srgb: [u8; 3]) -> Value {
    json!({
        "baseColorSource": match material.color {
            BladeColor::PlayerColor => "playerColor",
            BladeColor::FixedSrgb(_) => "fixedSrgb",
        },
        "baseColorSrgb": base_color_srgb,
        "emission": material.emission,
        "metallic": material.metallic,
        "roughness": material.roughness,
        "fresnel": material.fresnel,
        "bloom": material.bloom,
        "unlit": material.unlit,
        "texture": material.texture.map(|texture| match texture {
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
        "normalMap": material.normal_map.map(|normal| json!({
            "scaleM": normal.noise.scale,
            "seed": normal.noise.seed,
            "heightM": normal.height,
        })),
    })
}
