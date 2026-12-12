use crate::{
    extrusion::SectionPoint,
    mesh::{add_round_cap, cylinder_ring, sin_cos_degrees},
};
use scriptsaber_model::Mesh;

pub struct Lathe {
    points: Vec<SectionPoint>,
    segments: usize,
    orientation: f64,
}

impl Lathe {
    /// 検証済みの分割数と、両端を平滑化しない輪郭から回転体の定義を作る。
    pub fn new(points: &[SectionPoint], segments: usize) -> Result<Self, &'static str> {
        if points.len() < 2 {
            return Err("lathe requires at least two profile points");
        }
        if points.iter().any(|point| point.position[0] < 0.0) {
            return Err("lathe radius must be nonnegative");
        }
        if points.iter().all(|point| point.position[0] == 0.0) {
            return Err("lathe profile must have a nonzero radius");
        }
        let mut area = 0.0;
        for pair in points.windows(2) {
            let [r0, z0] = pair[0].position.map(f64::from);
            let [r1, z1] = pair[1].position.map(f64::from);
            if r0 == r1 && z0 == z1 {
                return Err("lathe profile has consecutive identical points");
            }
            // Twice the area of the silhouette closed by radial lines and the Z axis.
            area += (r0 + r1) * (z1 - z0);
        }
        if area == 0.0 {
            return Err("lathe profile must enclose nonzero area with the Z axis");
        }
        Ok(Self {
            points: points.to_vec(),
            segments,
            orientation: area.signum(),
        })
    }

    pub(super) fn vertex_count(&self) -> usize {
        let mut count = self
            .endpoints()
            .iter()
            .filter(|point| point.position[0] > 0.0)
            .count()
            * (self.segments + 1);
        let mut shared = false;
        for pair in self.points.windows(2) {
            let [a, b] = [Ring::is_pole(pair[0]), Ring::is_pole(pair[1])];
            if a && b {
                shared = false;
                continue;
            }
            if !shared {
                count += self.segments + usize::from(!a);
            }
            count += self.segments + usize::from(!b);
            shared = pair[1].smooth;
        }
        count
    }

    pub(super) fn build(&self, mesh: &mut Mesh) {
        let mut distances = vec![0.0];
        let face_normals: Vec<_> = self
            .points
            .windows(2)
            .map(|pair| {
                let [r0, z0] = pair[0].position.map(f64::from);
                let [r1, z1] = pair[1].position.map(f64::from);
                let (dr, dz) = (r1 - r0, z1 - z0);
                let length = dr.hypot(dz);
                distances.push(distances.last().unwrap() + length);
                [dz, -dr].map(|value| value * self.orientation / length)
            })
            .collect();
        let length = *distances.last().unwrap();
        let mut shared = None;
        for (i, pair) in self.points.windows(2).enumerate() {
            if Ring::is_pole(pair[0]) && Ring::is_pole(pair[1]) {
                shared = None;
                continue;
            }
            let face = face_normals[i];
            let normal = |point: usize| {
                if !self.points[point].smooth {
                    return face;
                }
                let [previous, next] = [face_normals[point - 1], face_normals[point]];
                let [r, z] = [previous[0] + next[0], previous[1] + next[1]];
                let magnitude = r.hypot(z);
                if magnitude > 0.0 {
                    [r / magnitude, z / magnitude]
                } else {
                    face
                }
            };
            let a = shared
                .take()
                .unwrap_or_else(|| self.add_ring(mesh, pair[0], normal(i), distances[i] / length));
            let b = self.add_ring(mesh, pair[1], normal(i + 1), distances[i + 1] / length);
            shared = pair[1].smooth.then_some(b);
            for j in 0..self.segments as u32 {
                if !a.pole {
                    self.add_triangle(mesh, [a.base + j, a.base + j + 1, b.base + j]);
                }
                if !b.pole {
                    let a = a.base + j + u32::from(!a.pole);
                    self.add_triangle(mesh, [a, b.base + j + 1, b.base + j]);
                }
            }
        }

        let outward = cylinder_ring(1.0, self.segments);
        for (point, sign) in self.endpoints().into_iter().zip([-1.0, 1.0]) {
            let [radius, z] = point.position;
            if radius > 0.0 {
                let ring = cylinder_ring(radius, self.segments);
                add_round_cap(mesh, &ring, &outward, z, sign * self.orientation as f32);
            }
        }
    }

    fn endpoints(&self) -> [SectionPoint; 2] {
        [self.points[0], *self.points.last().unwrap()]
    }

    fn add_ring(&self, mesh: &mut Mesh, point: SectionPoint, [nr, nz]: [f64; 2], v: f64) -> Ring {
        let [radius, z] = point.position;
        let pole = Ring::is_pole(point);
        let base = mesh.positions.len() as u32;
        let positions = if pole {
            vec![[0.0; 2]; self.segments]
        } else {
            let mut ring = cylinder_ring(radius, self.segments);
            ring.push(ring[0]);
            ring
        };
        for (i, [x, y]) in positions.into_iter().enumerate() {
            let u = (i as f64 + if pole { 0.5 } else { 0.0 }) / self.segments as f64;
            let (sin, cos) = sin_cos_degrees(360.0 * u);
            mesh.positions.push([x, y, z]);
            mesh.normals
                .push([(nr * cos) as f32, (nr * sin) as f32, nz as f32]);
            mesh.uvs.push([u as f32, v as f32]);
        }
        Ring { base, pole }
    }

    fn add_triangle(&self, mesh: &mut Mesh, mut triangle: [u32; 3]) {
        if self.orientation < 0.0 {
            triangle.swap(1, 2);
        }
        mesh.indices.extend(triangle);
    }
}

#[derive(Clone, Copy)]
struct Ring {
    base: u32,
    pole: bool,
}

impl Ring {
    fn is_pole(point: SectionPoint) -> bool {
        point.position[0] == 0.0
    }
}
