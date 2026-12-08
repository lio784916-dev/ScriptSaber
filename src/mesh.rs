use crate::{Geometry, MeshDefinition, MeshKind, SaberDefinition};

const CYLINDER_SIDES: usize = 32;
const ROUND_ROWS: usize = 16;
const CONE_APEX: usize = CYLINDER_SIDES + 1;
const CONE_CAP_CENTER: usize = CONE_APEX + CYLINDER_SIDES;
const BOX_VERTICES: usize = 24;
const CYLINDER_VERTICES: usize = 4 * (CYLINDER_SIDES + 1);
const CONE_VERTICES: usize = 3 * CYLINDER_SIDES + 2;
const TORUS_VERTICES: usize = (CYLINDER_SIDES + 1) * (ROUND_ROWS + 1);
const SPHERE_VERTICES: usize = (CYLINDER_SIDES + 1) * (ROUND_ROWS - 1) + 2 * CYLINDER_SIDES;
const TUBE_VERTICES: usize = 2 * CYLINDER_VERTICES - 4;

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
    let mut mesh = definition
        .geometry
        .transformed_mesh(definition.translation, definition.rotation);
    let scale = definition.scale;
    if scale != [1.0; 3] {
        for position in &mut mesh.positions {
            for (value, factor) in position.iter_mut().zip(scale) {
                *value *= factor;
            }
        }
        for normal in &mut mesh.normals {
            let scaled =
                std::array::from_fn(|axis| f64::from(normal[axis]) / f64::from(scale[axis]));
            let length = dot(scaled, scaled).sqrt();
            *normal = scaled.map(|value| (value / length) as f32);
        }
    }
    mesh
}

impl MeshDefinition {
    pub(crate) fn valid_adjusted_transform(&self) -> bool {
        self.scale == [1.0; 3] || self.geometry.valid_sampled_transform(&build_mesh(self))
    }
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
    pub(crate) fn transformed_mesh(&self, translation: [f32; 3], rotation: Rotation) -> Mesh {
        let mut mesh = match self {
            Self::Box(size) => build_box(*size),
            Self::Cylinder { radius, length } => build_cylinder(*radius, *length),
            Self::Cone { radius, length } => build_cone(*radius, *length),
            Self::Torus {
                major_radius,
                tube_radius,
                axial_radius,
            } => build_torus(*major_radius, *tube_radius, *axial_radius),
            Self::Sphere { radius } => build_sphere(*radius),
            Self::Tube {
                outer_radius,
                inner_radius,
                length,
            } => build_tube(*outer_radius, *inner_radius, *length),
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
            Self::Torus { .. } => TORUS_VERTICES,
            Self::Sphere { .. } => SPHERE_VERTICES,
            Self::Tube { .. } => TUBE_VERTICES,
            Self::Extrusion(extrusion) => extrusion.section.vertex_count(),
        }
    }

    pub(crate) fn valid_transform(&self, offset: [f32; 3], rotation: Rotation) -> bool {
        let sampled = matches!(
            self,
            Self::Torus { .. } | Self::Sphere { .. } | Self::Tube { .. }
        );
        if sampled || rotation != Rotation::IDENTITY {
            let mesh = self.transformed_mesh(offset, rotation);
            if sampled {
                for axis in 0..3 {
                    let (min, max) = mesh
                        .positions
                        .iter()
                        .map(|p| p[axis])
                        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), value| {
                            (min.min(value), max.max(value))
                        });
                    if !translated_span(min, max, 0.0) {
                        return false;
                    }
                }
            }
            return self.valid_sampled_transform(&mesh);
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
            Self::Torus { .. } | Self::Sphere { .. } | Self::Tube { .. } => unreachable!(),
        }
    }

    fn valid_sampled_transform(&self, mesh: &Mesh) -> bool {
        // A flattened cone can still have individually valid triangles.
        // Its apex must remain on the inward side of the rounded cap.
        let cone_height = matches!(self, Self::Cone { .. }).then(|| {
            let apex = mesh.positions[CONE_APEX].map(f64::from);
            let base = mesh.positions[CONE_CAP_CENTER].map(f64::from);
            std::array::from_fn(|axis| apex[axis] - base[axis])
        });
        mesh.positions
            .iter()
            .flatten()
            .all(|value| value.is_finite())
            && mesh.indices.as_chunks::<3>().0.iter().all(|triangle| {
                let [a, b, c] = triangle.map(|index| mesh.positions[index as usize].map(f64::from));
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
            })
    }

    pub(crate) fn xy_outlines(&self) -> Option<[Vec<[f32; 2]>; 2]> {
        let round = |radius| cylinder_ring(radius).to_vec();
        Some(match self {
            Self::Box([x, y, _]) => {
                let (x, y) = (x / 2.0, y / 2.0);
                [vec![[-x, -y], [x, -y], [x, y], [-x, y]], Vec::new()]
            }
            Self::Cylinder { radius, .. } | Self::Sphere { radius } => [round(*radius), Vec::new()],
            Self::Cone { radius, .. } => [round(radius / 2.0), Vec::new()],
            Self::Torus {
                major_radius,
                tube_radius,
                ..
            } => [
                round(major_radius + tube_radius),
                round(major_radius - tube_radius),
            ],
            Self::Tube {
                outer_radius,
                inner_radius,
                ..
            } => [round(*outer_radius), round(*inner_radius)],
            Self::Extrusion(_) => return None,
        })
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
    add_cylinder_side(&mut mesh, &ring, &outward, half, 1.0);
    mesh
}

fn add_cylinder_side(
    mesh: &mut Mesh,
    ring: &[[f32; 2]; CYLINDER_SIDES],
    outward: &[[f32; 2]; CYLINDER_SIDES],
    half: f32,
    sign: f32,
) {
    let sides = CYLINDER_SIDES as u32;
    let side = mesh.positions.len() as u32;
    for i in 0..=CYLINDER_SIDES {
        let ring_index = i % CYLINDER_SIDES;
        let [x, y] = ring[ring_index];
        let [nx, ny] = outward[ring_index];
        let u = i as f32 / sides as f32;
        mesh.positions.extend([[x, y, -half], [x, y, half]]);
        mesh.normals.extend([[sign * nx, sign * ny, 0.0]; 2]);
        mesh.uvs.extend([[u, 0.0], [u, 1.0]]);
    }
    for i in 0..sides {
        let a = side + 2 * i;
        let corners = [a, a + 2, a + 3, a + 1];
        add_quad(mesh, corners, sign < 0.0);
    }
}

fn add_quad(mesh: &mut Mesh, [a, mut b, c, mut d]: [u32; 4], reverse: bool) {
    if reverse {
        std::mem::swap(&mut b, &mut d);
    }
    mesh.indices.extend([a, b, c, a, c, d]);
}

fn build_torus(major_radius: f32, tube_radius: f32, axial_radius: f32) -> Mesh {
    let [major, tube, axial] = [major_radius, tube_radius, axial_radius].map(f64::from);
    let stride = (CYLINDER_SIDES + 1) as u32;
    let mut mesh = Mesh {
        positions: Vec::with_capacity(TORUS_VERTICES),
        normals: Vec::with_capacity(TORUS_VERTICES),
        uvs: Vec::with_capacity(TORUS_VERTICES),
        indices: Vec::with_capacity(6 * CYLINDER_SIDES * ROUND_ROWS),
    };
    for row in 0..=ROUND_ROWS {
        let v = row as f64 / ROUND_ROWS as f64;
        let (sine, cosine) = sin_cos_degrees(v * 360.0);
        let radius = major + tube * cosine;
        // Scale the ellipse gradient by tube * axial before normalizing.
        let radial_normal = axial * cosine;
        let z_normal = tube * sine;
        let norm = radial_normal.hypot(z_normal);
        for column in 0..=CYLINDER_SIDES {
            let u = column as f64 / CYLINDER_SIDES as f64;
            let (y, x) = sin_cos_degrees(u * 360.0);
            mesh.positions.push([
                (radius * x) as f32,
                (radius * y) as f32,
                (axial * sine) as f32,
            ]);
            mesh.normals.push(
                [
                    x * radial_normal / norm,
                    y * radial_normal / norm,
                    z_normal / norm,
                ]
                .map(|n| n as f32),
            );
            mesh.uvs.push([u as f32, v as f32]);
        }
        if row != 0 {
            add_round_strip(&mut mesh, (row - 1) as u32 * stride);
        }
    }
    mesh
}

fn add_round_strip(mesh: &mut Mesh, start: u32) {
    let stride = (CYLINDER_SIDES + 1) as u32;
    for column in 0..CYLINDER_SIDES as u32 {
        let a = start + column;
        add_quad(mesh, [a, a + 1, a + stride + 1, a + stride], false);
    }
}

/// Builds an origin-centered sphere with 32 longitudes and 16 latitudes.
/// The radius is a positive, finite length in meters.
pub fn build_sphere(radius: f32) -> Mesh {
    let stride = (CYLINDER_SIDES + 1) as u32;
    let mut mesh = Mesh {
        positions: Vec::with_capacity(SPHERE_VERTICES),
        normals: Vec::with_capacity(SPHERE_VERTICES),
        uvs: Vec::with_capacity(SPHERE_VERTICES),
        indices: Vec::with_capacity(6 * CYLINDER_SIDES * (ROUND_ROWS - 1)),
    };
    for row in 1..ROUND_ROWS {
        let v = row as f64 / ROUND_ROWS as f64;
        let (z, radial) = sin_cos_degrees(180.0 * v - 90.0);
        for column in 0..=CYLINDER_SIDES {
            let u = column as f64 / CYLINDER_SIDES as f64;
            let (y, x) = sin_cos_degrees(u * 360.0);
            let normal = [radial * x, radial * y, z];
            mesh.positions
                .push(normal.map(|n| (n * f64::from(radius)) as f32));
            mesh.normals.push(normal.map(|n| n as f32));
            mesh.uvs.push([u as f32, v as f32]);
        }
        if row > 1 {
            add_round_strip(&mut mesh, (row - 2) as u32 * stride);
        }
    }
    let top_ring = (ROUND_ROWS - 2) as u32 * stride;
    for column in 0..CYLINDER_SIDES as u32 {
        let u = (column as f32 + 0.5) / CYLINDER_SIDES as f32;
        let south = mesh.positions.len() as u32;
        mesh.positions
            .extend([[0.0, 0.0, -radius], [0.0, 0.0, radius]]);
        mesh.normals.extend([[0.0, 0.0, -1.0], [0.0, 0.0, 1.0]]);
        mesh.uvs.extend([[u, 0.0], [u, 1.0]]);
        mesh.indices.extend([
            south,
            column + 1,
            column,
            top_ring + column,
            top_ring + column + 1,
            south + 1,
        ]);
    }
    mesh
}

fn build_tube(outer_radius: f32, inner_radius: f32, length: f32) -> Mesh {
    let half = length / 2.0;
    let outer = cylinder_ring(outer_radius);
    let inner = cylinder_ring(inner_radius);
    let outward = cylinder_ring(1.0);
    let mut mesh = Mesh {
        positions: Vec::with_capacity(TUBE_VERTICES),
        normals: Vec::with_capacity(TUBE_VERTICES),
        uvs: Vec::with_capacity(TUBE_VERTICES),
        indices: Vec::with_capacity(24 * CYLINDER_SIDES),
    };
    let uv_ratio = inner_radius / outer_radius;
    for (z, sign) in [(-half, -1.0), (half, 1.0)] {
        let base = mesh.positions.len() as u32;
        for (i, &[x, y]) in outward.iter().enumerate() {
            let [ox, oy] = outer[i];
            let [ix, iy] = inner[i];
            mesh.positions.extend([[ox, oy, z], [ix, iy, z]]);
            mesh.normals.extend([[0.0, 0.0, sign]; 2]);
            mesh.uvs.extend([
                [0.5 + x / 2.0, 0.5 + y / 2.0],
                [0.5 + x * uv_ratio / 2.0, 0.5 + y * uv_ratio / 2.0],
            ]);
        }
        let sides = CYLINDER_SIDES as u32;
        for i in 0..sides {
            let a = base + 2 * i;
            let b = base + 2 * ((i + 1) % sides);
            add_quad(&mut mesh, [a, b, b + 1, a + 1], sign < 0.0);
        }
    }
    add_cylinder_side(&mut mesh, &outer, &outward, half, 1.0);
    add_cylinder_side(&mut mesh, &inner, &outward, half, -1.0);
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
