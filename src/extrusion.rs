use crate::{Mesh, valid_dimension};

pub(crate) const CUBIC_STEPS: usize = 24;
pub(crate) const MAX_SECTION_POINTS: usize = 512;
pub(crate) const VERTICES_PER_SECTION_POINT: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SectionPoint {
    pub position: [f32; 2],
    pub smooth: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Extrusion {
    pub section: Section,
    pub length: f32,
    pub end_scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Section {
    pub points: Vec<SectionPoint>,
    triangles: Vec<[u32; 3]>,
}

pub(crate) enum ExtrusionError {
    InvalidLength,
    InvalidScale,
    CollapsedTip,
}

impl Section {
    pub fn vertex_count(&self) -> usize {
        self.points.len() * VERTICES_PER_SECTION_POINT
    }

    pub fn new(mut section: Vec<SectionPoint>) -> Option<Self> {
        if !(3..=MAX_SECTION_POINTS).contains(&section.len())
            || section
                .iter()
                .any(|point| point.position.iter().any(|value| !value.is_finite()))
        {
            return None;
        }

        if section
            .windows(2)
            .any(|pair| pair[0].position == pair[1].position)
        {
            return None;
        }
        if section[0].position == section.last().unwrap().position {
            section.pop();
        }
        remove_straight_vertices(&mut section);
        let mut root: Vec<_> = section.iter().map(|point| point.position).collect();
        if root.len() < 3 || !simple_polygon(&root) {
            return None;
        }
        let [min, max] = section_bounds(&root);
        if (0..2).any(|axis| max[axis] - min[axis] > f64::from(f32::MAX)) {
            return None;
        }

        let area = (1..root.len() - 1)
            .map(|i| turn(root[0], root[i], root[i + 1]))
            .sum::<f64>();
        if area == 0.0 {
            return None;
        }
        if area < 0.0 {
            root[1..].reverse();
            section[1..].reverse();
        }
        let triangles = triangulate(&root)?;
        Some(Self {
            points: section,
            triangles,
        })
    }

    fn valid_ring(&self, vertices: &[[f32; 2]]) -> bool {
        let [min, max] = section_bounds(vertices);
        (0..2).all(|axis| max[axis] - min[axis] <= f64::from(f32::MAX))
            && vertices.iter().flatten().all(|value| value.is_finite())
            && simple_polygon(vertices)
            && self.triangles.iter().all(|triangle| {
                let [a, b, c] = triangle.map(|i| vertices[i as usize]);
                turn(a, b, c) > 0.0
            })
    }
}

impl Extrusion {
    pub fn new(section: Section, length: f32, end_scale: f32) -> Result<Self, ExtrusionError> {
        use ExtrusionError::*;
        if !valid_dimension(length, false) {
            return Err(InvalidLength);
        }
        if !(end_scale > 0.0 && end_scale <= 1.0) {
            return Err(InvalidScale);
        }

        if end_scale < 1.0 && !section.valid_ring(&ring(&section, end_scale, [0.0; 2])) {
            return Err(CollapsedTip);
        }

        Ok(Self {
            section,
            length,
            end_scale,
        })
    }

    pub fn valid_translation(&self, offset: [f32; 2]) -> bool {
        offset == [0.0; 2]
            || (self.section.valid_ring(&ring(&self.section, 1.0, offset))
                && (self.end_scale == 1.0
                    || self
                        .section
                        .valid_ring(&ring(&self.section, self.end_scale, offset))))
    }

    pub fn mesh(&self) -> Mesh {
        let root: Vec<_> = self
            .section
            .points
            .iter()
            .map(|point| point.position)
            .collect();
        let tip = ring(&self.section, self.end_scale, [0.0; 2]);
        let count = root.len();
        let triangles = &self.section.triangles;
        let vertex_count = self.section.vertex_count();
        let mut mesh = Mesh {
            positions: Vec::with_capacity(vertex_count),
            normals: Vec::with_capacity(vertex_count),
            uvs: Vec::with_capacity(vertex_count),
            indices: Vec::with_capacity(6 * (triangles.len() + count)),
        };

        let [min, max] = section_bounds(&root);
        let cap_uvs: Vec<_> = root
            .iter()
            .map(|point| {
                std::array::from_fn(|axis| {
                    ((f64::from(point[axis]) - min[axis]) / (max[axis] - min[axis])) as f32
                })
            })
            .collect();
        for (ring, z, normal) in [(&root, 0.0, -1.0), (&tip, self.length, 1.0)] {
            mesh.positions.extend(ring.iter().map(|&[x, y]| [x, y, z]));
            mesh.normals
                .extend(std::iter::repeat_n([0.0, 0.0, normal], count));
            mesh.uvs.extend_from_slice(&cap_uvs);
        }
        let tip_base = count as u32;
        for &[a, b, c] in triangles {
            mesh.indices.extend([a, c, b]);
        }
        for &[a, b, c] in triangles {
            mesh.indices
                .extend([tip_base + a, tip_base + b, tip_base + c]);
        }

        let mut face_normals = Vec::with_capacity(count);
        let mut distances = Vec::with_capacity(count + 1);
        distances.push(0.0);
        for i in 0..count {
            let next = (i + 1) % count;
            let [dx, dy] = difference(root[next], root[i]);
            let [tx, ty] = difference(tip[i], root[i]);
            let length = f64::from(self.length);
            face_normals.push(normalized([dy * length, -dx * length, dx * ty - dy * tx]));
            distances.push(distances[i] + dx.hypot(dy));
        }
        let perimeter = distances[count];
        let vertex_normals: Vec<_> = (0..count)
            .map(|i| {
                let previous = face_normals[(i + count - 1) % count];
                let current = face_normals[i];
                let sum = std::array::from_fn(|axis| previous[axis] + current[axis]);
                if self.section.points[i].smooth && sum != [0.0; 3] {
                    Some(normalized(sum).map(|value| value as f32))
                } else {
                    None
                }
            })
            .collect();
        for i in 0..count {
            let next = (i + 1) % count;
            let base = mesh.positions.len() as u32;
            let normal = face_normals[i].map(|value| value as f32);
            let first_normal = vertex_normals[i].unwrap_or(normal);
            let next_normal = vertex_normals[next].unwrap_or(normal);
            let u = (distances[i] / perimeter) as f32;
            let next_u = (distances[i + 1] / perimeter) as f32;
            for (index, z, normal, uv) in [
                (i, 0.0, first_normal, [u, 0.0]),
                (next, 0.0, next_normal, [next_u, 0.0]),
                (next, self.length, next_normal, [next_u, 1.0]),
                (i, self.length, first_normal, [u, 1.0]),
            ] {
                let [x, y] = if z == 0.0 { root[index] } else { tip[index] };
                mesh.positions.push([x, y, z]);
                mesh.normals.push(normal);
                mesh.uvs.push(uv);
            }
            mesh.indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        mesh
    }
}

fn ring(section: &Section, factor: f32, offset: [f32; 2]) -> Vec<[f32; 2]> {
    section
        .points
        .iter()
        .map(|point| {
            let [x, y] = scale(point.position, factor);
            if offset == [0.0; 2] {
                [x, y]
            } else {
                [x + offset[0], y + offset[1]]
            }
        })
        .collect()
}

pub(crate) fn append_cubic(section: &mut Vec<SectionPoint>, controls: [[f32; 2]; 3]) {
    let [start, control1, control2, end] = [
        section.last().unwrap().position,
        controls[0],
        controls[1],
        controls[2],
    ]
    .map(|point| point.map(f64::from));
    for step in 1..=CUBIC_STEPS {
        let t = step as f64 / CUBIC_STEPS as f64;
        let position = std::array::from_fn(|axis| {
            let lerp = |a: f64, b: f64| a * (1.0 - t) + b * t;
            let a = lerp(start[axis], control1[axis]);
            let b = lerp(control1[axis], control2[axis]);
            let c = lerp(control2[axis], end[axis]);
            lerp(lerp(a, b), lerp(b, c)) as f32
        });
        section.push(SectionPoint {
            position,
            smooth: step != CUBIC_STEPS,
        });
    }
}

fn remove_straight_vertices(section: &mut Vec<SectionPoint>) {
    while section.len() > 3 {
        let count = section.len();
        let straight = (0..count).find(|&i| {
            let a = section[(i + count - 1) % count].position;
            let b = section[i].position;
            let c = section[(i + 1) % count].position;
            turn(a, b, c) == 0.0 && between(a, b, c)
        });
        let Some(i) = straight else { break };
        section.remove(i);
    }
}

fn simple_polygon(points: &[[f32; 2]]) -> bool {
    let count = points.len();
    for i in 0..count {
        let a = points[i];
        let b = points[(i + 1) % count];
        let c = points[(i + 2) % count];
        // Adjacent edges may share their join, but may not reverse over it.
        if a == b || (turn(a, b, c) == 0.0 && !between(a, b, c)) {
            return false;
        }
        for j in i + 2..count {
            let next = (j + 1) % count;
            if next != i && intersects(a, b, points[j], points[next]) {
                return false;
            }
        }
    }
    true
}

fn intersects(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    if (0..2).any(|i| a[i].max(b[i]) < c[i].min(d[i]) || c[i].max(d[i]) < a[i].min(b[i])) {
        return false;
    }
    let ab_c = turn(a, b, c);
    let ab_d = turn(a, b, d);
    let cd_a = turn(c, d, a);
    let cd_b = turn(c, d, b);
    (ab_c == 0.0 && between(a, c, b))
        || (ab_d == 0.0 && between(a, d, b))
        || (cd_a == 0.0 && between(c, a, d))
        || (cd_b == 0.0 && between(c, b, d))
        || (ab_c * ab_d < 0.0 && cd_a * cd_b < 0.0)
}

fn between(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    (0..2).all(|i| (a[i].min(c[i])..=a[i].max(c[i])).contains(&b[i]))
}

fn triangulate(points: &[[f32; 2]]) -> Option<Vec<[u32; 3]>> {
    let mut remaining: Vec<_> = (0..points.len()).collect();
    let mut triangles = Vec::with_capacity(points.len() - 2);
    let mut cursor = 0;
    while remaining.len() > 3 {
        let count = remaining.len();
        let i = (0..count)
            .map(|offset| (cursor + offset) % count)
            .find(|&i| {
                let previous = remaining[(i + count - 1) % count];
                let current = remaining[i];
                let next = remaining[(i + 1) % count];
                let [a, b, c] = [points[previous], points[current], points[next]];
                // A convex corner is an ear when its triangle contains no other vertex.
                turn(a, b, c) > 0.0
                    && remaining.iter().all(|&j| {
                        let p = points[j];
                        [previous, current, next].contains(&j)
                            || turn(a, b, p) < 0.0
                            || turn(b, c, p) < 0.0
                            || turn(c, a, p) < 0.0
                    })
            })?;
        triangles.push([
            remaining[(i + count - 1) % count] as u32,
            remaining[i] as u32,
            remaining[(i + 1) % count] as u32,
        ]);
        remaining.remove(i);
        cursor = i;
    }
    let [a, b, c] = *remaining.as_slice() else {
        return None;
    };
    if turn(points[a], points[b], points[c]) <= 0.0 {
        return None;
    }
    triangles.push([a as u32, b as u32, c as u32]);
    Some(triangles)
}

fn section_bounds(points: &[[f32; 2]]) -> [[f64; 2]; 2] {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for point in points {
        for (axis, value) in point.iter().copied().map(f64::from).enumerate() {
            min[axis] = min[axis].min(value);
            max[axis] = max[axis].max(value);
        }
    }
    [min, max]
}

fn scale(point: [f32; 2], factor: f32) -> [f32; 2] {
    point.map(|value| value * factor)
}

fn difference(a: [f32; 2], b: [f32; 2]) -> [f64; 2] {
    [
        f64::from(a[0]) - f64::from(b[0]),
        f64::from(a[1]) - f64::from(b[1]),
    ]
}

pub(crate) fn turn(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f64 {
    let [ux, uy] = difference(b, a);
    let [vx, vy] = difference(c, a);
    ux * vy - uy * vx
}

fn normalized(vector: [f64; 3]) -> [f64; 3] {
    let length = vector.iter().map(|value| value * value).sum::<f64>().sqrt();
    vector.map(|value| value / length)
}
