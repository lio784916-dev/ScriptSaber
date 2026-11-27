use crate::{Geometry, MeshDefinition, MeshKind, SaberDefinition};

const CYLINDER_SIDES: usize = 32;
pub(crate) const BOX_VERTICES: usize = 24;
pub(crate) const CYLINDER_VERTICES: usize = 4 * (CYLINDER_SIDES + 1);

/// A triangle mesh in saber-local meters. Its front faces use Unity's clockwise
/// winding. Normals point outward, and UV coordinates are in the 0–1 range.
#[derive(Debug, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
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
    let mut mesh = match &definition.geometry {
        Geometry::LegacyBox([width, depth, length]) => match definition.kind {
            MeshKind::Blade => build_box(*width, *depth, 0.0, *length),
            MeshKind::Grip => build_box(*width, *depth, -*length, 0.0),
        },
        Geometry::Box([width, depth, length]) => {
            build_box(*width, *depth, -*length / 2.0, *length / 2.0)
        }
        Geometry::Cylinder { radius, length } => build_cylinder(*radius, *length),
        Geometry::Extrusion(extrusion) => extrusion.mesh(),
    };
    if definition.translation != [0.0; 3] {
        for position in &mut mesh.positions {
            for (value, offset) in position.iter_mut().zip(definition.translation) {
                *value += offset;
            }
        }
    }
    mesh
}

impl Geometry {
    pub fn vertex_count(&self) -> usize {
        match self {
            Self::LegacyBox(_) | Self::Box(_) => BOX_VERTICES,
            Self::Cylinder { .. } => CYLINDER_VERTICES,
            Self::Extrusion(extrusion) => extrusion.section.vertex_count(),
        }
    }

    pub fn valid_translation(&self, offset: [f32; 3]) -> bool {
        match self {
            Self::LegacyBox(_) => offset == [0.0; 3],
            Self::Box(size) => size.iter().zip(offset).all(|(size, offset)| {
                let half = *size / 2.0;
                translated_span(-half, half, offset)
            }),
            Self::Cylinder { radius, length } => {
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

fn build_box(width: f32, depth: f32, min_z: f32, max_z: f32) -> Mesh {
    let x = width / 2.0;
    let y = depth / 2.0;

    let a = [-x, -y, min_z];
    let b = [x, -y, min_z];
    let c = [x, y, min_z];
    let d = [-x, y, min_z];
    let e = [-x, -y, max_z];
    let f = [x, -y, max_z];
    let g = [x, y, max_z];
    let h = [-x, y, max_z];

    // Keep the PoC's face order, duplicating corner vertices for flat shading.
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
        let center = mesh.positions.len() as u32;
        mesh.positions.push([0.0, 0.0, z]);
        mesh.uvs.push([0.5, 0.5]);
        for ([x, y], [nx, ny]) in ring.into_iter().zip(outward) {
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
