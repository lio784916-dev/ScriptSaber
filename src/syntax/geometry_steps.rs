use std::sync::Arc;

use crate::{Geometry, MeshDefinition, MeshKind, build_mesh};

use super::{Diagnostic, Parser, SourceLocation, parser};

/// A completed geometry operation in source order.
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryStep {
    /// One-based line of the operation name.
    pub line: usize,
    /// One-based column in Unicode scalar values, excluding a leading BOM.
    pub column: usize,
    /// The operation name as written, such as `path2`, `move`, or `delete`.
    pub operation: String,
    /// The qualified section or mesh name, such as `blade.body`.
    pub target: Arc<str>,
    /// The resulting change to the target after this operation.
    pub change: GeometryChange,
}

/// The state of the operation's target immediately after evaluation.
#[derive(Clone, Debug, PartialEq)]
pub enum GeometryChange {
    Section {
        /// Sampled outline point count. Closed sections use the validated perimeter.
        points: usize,
        closed: bool,
        /// Minimum and maximum XY coordinates, in meters.
        bounds_m: [[f32; 2]; 2],
    },
    Mesh {
        /// Minimum and maximum XYZ coordinates after movement, in meters.
        bounds_m: [[f32; 3]; 2],
        /// Tip scale for an extrusion, including its default value of 1.
        end_scale: Option<f32>,
    },
    Delete,
}

/// Validates a complete source and returns its static geometry steps in source order.
/// Invalid input returns the first diagnostic from [`super::open`] and no steps.
pub fn geometry_steps(bytes: &[u8]) -> Result<Vec<GeometryStep>, Diagnostic> {
    let mut parser = parser(bytes)?;
    parser.geometry_trace = Some(GeometryTrace {
        steps: Vec::new(),
        offset: parser.offset,
        location: SourceLocation::new(),
        last_target: None,
    });
    parser.definition()?;
    Ok(parser.geometry_trace.expect("geometry trace enabled").steps)
}

pub(super) struct GeometryTrace<'a> {
    steps: Vec<GeometryStep>,
    offset: usize,
    location: SourceLocation,
    last_target: Option<(MeshKind, &'a str, Arc<str>)>,
}

impl<'a> GeometryTrace<'a> {
    fn push(
        &mut self,
        source: &str,
        offset: usize,
        operation: &str,
        (kind, name): (MeshKind, &'a str),
        change: GeometryChange,
    ) {
        // Step offsets advance in source order, so each character is visited once.
        self.location.advance(&source[self.offset..offset]);
        self.offset = offset;
        let target = match &self.last_target {
            // Calls in a chain refer to the same name token. Compare its source
            // slice identity without scanning or copying a long name each time.
            Some((last_kind, last_name, qualified))
                if kind == *last_kind && std::ptr::eq(name, *last_name) =>
            {
                Arc::clone(qualified)
            }
            _ => {
                let block = match kind {
                    MeshKind::Blade => "blade",
                    MeshKind::Grip => "grip",
                };
                let qualified: Arc<str> = format!("{block}.{name}").into();
                self.last_target = Some((kind, name, Arc::clone(&qualified)));
                qualified
            }
        };
        self.steps.push(GeometryStep {
            line: self.location.line,
            column: self.location.column,
            operation: operation.into(),
            target,
            change,
        });
    }
}

impl<'a> Parser<'a> {
    pub(super) fn record_geometry(
        &mut self,
        offset: usize,
        operation: &str,
        target: (MeshKind, &'a str),
        change: GeometryChange,
    ) {
        if let Some(trace) = &mut self.geometry_trace {
            trace.push(self.source, offset, operation, target, change);
        }
    }

    pub(super) fn record_new_mesh(
        &mut self,
        offset: usize,
        operation: &str,
        name: &'a str,
        mesh: &MeshDefinition,
    ) -> Option<MeshBounds> {
        let trace = self.geometry_trace.as_mut()?;
        // Only construction needs the evaluated vertices. Later operations can
        // translate these extrema directly or reuse them for a material update.
        let bounds = MeshBounds {
            local: Bounds::from_points(build_mesh(mesh).positions),
            end_scale: match &mesh.geometry {
                Geometry::Extrusion(extrusion) => Some(extrusion.end_scale),
                _ => None,
            },
        };
        trace.push(
            self.source,
            offset,
            operation,
            (mesh.kind, name),
            bounds.mesh([0.0; 3]),
        );
        Some(bounds)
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

pub(super) struct MeshBounds {
    local: Bounds<3>,
    end_scale: Option<f32>,
}

impl MeshBounds {
    pub(super) fn mesh(&self, translation: [f32; 3]) -> GeometryChange {
        let mut bounds_m = self.local.0;
        if translation != [0.0; 3] {
            for point in &mut bounds_m {
                for (value, offset) in point.iter_mut().zip(translation) {
                    *value += offset;
                }
            }
        }
        GeometryChange::Mesh {
            bounds_m,
            end_scale: self.end_scale,
        }
    }
}
