use std::collections::HashSet;

use crate::{
    BladeColor, BladeMaterial, Geometry, MAX_EMISSION, MAX_MESHES, MAX_VERTICES, MeshDefinition,
    MeshKind, SaberDefinition,
    extrusion::{Extrusion, MAX_SECTION_POINTS, Section, SectionPoint, VERTICES_PER_SECTION_POINT},
    frame::FrameProgram,
    valid_dimension,
};

use super::{
    MaterialResult, PLAYER_COLOR,
    surface_api::{SURFACE_BYTES, decode_surface, encode_surface},
};

pub(super) const DEFINITION_V1_HEADER: [u8; 4] = *b"SSB\x01";
pub(super) const DEFINITION_V2_HEADER: [u8; 4] = *b"SSB\x02";
pub(super) const DEFINITION_V3_HEADER: [u8; 4] = *b"SSB\x03";
pub(super) const DEFINITION_V4_HEADER: [u8; 4] = *b"SSB\x04";
pub(super) const DEFINITION_V5_HEADER: [u8; 4] = *b"SSB\x05";
const DEFINITION_V6_HEADER: [u8; 4] = *b"SSB\x06";
const DEFINITION_V7_HEADER: [u8; 4] = *b"SSB\x07";
const DIMENSION_BYTES: usize = 3 * size_of::<f32>();
const MATERIAL_BYTES: usize = 2 * size_of::<u32>();
const PART_BYTES: usize = DIMENSION_BYTES + MATERIAL_BYTES;
const POINT_BYTES: usize = 2 * size_of::<f32>() + size_of::<u32>();

const LEGACY_BOX: u32 = 0;
const BOX: u32 = 1;
const CYLINDER: u32 = 2;
const EXTRUSION: u32 = 3;
const MIN_MESH_BYTES: usize = 2 * size_of::<u32>()
    + DIMENSION_BYTES
    + size_of::<u64>()
    + 1
    + 2 * size_of::<f32>()
    + MATERIAL_BYTES;

pub(super) fn encode_definition(definition: &SaberDefinition) -> Vec<u8> {
    let static_definition = encode_static(definition);
    if definition
        .meshes()
        .iter()
        .any(|mesh| !mesh.material.surface.is_empty())
    {
        let frame = definition
            .frame
            .as_ref()
            .map(FrameProgram::bytes)
            .unwrap_or_default();
        let mut bytes = DEFINITION_V7_HEADER.to_vec();
        bytes.extend((static_definition.len() as u64).to_le_bytes());
        bytes.extend((frame.len() as u64).to_le_bytes());
        bytes.extend(static_definition);
        for mesh in definition.meshes() {
            encode_surface(&mut bytes, mesh.material.surface);
        }
        bytes.extend(frame);
        return bytes;
    }
    let Some(frame) = &definition.frame else {
        return static_definition;
    };
    let mut bytes = DEFINITION_V6_HEADER.to_vec();
    bytes.extend((static_definition.len() as u64).to_le_bytes());
    bytes.extend(static_definition);
    bytes.extend(frame.bytes());
    bytes
}

fn encode_static(definition: &SaberDefinition) -> Vec<u8> {
    let (blade, handle) = match definition.meshes() {
        [blade] => (blade, None),
        [blade, handle] if is_legacy_box(handle, MeshKind::Grip, "handle") => (blade, Some(handle)),
        _ => return encode_named(definition),
    };
    let mut bytes = Vec::new();
    match &blade.geometry {
        Geometry::LegacyBox(dimensions) if is_legacy_box(blade, MeshKind::Blade, "blade") => {
            bytes.extend(if handle.is_some() {
                DEFINITION_V3_HEADER
            } else {
                DEFINITION_V2_HEADER
            });
            encode_box(&mut bytes, *dimensions, blade.material());
        }
        Geometry::Extrusion(extrusion)
            if blade.name() == "body"
                && blade.kind() == MeshKind::Blade
                && blade.translation == [0.0; 3] =>
        {
            bytes.extend(DEFINITION_V4_HEADER);
            encode_extrusion(&mut bytes, extrusion, blade.material());
        }
        _ => return encode_named(definition),
    }
    if let Some(handle) = handle {
        encode_geometry(&mut bytes, handle);
    }
    bytes
}

fn is_legacy_box(mesh: &MeshDefinition, kind: MeshKind, name: &str) -> bool {
    mesh.kind() == kind && mesh.name() == name && matches!(mesh.geometry, Geometry::LegacyBox(_))
}

fn encode_named(definition: &SaberDefinition) -> Vec<u8> {
    let mut bytes = DEFINITION_V5_HEADER.to_vec();
    let count = u32::try_from(definition.meshes().len()).expect("native mesh count fits in u32");
    bytes.extend(count.to_le_bytes());
    for mesh in definition.meshes() {
        let geometry = match &mesh.geometry {
            Geometry::LegacyBox(_) => LEGACY_BOX,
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

fn encode_geometry(bytes: &mut Vec<u8>, mesh: &MeshDefinition) {
    match &mesh.geometry {
        Geometry::LegacyBox(dimensions) | Geometry::Box(dimensions) => {
            encode_box(bytes, *dimensions, mesh.material());
        }
        Geometry::Cylinder { radius, length } => {
            encode_floats(bytes, [*radius, *length]);
            encode_material(bytes, mesh.material());
        }
        Geometry::Extrusion(extrusion) => encode_extrusion(bytes, extrusion, mesh.material()),
    }
}

fn encode_box(bytes: &mut Vec<u8>, dimensions: [f32; 3], material: BladeMaterial) {
    encode_floats(bytes, dimensions);
    encode_material(bytes, material);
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
    let result = MaterialResult::from(material);
    bytes.extend(result.color_srgb.to_le_bytes());
    bytes.extend(result.emission.to_le_bytes());
}

fn encode_floats<const N: usize>(bytes: &mut Vec<u8>, values: [f32; N]) {
    for value in values {
        bytes.extend(value.to_le_bytes());
    }
}

pub(super) fn decode_definition(bytes: &[u8]) -> Option<SaberDefinition> {
    if let Some(payload) = bytes.strip_prefix(&DEFINITION_V7_HEADER) {
        decode_surfaced(payload)
    } else if let Some(payload) = bytes.strip_prefix(&DEFINITION_V6_HEADER) {
        let (length, payload) = payload.split_first_chunk()?;
        let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
        let (static_definition, frame) = payload.split_at_checked(length)?;
        let mut definition = decode_static(static_definition)?;
        definition.frame = Some(FrameProgram::decode(frame, definition.meshes().len())?);
        Some(definition)
    } else {
        decode_static(bytes)
    }
}

fn decode_surfaced(payload: &[u8]) -> Option<SaberDefinition> {
    let mut reader = Reader { bytes: payload };
    let static_length = usize::try_from(u64::from_le_bytes(reader.array()?)).ok()?;
    let frame_length = usize::try_from(u64::from_le_bytes(reader.array()?)).ok()?;
    let (static_blob, surfaced) = reader.bytes.split_at_checked(static_length)?;
    let mut definition = decode_static(static_blob)?;
    let surface_length = definition.meshes().len() * SURFACE_BYTES;
    let (surface_records, frame) = surfaced.split_at_checked(surface_length)?;
    if frame.len() != frame_length {
        return None;
    }

    let mut has_surface = false;
    for (mesh, record) in definition
        .meshes
        .iter_mut()
        .zip(surface_records.as_chunks().0)
    {
        mesh.material.surface = decode_surface(record)?;
        has_surface |= !mesh.material.surface.is_empty();
    }
    if !has_surface {
        return None;
    }
    if !frame.is_empty() {
        definition.frame = Some(FrameProgram::decode(frame, definition.meshes().len())?);
    }
    Some(definition)
}

fn decode_static(bytes: &[u8]) -> Option<SaberDefinition> {
    let (header, payload) = bytes.split_first_chunk()?;
    let mut input = Reader { bytes: payload };
    let (name, geometry, material, has_handle) = match (*header, payload.len()) {
        (DEFINITION_V1_HEADER, DIMENSION_BYTES) => (
            "blade",
            input.box_geometry(LEGACY_BOX)?,
            BladeMaterial::default(),
            false,
        ),
        (DEFINITION_V2_HEADER, PART_BYTES) => (
            "blade",
            input.box_geometry(LEGACY_BOX)?,
            input.material()?,
            false,
        ),
        (DEFINITION_V3_HEADER, n) if n == 2 * PART_BYTES => (
            "blade",
            input.box_geometry(LEGACY_BOX)?,
            input.material()?,
            true,
        ),
        (DEFINITION_V4_HEADER, _) => {
            let (extrusion, material) = input.extrusion(MAX_VERTICES)?;
            ("body", extrusion, material, !input.bytes.is_empty())
        }
        (DEFINITION_V5_HEADER, _) => return input.named_meshes(),
        _ => return None,
    };
    let mut meshes = vec![MeshDefinition::new(
        name,
        MeshKind::Blade,
        geometry,
        material,
    )];
    if has_handle {
        meshes.push(MeshDefinition::new(
            "handle",
            MeshKind::Grip,
            input.box_geometry(LEGACY_BOX)?,
            input.material()?,
        ));
    }
    input.bytes.is_empty().then_some(SaberDefinition {
        meshes,
        frame: None,
    })
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn named_meshes(&mut self) -> Option<SaberDefinition> {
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
            let name_len = usize::try_from(u64::from_le_bytes(self.array()?)).ok()?;
            let (name, remainder) = self.bytes.split_at_checked(name_len)?;
            self.bytes = remainder;
            let name = str::from_utf8(name).ok()?;
            if !valid_mesh_name(name) || !names.insert((kind, name)) {
                return None;
            }

            let (geometry, material) = match geometry_code {
                LEGACY_BOX | BOX => (self.box_geometry(geometry_code)?, self.material()?),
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
        (has_blade && self.bytes.is_empty()).then_some(SaberDefinition {
            meshes,
            frame: None,
        })
    }

    fn box_geometry(&mut self, geometry_code: u32) -> Option<Geometry> {
        let dimensions = self.floats()?;
        let [width, depth, length] = dimensions;
        if !valid_dimension(width, true)
            || !valid_dimension(depth, true)
            || !valid_dimension(length, geometry_code == BOX)
        {
            return None;
        }
        Some(if geometry_code == BOX {
            Geometry::Box(dimensions)
        } else {
            Geometry::LegacyBox(dimensions)
        })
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
        let color = match self.u32()? {
            PLAYER_COLOR => BladeColor::PlayerColor,
            fixed @ 0..=0x00FF_FFFF => {
                let [_, red, green, blue] = fixed.to_be_bytes();
                BladeColor::FixedSrgb([red, green, blue])
            }
            _ => return None,
        };
        let [emission] = self.floats()?;
        if !(0.0..=MAX_EMISSION as f32).contains(&emission) {
            return None;
        }
        Some(BladeMaterial { color, emission })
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
