use scriptsaber_model::{
    EvaluatedMesh, Mesh, MeshDefinition, MeshKind, MeshPart, MeshSource, SaberDefinition,
    catalog::{DEFAULT_ROUND_ROWS, DEFAULT_ROUND_SEGMENTS},
};

use crate::{extrusion::Extrusion, lathe::Lathe};

/// Negates saber-local X coordinates and reverses triangle winding to preserve front faces.
pub fn mirror_x(positions: &mut [[f32; 3]], normals: &mut [[f32; 3]], indices: &mut [u32]) {
    reflect(positions, normals, indices, 0);
}

fn reflect<T: Copy + std::ops::Neg<Output = T>>(
    positions: &mut [[T; 3]],
    normals: &mut [[T; 3]],
    indices: &mut [u32],
    axis: usize,
) {
    for position in positions {
        position[axis] = -position[axis];
    }
    for normal in normals {
        normal[axis] = -normal[axis];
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
    rounded(&definition.mesh, definition.adjust_scale)
}

fn evaluated_mesh(mesh: Mesh) -> EvaluatedMesh {
    EvaluatedMesh {
        parts: vec![MeshPart {
            vertices: mesh.positions.len(),
            indices: mesh.indices.len(),
            inverted: false,
        }],
        positions: mesh
            .positions
            .into_iter()
            .map(|p| p.map(f64::from))
            .collect(),
        normals: mesh.normals.into_iter().map(|n| n.map(f64::from)).collect(),
        uvs: mesh.uvs,
        indices: mesh.indices,
    }
}

/// 静的評価で検証済みの空でない立体に適用するメッシュ操作。
pub trait EvaluatedMeshGeometry {
    fn translate(&mut self, offset: [f64; 3]);
    fn scale(&mut self, factors: [f64; 3]);
    fn rotate(&mut self, degrees: [f64; 3], about_center: bool);
    fn bend(&mut self, degrees: f64, axis: usize) -> bool;
    fn twist(&mut self, degrees: f64);
    /// 正の有限距離だけ各立体を外側へ広げる。結果は valid_transform で検査する。
    fn inflate(&mut self, distance: f64);
    /// すべての部品で法線と巻き順を反転する。
    fn invert(&mut self);
    fn flat_vertex_count(&self) -> usize;
    fn output_positions(&self, adjust: [f32; 3]) -> impl Iterator<Item = [f32; 3]> + '_;
    fn valid_transform(&self, adjust: [f32; 3]) -> bool;
}

// 複製のたびに位置と法線だけを戻す。反復中の変換は平行移動と回転に限定する。
trait MeshCopies {
    fn append(&mut self, other: &Self);
    fn repeat(&mut self, count: usize, transform: impl FnMut(&mut Self, usize));
    fn mirror(&mut self, axis: usize);
}

impl MeshCopies for EvaluatedMesh {
    fn append(&mut self, other: &Self) {
        let offset = self.positions.len() as u32;
        self.parts.extend_from_slice(&other.parts);
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.uvs.extend_from_slice(&other.uvs);
        self.indices
            .extend(other.indices.iter().map(|index| offset + index));
    }

    fn repeat(&mut self, count: usize, mut transform: impl FnMut(&mut Self, usize)) {
        let mut result = Self {
            parts: Vec::with_capacity(self.parts.len() * count),
            positions: Vec::with_capacity(self.positions.len() * count),
            normals: Vec::with_capacity(self.normals.len() * count),
            uvs: Vec::with_capacity(self.uvs.len() * count),
            indices: Vec::with_capacity(self.indices.len() * count),
        };
        let mut copy = self.clone();
        for i in 0..count {
            copy.positions.copy_from_slice(&self.positions);
            copy.normals.copy_from_slice(&self.normals);
            transform(&mut copy, i);
            result.append(&copy);
        }
        *self = result;
    }

    fn mirror(&mut self, axis: usize) {
        let mut copy = self.clone();
        reflect(
            &mut copy.positions,
            &mut copy.normals,
            &mut copy.indices,
            axis,
        );
        self.append(&copy);
    }
}

impl EvaluatedMeshGeometry for EvaluatedMesh {
    fn translate(&mut self, offset: [f64; 3]) {
        for position in &mut self.positions {
            for (value, offset) in position.iter_mut().zip(offset) {
                *value += offset;
            }
        }
    }

    fn scale(&mut self, factors: [f64; 3]) {
        for position in &mut self.positions {
            *position = scaled_position(*position, factors);
        }
        for normal in &mut self.normals {
            *normal = scaled_normal(*normal, factors);
        }
    }

    fn rotate(&mut self, degrees: [f64; 3], about_center: bool) {
        if degrees.iter().all(|angle| angle % 360.0 == 0.0) {
            return;
        }
        let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(sin_cos_degrees);
        // Rz * Ry * Rx applies each rotation about the fixed saber axes.
        let rotation = [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ];
        let center = if about_center {
            let [mut min, mut max] = [self.positions[0]; 2];
            for point in &self.positions[1..] {
                for axis in 0..3 {
                    min[axis] = min[axis].min(point[axis]);
                    max[axis] = max[axis].max(point[axis]);
                }
            }
            std::array::from_fn(|axis| (min[axis] + max[axis]) / 2.0)
        } else {
            [0.0; 3]
        };
        for point in &mut self.positions {
            let relative = std::array::from_fn(|axis| point[axis] - center[axis]);
            let rotated = rotation.map(|row| dot(row, relative));
            *point = std::array::from_fn(|axis| rotated[axis] + center[axis]);
        }
        for normal in &mut self.normals {
            *normal = rotation.map(|row| dot(row, *normal));
        }
    }

    fn bend(&mut self, degrees: f64, axis: usize) -> bool {
        let [min, max] = z_range(self);
        let length = max - min;
        if degrees == 0.0 || length == 0.0 {
            return true;
        }
        let k = degrees.to_radians() / length;
        if self.positions.iter().any(|p| 1.0 - k * p[axis] <= 1e-4) {
            return false;
        }
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            let s = p[2] - min;
            let phi = k * s;
            let (sin, cos) = phi.sin_cos();
            let d = 1.0 - k * p[axis];
            // Write the offsets without subtracting large radii or dividing by k.
            let half = phi / 2.0;
            let sin_half = half.sin();
            let arc = d * s * if half == 0.0 { 1.0 } else { sin_half / half };
            p[axis] += arc * sin_half;
            p[2] = min + arc * half.cos();
            let axial = n[2] / d;
            (n[axis], n[2]) = (n[axis] * cos + axial * sin, -n[axis] * sin + axial * cos);
            *n = normalized(*n);
        }
        true
    }

    fn twist(&mut self, degrees: f64) {
        let [min, max] = z_range(self);
        let length = max - min;
        if degrees == 0.0 || length == 0.0 {
            return;
        }
        let w = degrees.to_radians() / length;
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            let [x, y, z] = *p;
            let [nx, ny, nz] = *n;
            let (sin, cos) = (w * (z - min)).sin_cos();
            *p = [x * cos - y * sin, x * sin + y * cos, z];
            *n = normalized([
                nx * cos - ny * sin,
                nx * sin + ny * cos,
                nz - w * (x * ny - y * nx),
            ]);
        }
    }

    fn invert(&mut self) {
        for part in &mut self.parts {
            part.inverted = !part.inverted;
        }
        for triangle in self.indices.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
        for n in &mut self.normals {
            *n = n.map(|x| -x);
        }
    }

    fn inflate(&mut self, distance: f64) {
        // UV や陰影用の分割を位置で束ねる。別の立体との接触は継ぎ目に含めない。
        let mut start = 0;
        for part in &self.parts {
            let end = start + part.vertices;
            let mut groups = std::collections::HashMap::new();
            for (i, point) in self.positions[start..end].iter().enumerate() {
                let key = point.map(|x| if x == 0.0 { 0 } else { x.to_bits() });
                groups.entry(key).or_insert_with(Vec::new).push(start + i);
            }
            for group in groups.values() {
                let offset = corner_offset(group, &self.normals);
                let d = if part.inverted { -distance } else { distance };
                let point = self.positions[group[0]];
                let moved = std::array::from_fn(|i| point[i] + d * offset[i]);
                for &index in group {
                    self.positions[index] = moved;
                }
            }
            start = end;
        }
    }

    fn flat_vertex_count(&self) -> usize {
        self.indices.len()
    }

    fn output_positions(&self, adjust: [f32; 3]) -> impl Iterator<Item = [f32; 3]> + '_ {
        let factors = adjust.map(f64::from);
        self.positions
            .iter()
            .map(move |&p| scaled_position(p, factors).map(|value| value as f32))
    }

    fn valid_transform(&self, adjust: [f32; 3]) -> bool {
        // Check the rounded output without feeding the rounding back into the chain.
        let positions: Vec<_> = self.output_positions(adjust).collect();
        let normals: Vec<_> = output_normals(self, adjust).collect();
        let mut min = positions[0];
        let mut max = min;
        for point in &positions {
            for (axis, &value) in point.iter().enumerate() {
                if !value.is_finite() {
                    return false;
                }
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
        if (0..3).any(|axis| !(max[axis] - min[axis]).is_finite()) {
            return false;
        }

        let mut indices = self.indices.as_slice();
        for part in &self.parts {
            let (current, rest) = indices.split_at(part.indices);
            indices = rest;
            let origin = positions[current[0] as usize].map(f64::from);
            let mut volume = 0.0;
            for triangle in current.as_chunks::<3>().0 {
                let [a, b, c] = triangle.map(|index| positions[index as usize].map(f64::from));
                let ab = std::array::from_fn(|axis| b[axis] - a[axis]);
                let ac = std::array::from_fn(|axis| c[axis] - a[axis]);
                let outward = cross(ab, ac);
                if !triangle.iter().all(|&index| {
                    let normal = normals[index as usize].map(f64::from);
                    normal.iter().all(|value| value.is_finite()) && dot(outward, normal) > 0.0
                }) {
                    return false;
                }
                volume += dot(outward, std::array::from_fn(|axis| a[axis] - origin[axis]));
            }
            // A rounded solid (e.g. a cone with its apex in the cap plane) can
            // lose all volume while retaining non-degenerate individual triangles.
            let signed_volume = if part.inverted { -volume } else { volume };
            if signed_volume <= 0.0 {
                return false;
            }
        }
        true
    }
}

// 単位距離だけ平行移動した各面の交点を求める。変位 v は n・v = 1 を
// 満たすので、法線の差すべてに直交する。差の長いものから基底を選ぶ。
fn corner_offset(group: &[usize], normals: &[[f64; 3]]) -> [f64; 3] {
    let directions = || group.iter().map(|&i| normalized(normals[i]));
    let a = normalized(normals[group[0]]);
    if group.len() == 1 {
        return a;
    }
    let differences = || directions().map(|n| std::array::from_fn(|i| n[i] - a[i]));
    let longest = |x: &[f64; 3], y: &[f64; 3]| dot(*x, *x).total_cmp(&dot(*y, *y));
    let u = differences().max_by(longest).unwrap();
    if dot(u, u) < 1e-24 {
        return a;
    }
    let axis = differences().map(|v| cross(u, v)).max_by(longest).unwrap();
    let direction = if dot(axis, axis) < 1e-24 * dot(u, u) {
        // 2 面の二等分線。鋭角でも 1 + cos の桁落ちを避ける。
        normalized(cross(u, cross(a, u)))
    } else {
        normalized(axis)
    };
    let height = dot(direction, a);
    if directions().all(|n| (dot(direction, n) - height).abs() <= 1e-6 * height.abs()) {
        return direction.map(|x| x / height);
    }
    // 多数の面が集まり共通の交点がない場合は平均法線方向に近似する。
    let sum = directions().fold([0.0; 3], |s, n| std::array::from_fn(|i| s[i] + n[i]));
    let scale = group.len() as f64 / dot(sum, sum);
    sum.map(|x| x * scale)
}

fn z_range(mesh: &EvaluatedMesh) -> [f64; 2] {
    let first = mesh.positions[0][2];
    mesh.positions[1..]
        .iter()
        .fold([first; 2], |[min, max], p| [min.min(p[2]), max.max(p[2])])
}

fn flatten_normals(mesh: &mut EvaluatedMesh) {
    let count = mesh.flat_vertex_count();
    let mut positions = Vec::with_capacity(count);
    let mut normals = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let indices = triangle.map(|index| index as usize);
        let [a, b, c] = indices.map(|index| mesh.positions[index]);
        let ab = std::array::from_fn(|axis| b[axis] - a[axis]);
        let ac = std::array::from_fn(|axis| c[axis] - a[axis]);
        // 裏返した部品も現在の巻き順に合わせて面法線を求める。
        normals.extend([normalized(cross(ab, ac)); 3]);
        positions.extend([a, b, c]);
        uvs.extend(indices.map(|index| mesh.uvs[index]));
    }
    for part in &mut mesh.parts {
        part.vertices = part.indices;
    }
    mesh.positions = positions;
    mesh.normals = normals;
    mesh.uvs = uvs;
    for (index, vertex) in mesh.indices.iter_mut().enumerate() {
        *vertex = index as u32;
    }
}

fn output_normals(mesh: &EvaluatedMesh, adjust: [f32; 3]) -> impl Iterator<Item = [f32; 3]> + '_ {
    let factors = adjust.map(f64::from);
    mesh.normals.iter().map(move |&n| {
        let normal = if adjust == [1.0; 3] {
            n
        } else {
            scaled_normal(n, factors)
        };
        normal.map(|value| value as f32)
    })
}

fn rounded(mesh: &EvaluatedMesh, adjust: [f32; 3]) -> Mesh {
    let hidden = adjust.contains(&0.0);
    let normal_scale = if hidden { [1.0; 3] } else { adjust };
    Mesh {
        positions: mesh.output_positions(adjust).collect(),
        normals: output_normals(mesh, normal_scale).collect(),
        uvs: mesh.uvs.clone(),
        indices: if hidden {
            Vec::new()
        } else {
            mesh.indices.clone()
        },
    }
}

/// メッシュ定義への操作に合わせて生成元ごとの頂点数を更新する。
pub trait MeshDefinitionGeometry {
    fn add_leaf_source(&mut self, name: String);
    fn append_source(&mut self, other: Self);
    fn radial(&mut self, count: usize, start: f64, step: f64);
    fn linear(&mut self, count: usize, offset: [f64; 3]);
    fn mirror(&mut self, axis: usize);
    fn flatten_normals(&mut self);
    fn valid_adjusted_transform(&self) -> bool;
}

impl MeshDefinitionGeometry for MeshDefinition {
    fn add_leaf_source(&mut self, name: String) {
        self.sources.push(MeshSource {
            name,
            vertices: self.mesh.vertex_count(),
            flat_vertices: self.mesh.flat_vertex_count(),
        });
    }

    fn append_source(&mut self, other: Self) {
        self.mesh.append(&other.mesh);
        self.sources.extend(other.sources);
    }

    fn radial(&mut self, count: usize, start: f64, step: f64) {
        self.mesh.repeat(count, |copy, i| {
            copy.rotate([0.0, 0.0, start + i as f64 * step], false)
        });
        repeat_sources(&mut self.sources, count);
    }

    fn linear(&mut self, count: usize, offset: [f64; 3]) {
        self.mesh.repeat(count, |copy, i| {
            copy.translate(offset.map(|value| i as f64 * value))
        });
        repeat_sources(&mut self.sources, count);
    }

    fn mirror(&mut self, axis: usize) {
        self.mesh.mirror(axis);
        repeat_sources(&mut self.sources, 2);
    }

    fn flatten_normals(&mut self) {
        flatten_normals(&mut self.mesh);
        for source in &mut self.sources {
            source.vertices = source.flat_vertices;
        }
    }

    fn valid_adjusted_transform(&self) -> bool {
        if self.adjust_scale.contains(&0.0) {
            return self
                .mesh
                .output_positions(self.adjust_scale)
                .flatten()
                .all(f32::is_finite);
        }
        self.adjust_scale == [1.0; 3] || self.mesh.valid_transform(self.adjust_scale)
    }
}

fn repeat_sources(sources: &mut [MeshSource], count: usize) {
    for source in sources {
        source.vertices *= count;
        source.flat_vertices *= count;
    }
}

fn scaled_position(point: [f64; 3], factors: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| point[axis] * factors[axis])
}

fn scaled_normal(normal: [f64; 3], factors: [f64; 3]) -> [f64; 3] {
    normalized(std::array::from_fn(|axis| normal[axis] / factors[axis]))
}

fn normalized([x, y, z]: [f64; 3]) -> [f64; 3] {
    let length = x.hypot(y).hypot(z);
    [x / length, y / length, z / length]
}

/// 度で指定した角度の正弦と余弦を返す。90 度の倍数では厳密値を返す。
pub fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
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

/// 単一の立体の生成に使う寸法と分割数。呼び出し側で検証して渡す。
pub enum Geometry {
    Box {
        size: [f32; 3],
        segments: usize,
    },
    Cylinder {
        radius: f32,
        length: f32,
        segments: usize,
    },
    Cone {
        radius: f32,
        length: f32,
        segments: usize,
    },
    Torus {
        major_radius: f32,
        tube_radius: f32,
        axial_radius: f32,
        segments: usize,
        tube_segments: usize,
    },
    Sphere {
        radius: f32,
        segments: usize,
        rings: usize,
    },
    Tube {
        outer_radius: f32,
        inner_radius: f32,
        length: f32,
        segments: usize,
    },
    Extrusion(Extrusion),
    Lathe(Lathe),
}

impl Geometry {
    pub fn vertex_count(&self) -> usize {
        match *self {
            Self::Box { segments, .. } => 8 + 8 * (segments + 1),
            Self::Cylinder { segments, .. } => 4 * (segments + 1),
            Self::Cone { segments, .. } => 3 * segments + 2,
            Self::Torus {
                segments,
                tube_segments,
                ..
            } => (segments + 1) * (tube_segments + 1),
            Self::Sphere {
                segments, rings, ..
            } => (segments + 1) * (rings - 1) + 2 * segments,
            Self::Tube { segments, .. } => 8 * segments + 4,
            Self::Extrusion(ref extrusion) => extrusion.vertex_count(),
            Self::Lathe(ref lathe) => lathe.vertex_count(),
        }
    }

    fn mesh(&self) -> Mesh {
        let mut mesh = mesh_with_capacity(self.vertex_count());
        match *self {
            Self::Box { size, segments } => build_box(&mut mesh, size, segments),
            Self::Cylinder {
                radius,
                length,
                segments,
            } => build_cylinder(&mut mesh, radius, length, segments),
            Self::Cone {
                radius,
                length,
                segments,
            } => build_cone(&mut mesh, radius, length, segments),
            Self::Torus {
                major_radius,
                tube_radius,
                axial_radius,
                segments,
                tube_segments,
            } => build_torus(
                &mut mesh,
                major_radius,
                tube_radius,
                axial_radius,
                segments,
                tube_segments,
            ),
            Self::Sphere {
                radius,
                segments,
                rings,
            } => build_segmented_sphere(&mut mesh, radius, segments, rings),
            Self::Tube {
                outer_radius,
                inner_radius,
                length,
                segments,
            } => build_tube(&mut mesh, outer_radius, inner_radius, length, segments),
            Self::Extrusion(ref extrusion) => extrusion.build(&mut mesh),
            Self::Lathe(ref lathe) => lathe.build(&mut mesh),
        }
        debug_assert_eq!(mesh.positions.len(), self.vertex_count());
        mesh
    }

    pub fn evaluate(&self) -> EvaluatedMesh {
        evaluated_mesh(self.mesh())
    }
}

fn mesh_with_capacity(vertices: usize) -> Mesh {
    Mesh {
        positions: Vec::with_capacity(vertices),
        normals: Vec::with_capacity(vertices),
        uvs: Vec::with_capacity(vertices),
        indices: Vec::new(),
    }
}

fn build_box(mesh: &mut Mesh, size: [f32; 3], segments: usize) {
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
    let uvs = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    for (face, (corners, normal)) in faces.into_iter().enumerate() {
        let base = mesh.positions.len() as u32;
        if face < 2 || segments == 1 {
            mesh.positions.extend(corners);
            mesh.normals.extend([normal; 4]);
            mesh.uvs.extend(uvs);
            add_quad(mesh, [base, base + 1, base + 2, base + 3], false);
            continue;
        }

        let vertical_first = corners[1][2] == z;
        let edges = if vertical_first {
            [[0, 1], [3, 2]]
        } else {
            [[0, 3], [1, 2]]
        };
        for row in 0..=segments {
            let t = row as f64 / segments as f64;
            let height = (f64::from(-z) * (1.0 - t) + f64::from(z) * t) as f32;
            for [bottom, top] in edges {
                let [x, y, _] = corners[bottom];
                mesh.positions.push([x, y, height]);
                mesh.normals.push(normal);
                mesh.uvs.push(std::array::from_fn(|axis| {
                    uvs[bottom][axis] * (1.0 - t as f32) + uvs[top][axis] * t as f32
                }));
            }
            if row != 0 {
                let a = base + 2 * (row as u32 - 1);
                add_quad(mesh, [a, a + 1, a + 3, a + 2], vertical_first);
            }
        }
    }
}

/// XY 平面で +X から +Y に向けて円周を等分する点を返す。始点は 1 回だけ含める。
pub fn cylinder_ring(radius: f32, segments: usize) -> Vec<[f32; 2]> {
    (0..segments)
        .map(|index| {
            let (sine, cosine) = if segments.is_multiple_of(4) {
                let quarter = segments / 4;
                let angle = std::f64::consts::FRAC_PI_2 * (index % quarter) as f64 / quarter as f64;
                let (sine, cosine) = angle.sin_cos();
                match index / quarter {
                    0 => (sine, cosine),
                    1 => (cosine, -sine),
                    2 => (-sine, -cosine),
                    _ => (-cosine, sine),
                }
            } else {
                sin_cos_degrees(360.0 * index as f64 / segments as f64)
            };
            [cosine, sine].map(|value| ((value + 0.0) * f64::from(radius)) as f32 + 0.0)
        })
        .collect()
}

fn build_cylinder(mesh: &mut Mesh, radius: f32, length: f32, segments: usize) {
    let half = length / 2.0;
    let ring = cylinder_ring(radius, segments);
    let outward = cylinder_ring(1.0, segments);
    mesh.indices.reserve(12 * segments);
    for (z, sign) in [(-half, -1.0), (half, 1.0)] {
        add_round_cap(mesh, &ring, &outward, z, sign);
    }
    add_cylinder_side(mesh, &ring, &outward, half, 1.0);
}

fn add_cylinder_side(
    mesh: &mut Mesh,
    ring: &[[f32; 2]],
    outward: &[[f32; 2]],
    half: f32,
    sign: f32,
) {
    let sides = ring.len() as u32;
    let side = mesh.positions.len() as u32;
    for i in 0..=ring.len() {
        let ring_index = i % ring.len();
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

fn build_torus(
    mesh: &mut Mesh,
    major_radius: f32,
    tube_radius: f32,
    axial_radius: f32,
    segments: usize,
    rows: usize,
) {
    let [major, tube, axial] = [major_radius, tube_radius, axial_radius].map(f64::from);
    let stride = (segments + 1) as u32;
    mesh.indices.reserve(6 * segments * rows);
    for row in 0..=rows {
        let v = row as f64 / rows as f64;
        let (sine, cosine) = sin_cos_degrees(v * 360.0);
        let radius = major + tube * cosine;
        // Scale the ellipse gradient by tube * axial before normalizing.
        let radial_normal = axial * cosine;
        let z_normal = tube * sine;
        let norm = radial_normal.hypot(z_normal);
        for column in 0..=segments {
            let u = column as f64 / segments as f64;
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
            add_round_strip(mesh, (row - 1) as u32 * stride, segments);
        }
    }
}

fn add_round_strip(mesh: &mut Mesh, start: u32, segments: usize) {
    let stride = (segments + 1) as u32;
    for column in 0..segments as u32 {
        let a = start + column;
        add_quad(mesh, [a, a + 1, a + stride + 1, a + stride], false);
    }
}

/// Builds an origin-centered sphere with 32 longitudes and 16 latitudes.
/// The radius is a positive, finite length in meters.
pub fn build_sphere(radius: f32) -> Mesh {
    Geometry::Sphere {
        radius,
        segments: DEFAULT_ROUND_SEGMENTS,
        rings: DEFAULT_ROUND_ROWS,
    }
    .mesh()
}

fn build_segmented_sphere(mesh: &mut Mesh, radius: f32, segments: usize, rows: usize) {
    let stride = (segments + 1) as u32;
    mesh.indices.reserve(6 * segments * (rows - 1));
    for row in 1..rows {
        let v = row as f64 / rows as f64;
        let (z, radial) = sin_cos_degrees(180.0 * v - 90.0);
        for column in 0..=segments {
            let u = column as f64 / segments as f64;
            let (y, x) = sin_cos_degrees(u * 360.0);
            let normal = [radial * x, radial * y, z];
            mesh.positions
                .push(normal.map(|n| (n * f64::from(radius)) as f32));
            mesh.normals.push(normal.map(|n| n as f32));
            mesh.uvs.push([u as f32, v as f32]);
        }
        if row > 1 {
            add_round_strip(mesh, (row - 2) as u32 * stride, segments);
        }
    }
    let top_ring = (rows - 2) as u32 * stride;
    for column in 0..segments as u32 {
        let u = (column as f32 + 0.5) / segments as f32;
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
}

fn build_tube(mesh: &mut Mesh, outer_radius: f32, inner_radius: f32, length: f32, segments: usize) {
    let half = length / 2.0;
    let outer = cylinder_ring(outer_radius, segments);
    let inner = cylinder_ring(inner_radius, segments);
    let outward = cylinder_ring(1.0, segments);
    mesh.indices.reserve(24 * segments);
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
        let sides = segments as u32;
        for i in 0..sides {
            let a = base + 2 * i;
            let b = base + 2 * ((i + 1) % sides);
            add_quad(mesh, [a, b, b + 1, a + 1], sign < 0.0);
        }
    }
    add_cylinder_side(mesh, &outer, &outward, half, 1.0);
    add_cylinder_side(mesh, &inner, &outward, half, -1.0);
}

fn build_cone(mesh: &mut Mesh, radius: f32, length: f32, segments: usize) {
    let sides = segments as u32;
    let half = length / 2.0;
    let ring = cylinder_ring(radius, segments);
    let outward = cylinder_ring(1.0, segments);
    let length = f64::from(length);
    let radius = f64::from(radius);
    let normal_length = length.hypot(radius);
    let side_normal = |x: f64, y: f64| {
        [x * length, y * length, radius].map(|value| (value / normal_length) as f32)
    };
    mesh.indices.reserve(6 * segments);
    for i in 0..=segments {
        let [x, y] = ring[i % segments];
        let [nx, ny] = outward[i % segments].map(f64::from);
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
        mesh.indices.extend([i, i + 1, sides + 1 + i]);
    }
    add_round_cap(mesh, &ring, &outward, -half, -1.0);
}

pub(super) fn add_round_cap(
    mesh: &mut Mesh,
    ring: &[[f32; 2]],
    outward: &[[f32; 2]],
    z: f32,
    sign: f32,
) {
    let segments = ring.len();
    let sides = segments as u32;
    let center = mesh.positions.len() as u32;
    mesh.positions.push([0.0, 0.0, z]);
    mesh.uvs.push([0.5, 0.5]);
    for (&[x, y], &[nx, ny]) in ring.iter().zip(outward) {
        mesh.positions.push([x, y, z]);
        mesh.uvs.push([0.5 + nx / 2.0, 0.5 + ny / 2.0]);
    }
    mesh.normals
        .extend(std::iter::repeat_n([0.0, 0.0, sign], segments + 1));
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
