use std::collections::HashSet;

use crate::{
    BladeColor, BladeMaterial, Geometry, MAX_EMISSION, MAX_GRADIENT_STOPS, MAX_MESHES, MAX_TRAILS,
    MAX_VERTICES, MeshDefinition, MeshKind, SaberDefinition, TrailBlend, TrailColor,
    TrailDefinition, TrailKind,
    extrusion::{Extrusion, MAX_SECTION_POINTS, Section, SectionPoint, VERTICES_PER_SECTION_POINT},
    frame::FrameProgram,
    valid_dimension,
};

use super::{
    PLAYER_COLOR, color_code,
    surface_api::{SURFACE_BYTES, decode_surface, encode_surface},
};

pub(super) const DEFINITION_HEADER: [u8; 4] = *b"SSB\x0C";
const DIMENSION_BYTES: usize = 3 * size_of::<f32>();
const MATERIAL_BYTES: usize = 2 * size_of::<u32>();
const POINT_BYTES: usize = 2 * size_of::<f32>() + size_of::<u32>();
const MIN_TRAIL_BYTES: usize =
    size_of::<u32>() + size_of::<u64>() + 6 * size_of::<f32>() + 4 * size_of::<u32>();
const SOLID: u32 = 0;
const GRADIENT: u32 = 1;

const BOX: u32 = 0;
const CYLINDER: u32 = 1;
const EXTRUSION: u32 = 2;
const STOCK: u32 = 0;
const PLANE: u32 = 1;
const LINE: u32 = 2;
const ADDITIVE: u32 = 0;
const ALPHA: u32 = 1;
const MIN_MESH_BYTES: usize = 2 * size_of::<u32>()
    + DIMENSION_BYTES
    + size_of::<u64>()
    + 1
    + 2 * size_of::<f32>()
    + MATERIAL_BYTES;

pub(super) fn encode_definition(definition: &SaberDefinition) -> Vec<u8> {
    let meshes = encode_meshes(definition);
    let trails = encode_trails(definition);
    let frame = definition
        .frame_program()
        .map(FrameProgram::bytes)
        .unwrap_or_default();
    let mut bytes = DEFINITION_HEADER.to_vec();
    bytes.extend((meshes.len() as u64).to_le_bytes());
    bytes.extend((trails.len() as u64).to_le_bytes());
    bytes.extend((frame.len() as u64).to_le_bytes());
    bytes.extend(meshes);
    for mesh in definition.meshes() {
        encode_surface(&mut bytes, &mesh.material.surface);
    }
    bytes.extend(trails);
    bytes.extend(frame);
    bytes
}

fn encode_meshes(definition: &SaberDefinition) -> Vec<u8> {
    let mut bytes = Vec::new();
    let count = u32::try_from(definition.meshes().len()).expect("native mesh count fits in u32");
    bytes.extend(count.to_le_bytes());
    for mesh in definition.meshes() {
        let geometry = match &mesh.geometry {
            Geometry::Box(_) => BOX,
            Geometry::Cylinder { .. } => CYLINDER,
            Geometry::Extrusion(_) => EXTRUSION,
        };
        bytes.extend((mesh.kind() as u32).to_le_bytes());
        bytes.extend(geometry.to_le_bytes());
        encode_floats(&mut bytes, mesh.translation);
        bytes.extend((mesh.name().len() as u64).to_le_bytes());
        bytes.extend_from_slice(mesh.name().as_bytes());
        encode_geometry(&mut bytes, mesh);
    }
    bytes
}

fn encode_trails(definition: &SaberDefinition) -> Vec<u8> {
    let mut bytes = Vec::new();
    let count = u32::try_from(definition.trails().len()).expect("native trail count fits in u32");
    bytes.extend(count.to_le_bytes());
    for trail in definition.trails() {
        bytes.extend((trail.kind() as u32).to_le_bytes());
        bytes.extend((trail.name().len() as u64).to_le_bytes());
        bytes.extend_from_slice(trail.name().as_bytes());
        encode_floats(
            &mut bytes,
            [
                trail.bottom_m(),
                trail.top_m(),
                trail.z_m(),
                trail.width_m(),
                trail.duration_s(),
                trail.opacity(),
            ],
        );
        match trail.color() {
            TrailColor::Solid(color) => {
                bytes.extend(SOLID.to_le_bytes());
                bytes.extend(color_code(*color).to_le_bytes());
            }
            TrailColor::Gradient(stops) => {
                bytes.extend(GRADIENT.to_le_bytes());
                bytes.extend((stops.len() as u32).to_le_bytes());
                for stop in stops {
                    bytes.extend(stop.position.to_le_bytes());
                    bytes.extend(color_code(stop.color).to_le_bytes());
                }
            }
        }
        bytes.extend(trail.emission().to_le_bytes());
        let blend = match trail.blend() {
            TrailBlend::Additive => ADDITIVE,
            TrailBlend::Alpha => ALPHA,
        };
        bytes.extend(blend.to_le_bytes());
    }
    bytes
}

fn encode_geometry(bytes: &mut Vec<u8>, mesh: &MeshDefinition) {
    match &mesh.geometry {
        Geometry::Box(dimensions) => {
            encode_floats(bytes, *dimensions);
            encode_material(bytes, mesh.material());
        }
        Geometry::Cylinder { radius, length } => {
            encode_floats(bytes, [*radius, *length]);
            encode_material(bytes, mesh.material());
        }
        Geometry::Extrusion(extrusion) => encode_extrusion(bytes, extrusion, mesh.material()),
    }
}

fn encode_extrusion(bytes: &mut Vec<u8>, extrusion: &Extrusion, material: BladeMaterial) {
    bytes.extend((extrusion.section.points.len() as u32).to_le_bytes());
    encode_floats(bytes, [extrusion.length, extrusion.end_scale]);
    encode_material(bytes, material);
    for point in &extrusion.section.points {
        encode_floats(bytes, point.position);
        bytes.extend(u32::from(point.smooth).to_le_bytes());
    }
}

fn encode_material(bytes: &mut Vec<u8>, material: BladeMaterial) {
    bytes.extend(color_code(material.color).to_le_bytes());
    bytes.extend(material.emission.to_le_bytes());
}

fn encode_floats<const N: usize>(bytes: &mut Vec<u8>, values: [f32; N]) {
    for value in values {
        bytes.extend(value.to_le_bytes());
    }
}

pub(super) fn decode_definition(bytes: &[u8]) -> Option<SaberDefinition> {
    let mut reader = Reader {
        bytes: bytes.strip_prefix(&DEFINITION_HEADER)?,
    };
    let mesh_length = reader.length()?;
    let trail_length = reader.length()?;
    let frame_length = reader.length()?;
    let (mesh_records, payload) = reader.bytes.split_at_checked(mesh_length)?;
    let mut meshes = Reader {
        bytes: mesh_records,
    }
    .meshes()?;
    let (surface_records, payload) = payload.split_at_checked(meshes.len() * SURFACE_BYTES)?;
    let (trail_records, frame) = payload.split_at_checked(trail_length)?;
    if frame.len() != frame_length {
        return None;
    }

    for (mesh, record) in meshes.iter_mut().zip(surface_records.as_chunks().0) {
        mesh.material.surface = decode_surface(record)?;
    }
    let trails = Reader {
        bytes: trail_records,
    }
    .trails()?;
    let frame = if frame.is_empty() {
        None
    } else {
        Some(FrameProgram::decode(frame, meshes.len(), trails.len())?)
    };
    Some(SaberDefinition {
        parameters: Vec::new(),
        meshes,
        trails,
        frame,
    })
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn meshes(&mut self) -> Option<Vec<MeshDefinition>> {
        let count = self.u32()? as usize;
        if count > MAX_MESHES || count > self.bytes.len() / MIN_MESH_BYTES {
            return None;
        }
        let mut meshes = Vec::new();
        let mut names = HashSet::new();
        let mut has_blade = false;
        let mut remaining_vertices = MAX_VERTICES;
        for _ in 0..count {
            let kind = match self.u32()? {
                0 => MeshKind::Blade,
                1 => MeshKind::Grip,
                _ => return None,
            };
            let geometry_code = self.u32()?;
            let translation = self.floats()?;
            let name_len = self.length()?;
            let (name, remainder) = self.bytes.split_at_checked(name_len)?;
            self.bytes = remainder;
            let name = str::from_utf8(name).ok()?;
            if !valid_mesh_name(name) || !names.insert((kind, name)) {
                return None;
            }

            let (geometry, material) = match geometry_code {
                BOX => {
                    let dimensions = self.floats()?;
                    if !dimensions.iter().all(|&axis| valid_dimension(axis, true)) {
                        return None;
                    }
                    (Geometry::Box(dimensions), self.material()?)
                }
                CYLINDER => {
                    let [radius, length] = self.floats()?;
                    if !valid_dimension(radius, false) || !valid_dimension(length, true) {
                        return None;
                    }
                    (Geometry::Cylinder { radius, length }, self.material()?)
                }
                EXTRUSION => self.extrusion(remaining_vertices)?,
                _ => return None,
            };
            remaining_vertices = remaining_vertices.checked_sub(geometry.vertex_count())?;
            if !geometry.valid_translation(translation) {
                return None;
            }
            let mut mesh = MeshDefinition::new(name, kind, geometry, material);
            mesh.translation = translation;
            meshes.push(mesh);
            has_blade |= kind == MeshKind::Blade;
        }
        (has_blade && self.bytes.is_empty()).then_some(meshes)
    }

    fn trails(&mut self) -> Option<Vec<TrailDefinition>> {
        let count = self.u32()? as usize;
        if count > MAX_TRAILS || count > self.bytes.len() / MIN_TRAIL_BYTES {
            return None;
        }
        let mut trails = Vec::new();
        let mut names = HashSet::new();
        let mut has_stock = false;
        for _ in 0..count {
            let kind = match self.u32()? {
                STOCK => TrailKind::Stock,
                PLANE => TrailKind::Plane,
                LINE => TrailKind::Line,
                _ => return None,
            };
            let name_len = self.length()?;
            let (name, remainder) = self.bytes.split_at_checked(name_len)?;
            self.bytes = remainder;
            let name = str::from_utf8(name).ok()?;
            if !valid_mesh_name(name) || !names.insert(name) {
                return None;
            }
            let [bottom, top, z, width, duration, opacity] = self.floats()?;
            let color = match self.u32()? {
                SOLID => TrailColor::Solid(self.color()?),
                GRADIENT => {
                    let stop_count = self.u32()? as usize;
                    if !(2..=MAX_GRADIENT_STOPS).contains(&stop_count) {
                        return None;
                    }
                    let mut stops = Vec::with_capacity(stop_count);
                    let mut previous = f32::NEG_INFINITY;
                    for _ in 0..stop_count {
                        let [position] = self.floats()?;
                        if !position.is_finite()
                            || !(0.0..=1.0).contains(&position)
                            || position < previous
                        {
                            return None;
                        }
                        previous = position;
                        stops.push(crate::GradientStop {
                            position,
                            color: self.color()?,
                        });
                    }
                    TrailColor::Gradient(stops)
                }
                _ => return None,
            };
            let [emission] = self.floats()?;
            let blend = match self.u32()? {
                ADDITIVE => TrailBlend::Additive,
                ALPHA => TrailBlend::Alpha,
                _ => return None,
            };
            if !bottom.is_finite()
                || !top.is_finite()
                || !z.is_finite()
                || !width.is_finite()
                || !duration.is_finite()
                || !opacity.is_finite()
                || !emission.is_finite()
            {
                return None;
            }
            if duration <= 0.0
                || duration > 2.0
                || !(0.0..=1.0).contains(&opacity)
                || !(0.0..=MAX_EMISSION as f32).contains(&emission)
            {
                return None;
            }
            match kind {
                TrailKind::Stock => {
                    if has_stock
                        || blend != TrailBlend::Additive
                        || bottom != 0.0
                        || top != 0.0
                        || z != 0.0
                        || width != 0.0
                    {
                        return None;
                    }
                    has_stock = true;
                }
                TrailKind::Plane => {
                    if bottom < 0.0 || top <= bottom || z != 0.0 || width != 0.0 {
                        return None;
                    }
                }
                TrailKind::Line => {
                    if z < 0.0 || width <= 0.0 || width > 0.1 || bottom != 0.0 || top != 0.0 {
                        return None;
                    }
                }
            }
            trails.push(TrailDefinition {
                name: name.into(),
                kind,
                bottom,
                top,
                z,
                width,
                duration,
                opacity,
                color,
                emission,
                blend,
            });
        }
        self.bytes.is_empty().then_some(trails)
    }

    fn extrusion(&mut self, vertex_budget: usize) -> Option<(Geometry, BladeMaterial)> {
        let count = self.u32()? as usize;
        if !(3..=MAX_SECTION_POINTS).contains(&count)
            || count > vertex_budget / VERTICES_PER_SECTION_POINT
        {
            return None;
        }
        let [length, end_scale] = self.floats()?;
        let material = self.material()?;
        let (encoded_points, remainder) = self.bytes.split_at_checked(count * POINT_BYTES)?;
        self.bytes = remainder;
        let mut encoded_points = Reader {
            bytes: encoded_points,
        };
        let mut points = Vec::with_capacity(count);
        for _ in 0..count {
            let position = encoded_points.floats()?;
            let smooth = match encoded_points.u32()? {
                0 => false,
                1 => true,
                _ => return None,
            };
            points.push(SectionPoint { position, smooth });
        }
        let extrusion = Extrusion::new(Section::new(points)?, length, end_scale).ok()?;
        Some((Geometry::Extrusion(extrusion), material))
    }

    fn material(&mut self) -> Option<BladeMaterial> {
        let color = self.color()?;
        let [emission] = self.floats()?;
        if !(0.0..=MAX_EMISSION as f32).contains(&emission) {
            return None;
        }
        Some(BladeMaterial { color, emission })
    }

    fn color(&mut self) -> Option<BladeColor> {
        Some(match self.u32()? {
            PLAYER_COLOR => BladeColor::PlayerColor,
            fixed @ 0..=0x00FF_FFFF => {
                let [_, red, green, blue] = fixed.to_be_bytes();
                BladeColor::FixedSrgb([red, green, blue])
            }
            _ => return None,
        })
    }

    fn floats<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut values = [0.0; N];
        for value in &mut values {
            *value = f32::from_le_bytes(self.array()?);
        }
        Some(values)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.array()?))
    }

    fn length(&mut self) -> Option<usize> {
        usize::try_from(u64::from_le_bytes(self.array()?)).ok()
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (value, remainder) = self.bytes.split_first_chunk()?;
        self.bytes = remainder;
        Some(*value)
    }
}

fn valid_mesh_name(name: &str) -> bool {
    let mut name = name.bytes();
    name.next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && name.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}
