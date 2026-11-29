use std::ops::Range;

use crate::{MeshDefinition, MeshKind, build_mesh, extrusion::SectionPoint};

use super::{Diagnostic, Parser, parser};

/// The geometry visible just after a selected static operation.
#[derive(Debug, PartialEq)]
pub struct GeometryScene {
    /// The path outline when the selected operation is part of a section.
    pub section: Option<SceneSection>,
    /// Surviving meshes in source creation order, including the selected operation.
    pub meshes: Vec<SceneMesh>,
}

/// The sampled outline and source controls of the active path.
#[derive(Debug, PartialEq)]
pub struct SceneSection {
    /// XY outline points in meters. A closed outline omits a duplicate endpoint.
    pub points_m: Vec<[f32; 2]>,
    pub closed: bool,
    pub handles: Vec<SceneHandle>,
}

/// A mesh in saber coordinates with movement applied.
#[derive(Debug, PartialEq)]
pub struct SceneMesh {
    /// The qualified name, such as `blade.guide`.
    pub name: String,
    pub positions_m: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// An explicitly supplied point in a section operation.
#[derive(Debug, PartialEq)]
pub struct SceneHandle {
    /// One-based geometry step that owns the point.
    pub step: usize,
    /// The point's role in the call, such as `control1`.
    pub role: String,
    pub position_m: [f32; 2],
    /// Byte ranges of editable XY numeric literals in the original input.
    /// Each range includes any sign and ends just before the length unit.
    pub coordinates: [Option<Range<usize>>; 2],
}

/// Validates a complete source and evaluates the scene at a geometry step.
/// Step 0 returns an empty scene. Step numbers match [`super::geometry_steps`].
pub fn geometry_scene(bytes: &[u8], stop: usize) -> Result<GeometryScene, Diagnostic> {
    let mut parser = parser(bytes)?;
    parser.scene = Some(SceneCapture {
        stop,
        step: 0,
        result: GeometryScene {
            section: None,
            meshes: Vec::new(),
        },
    });
    parser.definition()?;
    let capture = parser.scene.take().expect("geometry scene enabled");
    if stop > capture.step {
        return Err(parser.error(
            parser.offset,
            format!(
                "geometry stop {stop} is out of range (0..={})",
                capture.step
            ),
        ));
    }
    Ok(capture.result)
}

pub(super) struct SceneCapture {
    stop: usize,
    step: usize,
    result: GeometryScene,
}

impl SceneCapture {
    fn capture_meshes<'a>(&mut self, meshes: impl IntoIterator<Item = &'a MeshDefinition>) {
        self.result.meshes = meshes
            .into_iter()
            .map(|definition| {
                let block = match definition.kind() {
                    MeshKind::Blade => "blade",
                    MeshKind::Grip => "grip",
                };
                let mesh = build_mesh(definition);
                SceneMesh {
                    name: format!("{block}.{}", definition.name()),
                    positions_m: mesh.positions,
                    indices: mesh.indices,
                }
            })
            .collect();
    }
}

pub(super) struct ScenePoint {
    pub(super) position_m: [f32; 2],
    pub(super) coordinates: [Option<Range<usize>>; 2],
}

impl Parser<'_> {
    pub(super) fn record_scene_meshes(
        &mut self,
        meshes: &[MeshDefinition],
        current: Option<&MeshDefinition>,
    ) {
        if let Some(capture) = &mut self.scene {
            capture.step += 1;
            if capture.step == capture.stop {
                capture.capture_meshes(meshes.iter().chain(current));
            }
        }
    }

    pub(super) fn record_scene_section(
        &mut self,
        meshes: &[MeshDefinition],
        section: &[SectionPoint],
        closed: bool,
        handles: &mut Vec<SceneHandle>,
        new_handles: impl IntoIterator<Item = (&'static str, ScenePoint)>,
    ) {
        if let Some(capture) = &mut self.scene {
            capture.step += 1;
            if capture.step <= capture.stop {
                handles.extend(new_handles.into_iter().map(|(role, point)| SceneHandle {
                    step: capture.step,
                    role: role.into(),
                    position_m: point.position_m,
                    coordinates: point.coordinates,
                }));
            }
            if capture.step == capture.stop {
                capture.capture_meshes(meshes);
                capture.result.section = Some(SceneSection {
                    points_m: section.iter().map(|point| point.position).collect(),
                    closed,
                    handles: std::mem::take(handles),
                });
            }
        }
    }
}
