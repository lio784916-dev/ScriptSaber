use crate::{Geometry, MeshDefinition, MeshKind, SaberDefinition};

const CYLINDER_SIDES: usize = 32;
const CONE_APEX: usize = CYLINDER_SIDES + 1;
const CONE_CAP_CENTER: usize = CONE_APEX + CYLINDER_SIDES;
pub(crate) const BOX_VERTICES: usize = 24;
pub(crate) const CYLINDER_VERTICES: usize = 4 * (CYLINDER_SIDES + 1);
pub(crate) const CONE_VERTICES: usize = 3 * CYLINDER_SIDES + 2;

/// A triangle mesh in saber-local meters. Its front faces use Unity's clockwise
/// winding. Normals point outward, and UV coordinates are in the 0–1 range.
#[derive(Debug, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// Negates saber-local X coordinates and reverses triangle winding to preserve front faces.
pub fn mirror_x(positions: &mut [[f32; 3]], normals: &mut [[f32; 3]], indices: &mut [u32]) {
    for position in positions {
        position[0] = -position[0];
    }
    for normal in normals {
        normal[0] = -normal[0];
    }
    for triangle in indices.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
}

/// Builds the first blade mesh in saber-local coordinates.
pub fn build(definition: &SaberDefinition) -> Mesh {
    build_mesh(definition.primary_blade())
}

/// Builds the first grip mesh if present.
pub fn build_handle(definition: &SaberDefinition) -> Option<Mesh> {
    definition.first(MeshKind::Grip).map(build_mesh)
}

/// Builds an owned copy of a named mesh in saber-local coordinates.
pub fn build_mesh(definition: &MeshDefinition) -> Mesh {
    definition
        .geometry
        .transformed_mesh(definition.translation, definition.rotation)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rotation([[f64; 3]; 3]);

impl Rotation {
    pub(crate) const IDENTITY: Self = Self([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    pub(crate) fn then(self, degrees: [f64; 3]) -> Self {
        let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(sin_cos_degrees);
        // Rz · Ry · Rx applies each rotation about the fixed saber axes.
        let next = [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ];
        Self(next.map(|row| {
            std::array::from_fn(|axis| {
                dot(row, [self.0[0][axis], self.0[1][axis], self.0[2][axis]])
            })
        }))
    }

    fn apply(self, point: [f32; 3]) -> [f64; 3] {
        let point = point.map(f64::from);
        self.0.map(|row| dot(row, point))
    }
}

fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    let degrees = degrees % 360.0;
    match degrees {
        0.0 => (0.0, 1.0),
        90.0 | -270.0 => (1.0, 0.0),
        180.0 | -180.0 => (0.0, -1.0),
        270.0 | -90.0 => (-1.0, 0.0),
        _ => degrees.to_radians().sin_cos(),
    }
}

fn dot(left: [f64; 3], right: [f64; 3]) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl Geometry {
    fn transformed_mesh(&self, translation: [f32; 3], rotation: Rotation) -> Mesh {
        let mut mesh = match self {
            Self::Box(size) => build_box(*size),
            Self::Cylinder { radius, length } => build_cylinder(*radius, *length),
            Self::Cone { radius, length } => build_cone(*radius, *length),
            Self::Extrusion(extrusion) => extrusion.mesh(),
        };
        if rotation != Rotation::IDENTITY {
            for position in &mut mesh.positions {
                let rotated = rotation.apply(*position);
                *position = std::array::from_fn(|axis| {
                    (rotated[axis] + f64::from(translation[axis])) as f32
                });
            }
            for normal in &mut mesh.normals {
                *normal = rotation.apply(*normal).map(|value| value as f32);
            }
        } else if translation != [0.0; 3] {
            for position in &mut mesh.positions {
                for (value, offset) in position.iter_mut().zip(translation) {
                    *value += offset;
                }
            }
        }
        mesh
    }

    pub fn vertex_count(&self) -> usize {
        match self {
            Self::Box(_) => BOX_VERTICES,
            Self::Cylinder { .. } => CYLINDER_VERTICES,
            Self::Cone { .. } => CONE_VERTICES,
            Self::Extrusion(extrusion) => extrusion.section.vertex_count(),
        }
    }

    pub(crate) fn valid_transform(&self, offset: [f32; 3], rotation: Rotation) -> bool {
        if rotation != Rotation::IDENTITY {
            let mesh = self.transformed_mesh(offset, rotation);
            // A flattened cone can still have individually valid triangles.
            // Its apex must remain on the inward side of the rounded cap.
            let cone_height = matches!(self, Self::Cone { .. }).then(|| {
                let apex = mesh.positions[CONE_APEX].map(f64::from);
                let base = mesh.positions[CONE_CAP_CENTER].map(f64::from);
                std::array::from_fn(|axis| apex[axis] - base[axis])
            });
            return mesh
                .positions
                .iter()
                .flatten()
                .all(|value| value.is_finite())
                && mesh.indices.as_chunks::<3>().0.iter().all(|triangle| {
                    let [a, b, c] =
                        triangle.map(|index| mesh.positions[index as usize].map(f64::from));
                    let ab = std::array::from_fn(|axis| b[axis] - a[axis]);
                    let ac = std::array::from_fn(|axis| c[axis] - a[axis]);
                    let outward = cross(ab, ac);
                    let has_height = cone_height.is_none_or(|height| {
                        triangle[0] as usize != CONE_CAP_CENTER || dot(outward, height) < 0.0
                    });
                    has_height
                        && triangle.iter().all(|&index| {
                            dot(outward, mesh.normals[index as usize].map(f64::from)) > 0.0
                        })
                });
        }
        match self {
            Self::Box(size) => size.iter().zip(offset).all(|(size, offset)| {
                let half = *size / 2.0;
                translated_span(-half, half, offset)
            }),
            Self::Cylinder { radius, length } | Self::Cone { radius, length } => {
                let half = *length / 2.0;
                translated_span(-half, half, offset[2])
                    && translated_span(-radius, *radius, offset[0])
                    && translated_span(-radius, *radius, offset[1])
                    && valid_cylinder_ring(*radius, [offset[0], offset[1]])
            }
            Self::Extrusion(extrusion) => {
                translated_span(0.0, extrusion.length, offset[2])
                    && extrusion.valid_translation([offset[0], offset[1]])
            }
        }
    }
}

pub(crate) fn translated_span(min: f32, max: f32, offset: f32) -> bool {
    let min = min + offset;
    let max = max + offset;
    max > min && (max - min).is_finite()
}

fn build_box(size: [f32; 3]) -> Mesh {
    let [x, y, z] = size.map(|dimension| dimension / 2.0);

    let a = [-x, -y, -z];
    let b = [x, -y, -z];
    let c = [x, y, -z];
    let d = [-x, y, -z];
    let e = [-x, -y, z];
    let f = [x, -y, z];
    let g = [x, y, z];
    let h = [-x, y, z];

    // Duplicate corner vertices per face to keep normals flat.
    let faces = [
        ([a, d, c, b], [0.0, 0.0, -1.0]),
        ([e, f, g, h], [0.0, 0.0, 1.0]),
        ([a, e, h, d], [-1.0, 0.0, 0.0]),
        ([b, c, g, f], [1.0, 0.0, 0.0]),
        ([a, b, f, e], [0.0, -1.0, 0.0]),
        ([d, h, g, c], [0.0, 1.0, 0.0]),
    ];
    let mut mesh = Mesh {
        positions: Vec::with_capacity(BOX_VERTICES),
        normals: Vec::with_capacity(BOX_VERTICES),
        uvs: Vec::with_capacity(BOX_VERTICES),
        indices: Vec::with_capacity(36),
    };
    for (face, (corners, normal)) in faces.into_iter().enumerate() {
        let base = face as u32 * 4;
        mesh.positions.extend(corners);
        mesh.normals.extend([normal; 4]);
        mesh.uvs
            .extend([[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
        mesh.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    mesh
}

fn cylinder_ring(radius: f32) -> [[f32; 2]; CYLINDER_SIDES] {
    std::array::from_fn(|index| {
        let quarter = CYLINDER_SIDES / 4;
        let angle = std::f64::consts::FRAC_PI_2 * (index % quarter) as f64 / quarter as f64;
        let (sine, cosine) = angle.sin_cos();
        let point = match index / quarter {
            0 => [cosine, sine],
            1 => [-sine, cosine],
            2 => [-cosine, -sine],
            _ => [sine, -cosine],
        };
        point.map(|value| ((value + 0.0) * f64::from(radius)) as f32 + 0.0)
    })
}

fn valid_cylinder_ring(radius: f32, center: [f32; 2]) -> bool {
    let ring = cylinder_ring(radius).map(|[x, y]| [x + center[0], y + center[1]]);
    (0..CYLINDER_SIDES)
        .all(|i| crate::extrusion::turn(center, ring[i], ring[(i + 1) % CYLINDER_SIDES]) > 0.0)
}

fn build_cylinder(radius: f32, length: f32) -> Mesh {
    let sides = CYLINDER_SIDES as u32;
    let half = length / 2.0;
    let ring = cylinder_ring(radius);
    let outward = cylinder_ring(1.0);
    let mut mesh = Mesh {
        positions: Vec::with_capacity(CYLINDER_VERTICES),
        normals: Vec::with_capacity(CYLINDER_VERTICES),
        uvs: Vec::with_capacity(CYLINDER_VERTICES),
        indices: Vec::with_capacity(12 * CYLINDER_SIDES),
    };
    for (z, sign) in [(-half, -1.0), (half, 1.0)] {
        add_round_cap(&mut mesh, &ring, &outward, z, sign);
    }

    let side = mesh.positions.len() as u32;
    for i in 0..=CYLINDER_SIDES {
        let ring_index = i % CYLINDER_SIDES;
        let [x, y] = ring[ring_index];
        let [nx, ny] = outward[ring_index];
        let u = i as f32 / sides as f32;
        mesh.positions.extend([[x, y, -half], [x, y, half]]);
        mesh.normals.extend([[nx, ny, 0.0]; 2]);
        mesh.uvs.extend([[u, 0.0], [u, 1.0]]);
    }
    for i in 0..sides {
        let a = side + 2 * i;
        mesh.indices.extend([a, a + 2, a + 3, a, a + 3, a + 1]);
    }
    mesh
}

fn build_cone(radius: f32, length: f32) -> Mesh {
    let sides = CYLINDER_SIDES as u32;
    let half = length / 2.0;
    let ring = cylinder_ring(radius);
    let outward = cylinder_ring(1.0);
    let length = f64::from(length);
    let radius = f64::from(radius);
    let normal_length = length.hypot(radius);
    let side_normal = |x: f64, y: f64| {
        [x * length, y * length, radius].map(|value| (value / normal_length) as f32)
    };
    let mut mesh = Mesh {
        positions: Vec::with_capacity(CONE_VERTICES),
        normals: Vec::with_capacity(CONE_VERTICES),
        uvs: Vec::with_capacity(CONE_VERTICES),
        indices: Vec::with_capacity(6 * CYLINDER_SIDES),
    };
    for i in 0..=CYLINDER_SIDES {
        let [x, y] = ring[i % CYLINDER_SIDES];
        let [nx, ny] = outward[i % CYLINDER_SIDES].map(f64::from);
        mesh.positions.push([x, y, -half]);
        mesh.normals.push(side_normal(nx, ny));
        mesh.uvs.push([i as f32 / sides as f32, 0.0]);
    }
    for i in 0..sides {
        let u = (i as f32 + 0.5) / sides as f32;
        let (ny, nx) = (f64::from(u) * std::f64::consts::TAU).sin_cos();
        mesh.positions.push([0.0, 0.0, half]);
        mesh.normals.push(side_normal(nx, ny));
        mesh.uvs.push([u, 1.0]);
        mesh.indices.extend([i, i + 1, CONE_APEX as u32 + i]);
    }
    add_round_cap(&mut mesh, &ring, &outward, -half, -1.0);
    mesh
}

fn add_round_cap(
    mesh: &mut Mesh,
    ring: &[[f32; 2]; CYLINDER_SIDES],
    outward: &[[f32; 2]; CYLINDER_SIDES],
    z: f32,
    sign: f32,
) {
    let sides = CYLINDER_SIDES as u32;
    let center = mesh.positions.len() as u32;
    mesh.positions.push([0.0, 0.0, z]);
    mesh.uvs.push([0.5, 0.5]);
    for (&[x, y], &[nx, ny]) in ring.iter().zip(outward) {
        mesh.positions.push([x, y, z]);
        mesh.uvs.push([0.5 + nx / 2.0, 0.5 + ny / 2.0]);
    }
    mesh.normals.extend([[0.0, 0.0, sign]; CYLINDER_SIDES + 1]);
    for i in 0..sides {
        let a = center + 1 + i;
        let b = center + 1 + (i + 1) % sides;
        mesh.indices.extend(if sign < 0.0 {
            [center, b, a]
        } else {
            [center, a, b]
        });
    }
}
