use std::{collections::HashMap, ops::Range, sync::Arc};

use scriptsaber_geometry::{EvaluatedMeshGeometry, SectionPoint};

use scriptsaber_model::{
    MeshDefinition, MeshKind, MeshMaterial, TextureValue, TrailDefinition, TrailKind,
};

use super::{Diagnostic, Parser, SceneHandle, ScenePoint, SourceLocation, parser};

/// A completed geometry operation. Nested calls precede the operation that uses their result.
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryStep {
    /// One-based line of the operation name.
    pub line: usize,
    /// One-based column in Unicode scalar values, excluding a leading BOM.
    pub column: usize,
    /// The operation name as written, such as `path2`, `move`, or `delete`.
    pub operation: String,
    /// UTF-8 byte span of the operation name in the original input.
    pub name_span: Range<usize>,
    /// UTF-8 byte span from the operation name through its last token.
    pub call_span: Range<usize>,
    /// The binding name, qualified by its block when applicable, such as `blade.body`.
    pub target: Arc<str>,
    /// The resulting change to the target after this operation.
    pub change: GeometryChange,
    /// The material produced or applied by this operation, when applicable.
    pub material: Option<SceneMaterial>,
}

/// The state of the operation's target immediately after evaluation.
#[derive(Clone, Debug, PartialEq)]
pub enum GeometryChange {
    Section {
        /// Sampled outline point count. Closed sections use the validated perimeter.
        points: usize,
        closed: bool,
        /// Minimum and maximum path coordinates, in meters.
        bounds_m: [[f32; 2]; 2],
    },
    Mesh {
        /// Minimum and maximum XYZ coordinates after transformation, in meters.
        bounds_m: [[f32; 3]; 2],
        /// Tip scale for an extrusion, including its default value of 1.
        end_scale: Option<f32>,
    },
    Delete,
    /// A live trail binding created by `let`.
    Trail {
        kind: TrailKind,
        duration_s: f32,
        opacity: f32,
    },
    /// A trail binding removed by `delete`.
    TrailDeleted,
    Particle,
    ParticleDeleted,
    /// A texture constructor or a transformation of a noise pattern.
    Texture(TextureValue),
    /// A standalone material constructor or property update.
    Material,
}

/// A resolved static material and its binding or part name.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneMaterial {
    pub name: Arc<str>,
    pub value: MeshMaterial,
}

/// A resolved material declaration or reference in the source.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialReference {
    pub span: Range<usize>,
    pub material: SceneMaterial,
}

/// A resolved reference to a texture in the source.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureReference {
    pub span: Range<usize>,
    pub name: Arc<str>,
    pub value: TextureValue,
}

/// Validates a complete source and returns its static geometry steps in evaluation order.
/// Invalid input returns the first diagnostic from [`super::open`] and no steps.
pub fn geometry_steps(bytes: &[u8]) -> Result<Vec<GeometryStep>, Diagnostic> {
    let mut parser = parser(bytes)?;
    parser.geometry_trace = Some(GeometryTrace::new(parser.offset));
    parser.definition()?;
    Ok(parser.geometry_trace.expect("geometry trace enabled").steps)
}

/// The source operation being read when prefix evaluation stopped.
#[derive(Debug, PartialEq, Eq)]
pub struct GeometryOperation {
    /// The operation name as written. An unfinished name may be empty.
    pub name: String,
    /// UTF-8 byte span of the operation name in the original input.
    pub name_span: Range<usize>,
    /// The qualified section or mesh name, when the operation has one.
    pub target: Option<Arc<str>>,
}

pub(super) struct GeometryTrace<'a> {
    pub(super) steps: Vec<GeometryStep>,
    pub(super) texture_references: Vec<TextureReference>,
    pub(super) material_references: Vec<MaterialReference>,
    pub(super) material_textures: HashMap<&'a str, usize>,
    offset: usize,
    location: SourceLocation,
    last_target: Option<(MeshKind, &'a str, Arc<str>)>,
    active: Option<ActiveOperation<'a>>,
    pub(super) mesh_path: Option<(MeshKind, &'a str)>,
    pub(super) merged_mesh_paths: Vec<(MeshKind, &'a str)>,
    pub(super) live_mesh_paths: Vec<(MeshKind, &'a str, &'a str)>,
    pub(super) failure_paths: Vec<(MeshKind, &'a str)>,
    pub(super) shared_vertex_budget: bool,
}

pub(super) struct ActiveOperation<'a> {
    offset: usize,
    name: &'a str,
    target: Option<(MeshKind, &'a str)>,
}

impl<'a> GeometryTrace<'a> {
    pub(super) fn new(offset: usize) -> Self {
        Self {
            steps: Vec::new(),
            texture_references: Vec::new(),
            material_references: Vec::new(),
            material_textures: HashMap::new(),
            offset,
            location: SourceLocation::new(),
            last_target: None,
            active: None,
            mesh_path: None,
            merged_mesh_paths: Vec::new(),
            live_mesh_paths: Vec::new(),
            failure_paths: Vec::new(),
            shared_vertex_budget: false,
        }
    }

    pub(super) fn active_operation(&self) -> Option<GeometryOperation> {
        let active = self.active.as_ref()?;
        Some(GeometryOperation {
            name: active.name.into(),
            name_span: active.offset..active.offset + active.name.len(),
            target: active
                .target
                .map(|(kind, name)| qualified_name(kind, name).into()),
        })
    }

    fn push(
        &mut self,
        source: &str,
        call_span: Range<usize>,
        operation: &str,
        (kind, name): (MeshKind, &'a str),
        change: GeometryChange,
    ) {
        let target = match &self.last_target {
            // Calls in a chain refer to the same name token. Compare its source
            // slice identity without scanning or copying a long name each time.
            Some((last_kind, last_name, qualified))
                if kind == *last_kind && std::ptr::eq(name, *last_name) =>
            {
                Arc::clone(qualified)
            }
            _ => {
                let qualified: Arc<str> = qualified_name(kind, name).into();
                self.last_target = Some((kind, name, Arc::clone(&qualified)));
                qualified
            }
        };
        self.push_target(source, call_span, operation, target, change);
    }

    pub(super) fn push_trail(
        &mut self,
        source: &str,
        call_span: Range<usize>,
        operation: &str,
        name: &str,
        change: GeometryChange,
    ) {
        self.push_target(
            source,
            call_span,
            operation,
            format!("trail.{name}").into(),
            change,
        );
    }

    fn push_target(
        &mut self,
        source: &str,
        call_span: Range<usize>,
        operation: &str,
        target: Arc<str>,
        change: GeometryChange,
    ) {
        let location = self.locate(source, call_span.start);
        self.push_at(location, call_span, operation, target, change, None);
    }

    fn locate(&mut self, source: &str, start: usize) -> SourceLocation {
        self.location.advance(&source[self.offset..start]);
        self.offset = start;
        self.location
    }

    fn push_at(
        &mut self,
        location: SourceLocation,
        call_span: Range<usize>,
        operation: &str,
        target: Arc<str>,
        change: GeometryChange,
        material: Option<SceneMaterial>,
    ) {
        self.steps.push(GeometryStep {
            line: location.line,
            column: location.column,
            operation: operation.into(),
            name_span: call_span.start..call_span.start + operation.len(),
            call_span,
            target,
            change,
            material,
        });
        self.active = None;
    }
}

pub(super) fn qualified_name(kind: MeshKind, name: &str) -> String {
    let block = match kind {
        MeshKind::Blade => "blade",
        MeshKind::Grip => "grip",
    };
    format!("{block}.{name}")
}

impl<'a> Parser<'a> {
    pub(super) fn material_location(&mut self, start: usize) -> Option<SourceLocation> {
        self.geometry_trace
            .as_mut()
            .map(|trace| trace.locate(self.source, start))
    }

    pub(super) fn record_material_step(
        &mut self,
        location: Option<SourceLocation>,
        start: usize,
        operation: &str,
        name: Option<&Arc<str>>,
        value: MeshMaterial,
        meshes: &[MeshDefinition],
    ) {
        self.record_scene_meshes(meshes, None);
        if let Some(((trace, location), name)) =
            self.geometry_trace.as_mut().zip(location).zip(name)
        {
            let material = SceneMaterial {
                name: Arc::clone(name),
                value,
            };
            // A nested texture call can finish before its enclosing material property.
            trace.push_at(
                location,
                start..self.offset,
                operation,
                Arc::clone(&material.name),
                GeometryChange::Material,
                Some(material),
            );
        }
    }

    pub(super) fn material_reference_count(&self) -> usize {
        self.geometry_trace
            .as_ref()
            .map_or(0, |trace| trace.material_references.len())
    }

    pub(super) fn record_material_reference(
        &mut self,
        span: Range<usize>,
        material: SceneMaterial,
    ) {
        if let Some(trace) = &mut self.geometry_trace {
            trace
                .material_references
                .push(MaterialReference { span, material });
        }
    }

    pub(super) fn record_mesh_material(&mut self, name: Option<&str>, value: MeshMaterial) {
        if let Some(trace) = &mut self.geometry_trace {
            let step = trace.steps.last_mut().expect("mesh operation recorded");
            let material = SceneMaterial {
                name: name.map_or_else(|| Arc::clone(&step.target), Arc::from),
                value,
            };
            step.material = Some(material.clone());
            trace.material_references.push(MaterialReference {
                span: step.call_span.clone(),
                material,
            });
        }
    }

    pub(super) fn record_binding_material(&mut self, references: usize, span: Range<usize>) {
        if let Some(trace) = &mut self.geometry_trace
            && let Some(reference) = trace
                .material_references
                .get(references..)
                .and_then(|items| items.last())
        {
            trace.material_references.push(MaterialReference {
                span,
                material: reference.material.clone(),
            });
        }
    }

    pub(super) fn texture_reference_count(&self) -> usize {
        self.geometry_trace
            .as_ref()
            .map_or(0, |trace| trace.texture_references.len())
    }

    pub(super) fn record_material_texture(&mut self, name: &str, span: Range<usize>) {
        if let Some(trace) = &mut self.geometry_trace
            && let Some(&reference) = trace.material_textures.get(name)
        {
            trace.texture_references.push(TextureReference {
                span,
                ..trace.texture_references[reference].clone()
            });
        }
    }

    pub(super) fn record_binding_texture(&mut self, index: usize, span: Range<usize>) {
        if let Some(trace) = &mut self.geometry_trace
            && let Some(reference) = trace.texture_references.get(index)
        {
            trace.texture_references.push(TextureReference {
                span,
                ..reference.clone()
            });
        }
    }

    pub(super) fn record_texture(
        &mut self,
        start: usize,
        operation: &str,
        name: &'a str,
        texture: TextureValue,
        meshes: &[MeshDefinition],
    ) {
        if let Some(trace) = &mut self.geometry_trace {
            let active = trace.active.take();
            trace.push_target(
                self.source,
                start..self.offset,
                operation,
                name.into(),
                GeometryChange::Texture(texture),
            );
            trace.active = active;
        }
        self.record_scene_meshes(meshes, None);
    }

    pub(super) fn begin_operation(
        &mut self,
        offset: usize,
        name: &'a str,
        target: Option<(MeshKind, &'a str)>,
    ) {
        let _ = self.replace_operation(offset, name, target);
    }

    pub(super) fn replace_operation(
        &mut self,
        offset: usize,
        name: &'a str,
        target: Option<(MeshKind, &'a str)>,
    ) -> Option<ActiveOperation<'a>> {
        self.geometry_trace
            .as_mut()?
            .active
            .replace(ActiveOperation {
                offset,
                name,
                target,
            })
    }

    pub(super) fn begin_suboperation(
        &mut self,
        offset: usize,
        name: &'a str,
    ) -> Option<ActiveOperation<'a>> {
        let trace = self.geometry_trace.as_mut()?;
        let target = trace.active.as_ref().and_then(|operation| operation.target);
        trace.active.replace(ActiveOperation {
            offset,
            name,
            target,
        })
    }

    pub(super) fn nested_method(
        &mut self,
    ) -> Result<(&'a str, usize, Option<ActiveOperation<'a>>), Diagnostic> {
        let previous = self
            .geometry_trace
            .as_mut()
            .and_then(|trace| trace.active.take());
        let target = previous.as_ref().and_then(|operation| operation.target);
        let (method, start) = self.operation_method(target)?;
        Ok((method, start, previous))
    }

    /// 子操作の成功時だけ親に戻す。失敗時は子を残し、停止位置と操作名を対応させる。
    pub(super) fn restore_operation(&mut self, previous: Option<ActiveOperation<'a>>) {
        if let Some(trace) = &mut self.geometry_trace {
            trace.active = previous;
        }
    }

    pub(super) fn end_operation(&mut self) {
        if let Some(trace) = &mut self.geometry_trace {
            trace.active = None;
            trace.mesh_path = None;
            trace.merged_mesh_paths.clear();
        }
    }

    pub(super) fn inherit_mesh_paths(&mut self, kind: MeshKind, name: &str) {
        if let Some(trace) = &mut self.geometry_trace {
            for &(source_kind, source, path) in &trace.live_mesh_paths {
                if source_kind == kind
                    && source == name
                    && !trace.merged_mesh_paths.contains(&(kind, path))
                {
                    trace.merged_mesh_paths.push((kind, path));
                }
            }
        }
    }

    pub(super) fn record_mesh_paths(&mut self, kind: MeshKind, name: &'a str) {
        if let Some(trace) = &mut self.geometry_trace {
            trace.live_mesh_paths.extend(
                trace
                    .mesh_path
                    .into_iter()
                    .chain(trace.merged_mesh_paths.iter().copied())
                    .map(|(_, path)| (kind, name, path)),
            );
        }
    }

    pub(super) fn record_mesh_step(
        &mut self,
        offset: usize,
        operation: &str,
        target: (MeshKind, &'a str),
        change: Option<&GeometryChange>,
        meshes: &[MeshDefinition],
        current: Option<&MeshDefinition>,
    ) {
        if let Some(trace) = &mut self.geometry_trace {
            let change = change.expect("a traced mesh has a geometry change");
            trace.push(
                self.source,
                offset..self.offset,
                operation,
                target,
                change.clone(),
            );
        }
        self.record_scene_meshes(meshes, current);
    }

    pub(super) fn record_particle(
        &mut self,
        start: usize,
        action: &str,
        name: &str,
        meshes: &[MeshDefinition],
        change: GeometryChange,
    ) {
        self.record_scene_meshes(meshes, None);
        if let Some(trace) = &mut self.geometry_trace {
            trace.push_target(
                self.source,
                start..self.offset,
                action,
                format!("particles.{name}").into(),
                change,
            )
        }
    }
    pub(super) fn record_trail(
        &mut self,
        offset: usize,
        operation: &str,
        name: &str,
        change: GeometryChange,
        meshes: &[MeshDefinition],
        trails: &[TrailDefinition],
    ) {
        self.record_scene_trail(meshes, trails);
        if let Some(trace) = &mut self.geometry_trace {
            trace.push_trail(self.source, offset..self.offset, operation, name, change);
        }
    }

    pub(super) fn record_new_mesh(
        &mut self,
        call_span: Range<usize>,
        operation: &str,
        name: &'a str,
        mesh: &MeshDefinition,
        end_scale: Option<f32>,
        meshes: &[MeshDefinition],
    ) -> Option<GeometryChange> {
        self.record_scene_mesh_created(mesh.kind(), name);
        self.record_scene_meshes(meshes, Some(mesh));
        let trace = self.geometry_trace.as_mut()?;
        let change = GeometryChange::for_mesh(mesh, end_scale);
        trace.push(
            self.source,
            call_span,
            operation,
            (mesh.kind(), name),
            change.clone(),
        );
        Some(change)
    }
}

pub(super) struct SectionHistory<'a, 'm> {
    pub target: (MeshKind, &'a str),
    pub meshes: &'m [MeshDefinition],
    pub handles: Vec<SceneHandle>,
    pub bounds: Option<Bounds<2>>,
    pub points: usize,
}

impl<'a> SectionHistory<'a, '_> {
    pub fn record(
        &mut self,
        parser: &mut Parser<'a>,
        start: usize,
        method: &str,
        section: &[SectionPoint],
        handles: impl IntoIterator<Item = (&'static str, ScenePoint)>,
    ) {
        let closed = method == "close";
        parser.record_scene_section(self.meshes, section, closed, &mut self.handles, handles);
        if let Some(trace) = &mut parser.geometry_trace {
            let bounds = match self.bounds {
                Some(mut bounds) if !closed => {
                    bounds.extend(section[self.points..].iter().map(|point| point.position));
                    bounds
                }
                _ => Bounds::from_points(section.iter().map(|point| point.position)),
            };
            self.bounds = Some(bounds);
            self.points = section.len();
            trace.push(
                parser.source,
                start..parser.offset,
                method,
                self.target,
                bounds.section(section.len(), closed),
            );
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bounds<const AXES: usize>([[f32; AXES]; 2]);

impl<const AXES: usize> Bounds<AXES> {
    pub(super) fn new(point: [f32; AXES]) -> Self {
        Self([point, point])
    }

    pub(super) fn from_points(points: impl IntoIterator<Item = [f32; AXES]>) -> Self {
        let mut points = points.into_iter();
        let mut bounds = Self::new(points.next().expect("evaluated shape has points"));
        bounds.extend(points);
        bounds
    }

    pub(super) fn extend(&mut self, points: impl IntoIterator<Item = [f32; AXES]>) {
        let [min, max] = &mut self.0;
        for point in points {
            for (axis, value) in point.into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
    }
}

impl Bounds<2> {
    pub(super) fn section(self, points: usize, closed: bool) -> GeometryChange {
        GeometryChange::Section {
            points,
            closed,
            bounds_m: self.0,
        }
    }
}

impl GeometryChange {
    pub(super) fn for_mesh(mesh: &MeshDefinition, end_scale: Option<f32>) -> Self {
        Self::Mesh {
            bounds_m: Bounds::from_points(mesh.mesh.output_positions(mesh.adjust_scale)).0,
            end_scale,
        }
    }
}
