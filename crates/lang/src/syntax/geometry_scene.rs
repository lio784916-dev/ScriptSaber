use std::{collections::HashMap, ops::Range, sync::Arc};

use crate::lexical::{missing_before_statement, token_span};
use scriptsaber_geometry::{SectionPoint, build_mesh};
use scriptsaber_model::{
    FrameProgram, MeshDefinition, MeshKind, MeshMaterial, MeshSource, ParticleEmitterDefinition,
    SaberAdjustments, TrailDefinition,
};

use super::{
    Diagnostic, GeometryOperation, GeometryStep, Parser,
    geometry_steps::{GeometryTrace, qualified_name},
    parser,
};

/// The geometry visible just after a selected static operation.
#[derive(Debug, PartialEq)]
pub struct GeometryScene {
    /// The outline of the selected path or lathe operation.
    pub section: Option<SceneSection>,
    /// Surviving meshes in source creation order, including the selected operation.
    pub meshes: Vec<SceneMesh>,
    /// Trail definitions surviving immediately after the selected operation,
    /// in source creation order.
    pub trails: Vec<TrailDefinition>,
    /// One-based creation steps parallel to `trails`.
    pub trail_creation_stops: Vec<usize>,
    adjustments: SaberAdjustments,
}

impl GeometryScene {
    /// Returns the source adjustments, including scales for stock trail renderers.
    pub fn adjustments(&self) -> SaberAdjustments {
        self.adjustments
    }
}

/// The sampled outline and any source controls of the active section.
#[derive(Debug, PartialEq)]
pub struct SceneSection {
    /// Outline coordinates in meters, in the order of the plane's axes.
    pub points_m: Vec<[f32; 2]>,
    pub plane: SectionPlane,
    pub closed: bool,
    pub handles: Vec<SceneHandle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionPlane {
    Xy,
    Rz,
}

impl SectionPlane {
    pub fn axes(self) -> [char; 2] {
        match self {
            Self::Xy => ['X', 'Y'],
            Self::Rz => ['R', 'Z'],
        }
    }
}

/// A mesh in saber coordinates with static transforms applied.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneMesh {
    pub kind: MeshKind,
    /// The qualified name, such as `blade.guide`.
    pub name: String,
    /// One-based creation step, unique even if this name was previously deleted.
    pub creation_stop: usize,
    /// Positions after static transforms. These are the object-space noise inputs.
    pub positions_m: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material: MeshMaterial,
    /// Leaf meshes consumed by `merge`, with counts at this evaluation stop.
    pub sources: Vec<MeshSource>,
}

/// A completed frame block and its mesh bindings in the evaluated source.
#[derive(Debug, PartialEq)]
pub struct SceneFrameProgram {
    pub program: FrameProgram,
    /// Maps each mesh index from `program.evaluate` to its unique creation step.
    /// A target is visible only when it occurs among the selected scene's meshes.
    pub target_creation_stops: Vec<usize>,
    /// Maps each trail index from `program.evaluate` to its unique creation step.
    pub trail_target_creation_stops: Vec<usize>,
}

/// An explicitly supplied point in a section operation.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneHandle {
    /// One-based geometry step that owns the point.
    pub step: usize,
    /// The point's role in the call, such as `control1`.
    pub role: String,
    pub position_m: [f32; 2],
    /// Byte ranges of editable numeric literals in the original input.
    /// Each range includes any sign and ends just before the length unit.
    pub coordinates: [Option<Range<usize>>; 2],
    /// Whole point argument, including its parentheses.
    pub argument_span: Range<usize>,
    /// Explicit argument name when written, such as `control1`.
    pub role_span: Option<Range<usize>>,
    /// Source expression and direct-edit information in the plane's coordinate order.
    pub provenance: [CoordinateProvenance; 2],
}

/// The original source corresponding to one evaluated point coordinate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoordinateProvenance {
    /// Whole expression at the argument site in the original UTF-8 input.
    pub expression_span: Range<usize>,
    /// Direct-edit information when the entire expression is a length literal.
    pub editable: Option<EditableCoordinate>,
    /// Shared bindings referred to at the argument site, in source order.
    pub references: Vec<CoordinateReference>,
}

/// A reference from a coordinate expression to a numeric declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoordinateReference {
    /// Span of the binding name in the coordinate expression.
    pub reference_span: Range<usize>,
    /// Span of the binding name in its declaration.
    pub binding_span: Range<usize>,
}

/// The source range and unit of a directly editable coordinate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditableCoordinate {
    /// Signed numeric part in the original UTF-8 input, excluding its unit.
    pub number_span: Range<usize>,
    /// Length unit as written, such as `mm`.
    pub unit: &'static str,
}

/// Evaluated geometry before the first failure in the source, if one occurred.
#[derive(Debug, PartialEq)]
pub struct PartialGeometry {
    /// Completed operations in evaluation order, including any beyond the requested stop.
    pub steps: Vec<GeometryStep>,
    /// References in the successfully read prefix, independent of the requested stop.
    pub texture_references: Vec<super::TextureReference>,
    /// Material declarations and references in the successfully read prefix.
    pub material_references: Vec<super::MaterialReference>,
    /// The operation and diagnostic that halted evaluation, if any.
    pub halt: Option<GeometryHalt>,
    /// The requested stop, capped at the number of completed operations.
    pub displayed_stop: usize,
    /// The scene at `displayed_stop`. Stop 0 is an empty scene.
    pub scene: GeometryScene,
    /// Emitters from the successfully evaluated prefix, indexed by the frame program.
    pub particles: Arc<[ParticleEmitterDefinition]>,
    /// The compiled predicates and handlers for the successfully evaluated prefix.
    pub frame: Option<SceneFrameProgram>,
}

/// The first failure that prevented further evaluation.
#[derive(Debug, PartialEq, Eq)]
pub struct GeometryHalt {
    pub diagnostic: Diagnostic,
    /// Span of the offending token or a zero-width span where a token is missing.
    pub span: Range<usize>,
    /// Operation being read, when one had already been identified.
    pub operation: Option<GeometryOperation>,
    affected_paths: Vec<String>,
}

impl GeometryHalt {
    /// Whether geometry from this qualified path could affect the failure.
    /// A shared vertex budget can depend on any path used to construct live meshes.
    pub fn can_depend_on_path(&self, path: &str) -> bool {
        self.affected_paths.iter().any(|source| source == path)
    }
}

/// Validates a complete source and evaluates the scene at a geometry step.
/// Step 0 returns an empty scene. Step numbers match [`super::geometry_steps`].
pub fn geometry_scene(bytes: &[u8], stop: usize) -> Result<GeometryScene, Diagnostic> {
    let mut parser = parser(bytes)?;
    parser.scene = Some(SceneCapture::new(stop));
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

/// Evaluates a UTF-8 source up to its first error and captures the selected scene.
/// Invalid UTF-8 or input exceeding `scriptsaber_abi::MAX_SOURCE_BYTES` returns a diagnostic.
/// Evaluation errors in a source within these limits are kept in the result.
pub fn evaluate_geometry(
    bytes: &[u8],
    requested_stop: usize,
) -> Result<PartialGeometry, Diagnostic> {
    let mut evaluator = parser(bytes)?;
    evaluator.geometry_trace = Some(GeometryTrace::new(evaluator.offset));
    evaluator.scene = Some(SceneCapture::new(requested_stop));
    let result = evaluator.definition();
    let trace = evaluator
        .geometry_trace
        .take()
        .expect("geometry trace enabled");
    let capture = evaluator.scene.take().expect("geometry scene enabled");
    debug_assert_eq!(trace.steps.len(), capture.step);
    let halt = result.err().map(|diagnostic| {
        let operation = trace.active_operation();
        let span = diagnostic
            .explicit_span()
            .or_else(|| {
                operation.as_ref().and_then(|operation| {
                    if operation.name.is_empty() {
                        Some(operation.name_span.clone())
                    } else {
                        missing_before_statement(
                            evaluator.source,
                            operation.name_span.end,
                            diagnostic.byte_offset,
                        )
                    }
                })
            })
            .unwrap_or_else(|| token_span(evaluator.source, diagnostic.byte_offset));
        let mut affected_paths: Vec<_> = trace
            .failure_paths
            .iter()
            .copied()
            .map(|(kind, path)| qualified_name(kind, path))
            .collect();
        if trace.shared_vertex_budget {
            affected_paths.extend(
                trace
                    .live_mesh_paths
                    .iter()
                    .map(|&(kind, _, path)| (kind, path))
                    .chain(trace.mesh_path)
                    .chain(trace.merged_mesh_paths.iter().copied())
                    .map(|(kind, path)| qualified_name(kind, path)),
            );
        }
        affected_paths.sort_unstable();
        affected_paths.dedup();
        GeometryHalt {
            diagnostic,
            span,
            operation,
            affected_paths,
        }
    });
    let displayed_stop = requested_stop.min(capture.step);
    let scene = if displayed_stop == 0 || displayed_stop == requested_stop {
        capture.result
    } else {
        // Knowing the last successful stop lets us capture just that scene.
        // Repeating evaluation avoids building a copy of the scene at every stop.
        let mut evaluator = parser(bytes)?;
        evaluator.scene = Some(SceneCapture::new(displayed_stop));
        let _ = evaluator.definition();
        evaluator.scene.expect("geometry scene enabled").result
    };
    Ok(PartialGeometry {
        steps: trace.steps,
        texture_references: trace.texture_references,
        material_references: trace.material_references,
        halt,
        displayed_stop,
        scene,
        particles: capture.particles,
        frame: capture.frame,
    })
}

pub(super) struct SceneCapture<'a> {
    stop: usize,
    step: usize,
    result: GeometryScene,
    live_mesh_stops: HashMap<(MeshKind, &'a str), usize>,
    live_trail_stops: HashMap<String, usize>,
    live_trails: Vec<TrailDefinition>,
    particles: Arc<[ParticleEmitterDefinition]>,
    frame: Option<SceneFrameProgram>,
}

impl SceneCapture<'_> {
    fn new(stop: usize) -> Self {
        Self {
            stop,
            step: 0,
            result: GeometryScene {
                section: None,
                meshes: Vec::new(),
                trails: Vec::new(),
                trail_creation_stops: Vec::new(),
                adjustments: SaberAdjustments::default(),
            },
            live_mesh_stops: HashMap::new(),
            live_trail_stops: HashMap::new(),
            live_trails: Vec::new(),
            particles: Arc::default(),
            frame: None,
        }
    }

    fn capture_meshes<'a>(&mut self, meshes: impl IntoIterator<Item = &'a MeshDefinition>) {
        self.result.trail_creation_stops = self
            .live_trails
            .iter()
            .map(|trail| self.live_trail_stops[trail.name()])
            .collect();
        self.result.trails = self.live_trails.clone();
        self.result.meshes = meshes
            .into_iter()
            .map(|definition| {
                let mesh = build_mesh(definition);
                SceneMesh {
                    kind: definition.kind(),
                    name: qualified_name(definition.kind(), definition.name()),
                    creation_stop: self.live_mesh_stops[&(definition.kind(), definition.name())],
                    positions_m: mesh.positions,
                    normals: mesh.normals,
                    uvs: mesh.uvs,
                    indices: mesh.indices,
                    material: definition.material(),
                    sources: definition.sources.clone(),
                }
            })
            .collect();
    }
}

pub(super) struct ScenePoint {
    pub(super) position_m: [f32; 2],
    pub(super) argument_span: Range<usize>,
    pub(super) role_span: Option<Range<usize>>,
    pub(super) provenance: [CoordinateProvenance; 2],
}

impl<'a> Parser<'a> {
    pub(super) fn next_scene_step(&self) -> usize {
        self.scene.as_ref().map_or(0, |capture| capture.step + 1)
    }

    pub(super) fn mark_scene_open_path(&mut self, first_step: usize) {
        if let Some(capture) = &mut self.scene
            && (first_step..=capture.step).contains(&capture.stop)
            && let Some(section) = &mut capture.result.section
        {
            section.plane = SectionPlane::Rz;
        }
    }

    pub(super) fn record_scene_lathe(&mut self, points: &[SectionPoint], handles: &[SceneHandle]) {
        if let Some(capture) = &mut self.scene
            && capture.step == capture.stop
        {
            capture.result.section = Some(SceneSection {
                points_m: points.iter().map(|point| point.position).collect(),
                plane: SectionPlane::Rz,
                closed: false,
                handles: handles.to_vec(),
            });
        }
    }

    pub(super) fn record_scene_adjustments(&mut self) {
        if let Some(capture) = &mut self.scene {
            capture.result.adjustments = self.adjustments;
        }
    }

    pub(super) fn record_scene_mesh_created(&mut self, kind: MeshKind, name: &'a str) {
        if let Some(capture) = &mut self.scene {
            capture
                .live_mesh_stops
                .insert((kind, name), capture.step + 1);
        }
    }

    pub(super) fn record_scene_mesh_deleted(&mut self, kind: MeshKind, name: &'a str) {
        if let Some(capture) = &mut self.scene {
            capture.live_mesh_stops.remove(&(kind, name));
        }
    }

    pub(super) fn record_scene_frame(
        &mut self,
        meshes: &[MeshDefinition],
        trails: &[TrailDefinition],
        particles: &[ParticleEmitterDefinition],
        program: Option<&FrameProgram>,
    ) {
        if let Some(capture) = &mut self.scene {
            capture.particles = Arc::from(particles);
            capture.frame = program.map(|program| SceneFrameProgram {
                program: program.clone(),
                target_creation_stops: meshes
                    .iter()
                    .map(|mesh| capture.live_mesh_stops[&(mesh.kind(), mesh.name())])
                    .collect(),
                trail_target_creation_stops: trails
                    .iter()
                    .map(|trail| capture.live_trail_stops[trail.name()])
                    .collect(),
            });
        }
    }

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

    pub(super) fn record_scene_trail(
        &mut self,
        meshes: &[MeshDefinition],
        trails: &[TrailDefinition],
    ) {
        if let Some(capture) = &mut self.scene {
            capture.live_trails = trails.to_vec();
            capture.step += 1;
            let step = capture.step;
            capture
                .live_trail_stops
                .retain(|name, _| trails.iter().any(|trail| trail.name() == name));
            for trail in trails {
                capture
                    .live_trail_stops
                    .entry(trail.name().to_owned())
                    .or_insert(step);
            }
            if capture.step == capture.stop {
                capture.capture_meshes(meshes);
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
                    coordinates: std::array::from_fn(|axis| {
                        point.provenance[axis]
                            .editable
                            .as_ref()
                            .map(|source| source.number_span.clone())
                    }),
                    argument_span: point.argument_span,
                    role_span: point.role_span,
                    provenance: point.provenance,
                }));
            }
            if capture.step == capture.stop {
                capture.capture_meshes(meshes);
                capture.result.section = Some(SceneSection {
                    points_m: section.iter().map(|point| point.position).collect(),
                    plane: SectionPlane::Xy,
                    closed,
                    handles: std::mem::take(handles),
                });
            }
        }
    }
}
