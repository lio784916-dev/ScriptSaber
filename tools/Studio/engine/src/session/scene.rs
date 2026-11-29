use std::{collections::HashMap, ops::Range, sync::Arc};

use scriptsaber_core::{
    BladeColor, ColorTexture, FrameColor, FrameEvaluationError, GeometryHalt, GeometryStep,
    SceneFrameProgram, SceneHandle, SceneMesh, SceneSection, Surface, TextureAxis,
};
use serde_json::{Value, json};

use crate::{Camera, SaberView, editing};

use super::{Session, cursor_position, preview::StopRequest};

const PLAYER_COLORS_SRGB: [[u8; 3]; 2] = [[255, 50, 65], [45, 127, 255]];

/// A renderable read of the active Studio preview in saber-local meters.
pub struct RenderScene<'a> {
    pub source: SceneSource,
    pub camera: Camera,
    /// Left hand, then right hand. Hidden hands retain their meshes for inspection.
    pub hands: [RenderHand<'a>; 2],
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
    pub meshes: Vec<RenderMesh<'a>>,
    /// On failure the hand uses its static colors.
    pub frame_error: Option<FrameEvaluationError>,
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
        let hands = std::array::from_fn(|index| {
            let pose = [settings.left, settings.right][index];
            let colors = frame
                .filter(|_| settings.frame_enabled)
                .map(|frame| frame_colors(frame, pose.speed_mps))
                .transpose();
            let (colors, frame_error) = match colors {
                Ok(colors) => (colors, None),
                Err(error) => (None, Some(error)),
            };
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
                    frame_color_srgb: colors
                        .as_ref()
                        .and_then(|colors| colors.get(&mesh.creation_stop).copied()),
                    provenance: provenance.clone(),
                })
                .collect();
            RenderHand {
                pose,
                meshes,
                frame_error,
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
            camera: settings.camera,
            hands,
            frame_enabled: settings.frame_enabled,
            frame_program_available: frame.is_some(),
            section: geometry.section.as_ref(),
            section_provenance,
            highlight,
            evaluation_stopped,
        }
    }
}

fn frame_colors(
    frame: &SceneFrameProgram,
    speed_mps: f32,
) -> Result<HashMap<usize, [u8; 3]>, FrameEvaluationError> {
    let mut updates = vec![FrameColor::default(); frame.program.update_count()];
    let count = frame.program.evaluate(speed_mps, &mut updates)?;
    Ok(updates[..count]
        .iter()
        .map(|update| {
            (
                frame.target_creation_stops[update.mesh_index],
                update.color_srgb,
            )
        })
        .collect())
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
            "frameError": self.frame_error.map(|error| error.to_string()),
            "meshes": self.meshes.iter().map(RenderMesh::to_json).collect::<Vec<_>>(),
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
