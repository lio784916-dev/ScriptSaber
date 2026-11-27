use std::{mem::size_of, panic::catch_unwind, ptr, slice};

use crate::{
    BladeColor, BladeMaterial, Mesh, SaberDefinition, build, build_handle, build_mesh, open,
};

mod definition;
mod frame_api;
mod surface_api;
use definition::{decode_definition, encode_definition};

const PLAYER_COLOR: u32 = 0x0100_0000;

#[repr(i32)]
#[derive(Clone, Copy)]
enum Status {
    Ok = 0,
    BufferTooSmall = 1,
    InvalidSource = 2,
    InvalidDefinition = 3,
    InvalidArgument = 4,
    InternalError = 5,
    PartMissing = 6,
}

#[repr(u32)]
enum Part {
    Blade = 0,
    Handle = 1,
}

impl Part {
    fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Blade),
            1 => Some(Self::Handle),
            _ => None,
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct OpenResult {
    definition_bytes: usize,
    diagnostic_bytes: usize,
    byte_offset: usize,
    line: usize,
    column: usize,
}

#[repr(C)]
#[derive(Default)]
struct BuildResult {
    vertex_count: usize,
    index_count: usize,
}

#[repr(C)]
#[derive(Default)]
struct MaterialResult {
    color_srgb: u32,
    emission: f32,
}

#[repr(C)]
#[derive(Default)]
struct MeshInfoResult {
    name_bytes: usize,
    kind: u32,
    color_srgb: u32,
    emission: f32,
}

impl From<BladeMaterial> for MaterialResult {
    fn from(material: BladeMaterial) -> Self {
        let color_srgb = match material.color {
            BladeColor::PlayerColor => PLAYER_COLOR,
            BladeColor::FixedSrgb([red, green, blue]) => u32::from_be_bytes([0, red, green, blue]),
        };
        Self {
            color_srgb,
            emission: material.emission,
        }
    }
}

#[repr(C)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

/// Opens source bytes into a caller-owned definition or diagnostic buffer.
///
/// # Safety
///
/// Every nonempty range must be live for the duration of the call and inside a
/// single allocation. Source bytes must be initialized. The input, outputs and
/// result must be disjoint, and outputs and result must be exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_open_v1(
    source: *const u8,
    source_len: usize,
    definition: *mut u8,
    definition_capacity: usize,
    diagnostic: *mut u8,
    diagnostic_capacity: usize,
    result: *mut OpenResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(OpenResult::default()) };
    if !valid_buffer(source, source_len)
        || !valid_buffer(definition, definition_capacity)
        || !valid_buffer(diagnostic, diagnostic_capacity)
    {
        return Status::InvalidArgument;
    }

    // SAFETY: The source range has been checked and the caller guarantees its contents.
    let source = unsafe { input_bytes(source, source_len) };
    match catch_unwind(|| open(source).map(|value| encode_definition(&value))) {
        Ok(Ok(bytes)) => {
            let definition_len = bytes.len();
            // SAFETY: The caller provides a writable result record.
            unsafe { (*result).definition_bytes = definition_len };
            if definition_capacity < definition_len {
                return Status::BufferTooSmall;
            }
            // SAFETY: The output is large enough and disjoint from the local bytes.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), definition, definition_len) };
            Status::Ok
        }
        Ok(Err(error)) => {
            let message = error.message.as_bytes();
            // SAFETY: The caller provides a writable result record.
            unsafe {
                result.write(OpenResult {
                    definition_bytes: 0,
                    diagnostic_bytes: message.len(),
                    byte_offset: error.byte_offset,
                    line: error.line,
                    column: error.column,
                });
            }
            if diagnostic_capacity < message.len() {
                return Status::BufferTooSmall;
            }
            if !message.is_empty() {
                // SAFETY: The output is large enough and disjoint from the local message.
                unsafe { ptr::copy_nonoverlapping(message.as_ptr(), diagnostic, message.len()) };
            }
            Status::InvalidSource
        }
        Err(_) => Status::InternalError,
    }
}

/// Builds the blade mesh into caller-owned vertex and index buffers.
///
/// # Safety
///
/// Every nonempty range must be live for the duration of the call and inside a
/// single allocation. Definition bytes must be initialized. The input, outputs
/// and result must be disjoint, and outputs and result must be exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_build_v1(
    definition: *const u8,
    definition_len: usize,
    vertices: *mut Vertex,
    vertex_capacity: usize,
    indices: *mut u32,
    index_capacity: usize,
    result: *mut BuildResult,
) -> Status {
    // SAFETY: The caller supplies the same valid ranges required by the part API.
    unsafe {
        scriptsaber_build_part_v1(
            definition,
            definition_len,
            Part::Blade as u32,
            vertices,
            vertex_capacity,
            indices,
            index_capacity,
            result,
        )
    }
}

/// Builds the selected part into caller-owned vertex and index buffers.
/// The part codes are 0 for blade and 1 for handle.
///
/// # Safety
///
/// Every nonempty range must be live for the duration of the call and inside a
/// single allocation. Definition bytes must be initialized. The input, outputs
/// and result must be disjoint, and outputs and result must be exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_build_part_v1(
    definition: *const u8,
    definition_len: usize,
    part: u32,
    vertices: *mut Vertex,
    vertex_capacity: usize,
    indices: *mut u32,
    index_capacity: usize,
    result: *mut BuildResult,
) -> Status {
    // SAFETY: The caller supplies the same valid ranges required by the shared builder.
    unsafe {
        build_selected_mesh(
            definition,
            definition_len,
            MeshSelection::Part(part),
            (vertices, vertex_capacity),
            (indices, index_capacity),
            result,
        )
    }
}

/// Builds the mesh at the selected index in source order.
///
/// # Safety
///
/// The same range and lifetime requirements as `scriptsaber_build_part_v1` apply.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_build_mesh_v1(
    definition: *const u8,
    definition_len: usize,
    index: u32,
    vertices: *mut Vertex,
    vertex_capacity: usize,
    indices: *mut u32,
    index_capacity: usize,
    result: *mut BuildResult,
) -> Status {
    // SAFETY: The caller supplies the same valid ranges required by the shared builder.
    unsafe {
        build_selected_mesh(
            definition,
            definition_len,
            MeshSelection::Index(index),
            (vertices, vertex_capacity),
            (indices, index_capacity),
            result,
        )
    }
}

enum MeshSelection {
    Part(u32),
    Index(u32),
}

impl MeshSelection {
    fn build(self, value: &SaberDefinition) -> Option<Mesh> {
        match self {
            Self::Part(code) => match Part::from_code(code)? {
                Part::Blade => Some(build(value)),
                Part::Handle => build_handle(value),
            },
            Self::Index(index) => value.meshes().get(index as usize).map(build_mesh),
        }
    }
}

unsafe fn build_selected_mesh(
    definition: *const u8,
    definition_len: usize,
    selection: MeshSelection,
    (vertices, vertex_capacity): (*mut Vertex, usize),
    (indices, index_capacity): (*mut u32, usize),
    result: *mut BuildResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(BuildResult::default()) };
    if !valid_buffer(definition, definition_len)
        || !valid_buffer(vertices, vertex_capacity)
        || !valid_buffer(indices, index_capacity)
    {
        return Status::InvalidArgument;
    }
    if matches!(selection, MeshSelection::Part(code) if Part::from_code(code).is_none()) {
        return Status::InvalidArgument;
    }

    // SAFETY: The definition range has been checked and the caller guarantees its contents.
    let bytes = unsafe { input_bytes(definition, definition_len) };
    let mesh = match catch_unwind(|| {
        let value = decode_definition(bytes).ok_or(Status::InvalidDefinition)?;
        selection.build(&value).ok_or(Status::PartMissing)
    }) {
        Ok(Ok(mesh)) => mesh,
        Ok(Err(status)) => return status,
        Err(_) => return Status::InternalError,
    };
    let vertex_count = mesh.positions.len();
    let index_count = mesh.indices.len();
    if mesh.normals.len() != vertex_count || mesh.uvs.len() != vertex_count {
        return Status::InternalError;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe {
        result.write(BuildResult {
            vertex_count,
            index_count,
        });
    }
    if vertex_capacity < vertex_count || index_capacity < index_count {
        return Status::BufferTooSmall;
    }

    for (index, ((position, normal), uv)) in mesh
        .positions
        .into_iter()
        .zip(mesh.normals)
        .zip(mesh.uvs)
        .enumerate()
    {
        // SAFETY: Both output capacities were checked before any mesh data was written.
        unsafe {
            vertices.add(index).write(Vertex {
                position,
                normal,
                uv,
            });
        }
    }
    if index_count != 0 {
        // SAFETY: The indices output is large enough and disjoint from the local mesh.
        unsafe { ptr::copy_nonoverlapping(mesh.indices.as_ptr(), indices, index_count) };
    }
    Status::Ok
}

/// Reads a mesh's name, block kind, and material at the selected index.
/// The name is written as UTF-8 bytes without a terminator on success.
///
/// # Safety
///
/// Nonempty ranges must be live for the duration of the call and inside a
/// single allocation. Definition bytes must be initialized. Ranges must be
/// disjoint, and both outputs must be exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_mesh_info_v1(
    definition: *const u8,
    definition_len: usize,
    index: u32,
    name: *mut u8,
    name_capacity: usize,
    result: *mut MeshInfoResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(MeshInfoResult::default()) };
    if !valid_buffer(definition, definition_len) || !valid_buffer(name, name_capacity) {
        return Status::InvalidArgument;
    }

    // SAFETY: The definition range has been checked and the caller guarantees its contents.
    let bytes = unsafe { input_bytes(definition, definition_len) };
    let value = match catch_unwind(|| decode_definition(bytes)) {
        Ok(Some(value)) => value,
        Ok(None) => return Status::InvalidDefinition,
        Err(_) => return Status::InternalError,
    };
    let Some(mesh) = value.meshes().get(index as usize) else {
        return Status::PartMissing;
    };
    let mesh_name = mesh.name().as_bytes();
    let material = MaterialResult::from(mesh.material());
    // SAFETY: The caller provides a writable result record.
    unsafe {
        result.write(MeshInfoResult {
            name_bytes: mesh_name.len(),
            kind: mesh.kind() as u32,
            color_srgb: material.color_srgb,
            emission: material.emission,
        });
    }
    if name_capacity < mesh_name.len() {
        return Status::BufferTooSmall;
    }
    // SAFETY: Validated mesh names are nonempty and the caller provides disjoint space.
    unsafe { ptr::copy_nonoverlapping(mesh_name.as_ptr(), name, mesh_name.len()) };
    Status::Ok
}

/// Reads the blade material from a caller-owned definition.
///
/// # Safety
///
/// The input must be initialized, live for the duration of the call and inside
/// a single allocation. The result must be disjoint and exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_material_v1(
    definition: *const u8,
    definition_len: usize,
    result: *mut MaterialResult,
) -> Status {
    // SAFETY: The caller supplies the same valid ranges required by the part API.
    unsafe { scriptsaber_part_material_v1(definition, definition_len, Part::Blade as u32, result) }
}

/// Reads the selected part's material from a caller-owned definition.
/// The part codes are 0 for blade and 1 for handle.
///
/// # Safety
///
/// The input must be initialized, live for the duration of the call and inside
/// a single allocation. The result must be disjoint and exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_part_material_v1(
    definition: *const u8,
    definition_len: usize,
    part: u32,
    result: *mut MaterialResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(MaterialResult::default()) };
    if !valid_buffer(definition, definition_len) {
        return Status::InvalidArgument;
    }
    let Some(part) = Part::from_code(part) else {
        return Status::InvalidArgument;
    };

    // SAFETY: The range has been checked and the caller guarantees its contents.
    let bytes = unsafe { input_bytes(definition, definition_len) };
    match catch_unwind(|| {
        let value = decode_definition(bytes).ok_or(Status::InvalidDefinition)?;
        match part {
            Part::Blade => Ok(value.material()),
            Part::Handle => value.handle_material().ok_or(Status::PartMissing),
        }
    }) {
        Ok(Ok(material)) => {
            // SAFETY: The caller provides a writable result record.
            unsafe { result.write(material.into()) };
            Status::Ok
        }
        Ok(Err(status)) => status,
        Err(_) => Status::InternalError,
    }
}

fn valid_buffer<T>(pointer: *const T, count: usize) -> bool {
    count == 0
        || (!pointer.is_null()
            && pointer.is_aligned()
            && count <= isize::MAX as usize / size_of::<T>())
}

unsafe fn input_bytes<'a>(pointer: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    // SAFETY: The caller supplies a valid, initialized input range for the lifetime of the slice.
    unsafe { slice::from_raw_parts(pointer, len) }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use super::*;
    use crate::Geometry;
    use definition::{
        DEFINITION_V1_HEADER, DEFINITION_V2_HEADER, DEFINITION_V3_HEADER, DEFINITION_V4_HEADER,
        DEFINITION_V5_HEADER,
    };

    const HEADER_BYTES: usize = 4;
    const PART_BYTES: usize = 20;
    const BLADE_ONLY_BYTES: usize = HEADER_BYTES + PART_BYTES;
    const BLADE_AND_HANDLE_BYTES: usize = HEADER_BYTES + 2 * PART_BYTES;

    #[test]
    fn material_round_trips_and_legacy_definitions_receive_defaults() {
        let definition = open(b"saber 0.0\nblade { box { size = (52mm, 32mm, 700mm) } material { color = #1256FF emission = 1.5 } }").unwrap();
        let mut bytes = encode_definition(&definition);
        let len = bytes.len();
        assert_eq!(len, BLADE_ONLY_BYTES);
        assert_eq!(bytes[..HEADER_BYTES], DEFINITION_V2_HEADER);
        assert_eq!(decode_definition(&bytes[..len]), Some(definition));

        bytes[..4].copy_from_slice(&DEFINITION_V1_HEADER);
        let legacy = decode_definition(&bytes[..16]).unwrap();
        assert_eq!(
            legacy.primary_blade().geometry,
            Geometry::LegacyBox([0.052, 0.032, 0.7])
        );
        assert_eq!(legacy.material(), BladeMaterial::default());
        assert_eq!(legacy.handle_material(), None);
        assert!(decode_definition(&bytes[..len]).is_none());
    }

    #[test]
    fn rejects_invalid_serialized_color_codes_and_emission_values() {
        let definition =
            open(include_bytes!("../examples/compact-prism-core.scriptsaber")).unwrap();
        let mut bytes = encode_definition(&definition);
        let len = bytes.len();
        for color in [0x0100_FF00u32, 0x0200_0000, u32::MAX] {
            bytes[16..20].copy_from_slice(&color.to_le_bytes());
            assert!(
                decode_definition(&bytes[..len]).is_none(),
                "color {color:#010x}"
            );
        }
        bytes[16..20].copy_from_slice(&PLAYER_COLOR.to_le_bytes());

        for emission in [-0.01f32, 8.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            bytes[20..24].copy_from_slice(&emission.to_le_bytes());
            assert!(
                decode_definition(&bytes[..len]).is_none(),
                "emission {emission}"
            );
        }
    }

    #[test]
    fn definition_with_handle_round_trips_and_checks_the_entire_payload() {
        let definition = open(b"saber 0.0\nblade { box { size = (52mm, 32mm, 700mm) } }\nhandle { box { size = (28mm, 24mm, 180mm) } material { color = #A1530B emission = 0.5 } }").unwrap();
        let mut bytes = encode_definition(&definition);
        let len = bytes.len();
        assert_eq!(len, BLADE_AND_HANDLE_BYTES);
        assert_eq!(bytes[..HEADER_BYTES], DEFINITION_V3_HEADER);
        assert_eq!(decode_definition(&bytes[..len]), Some(definition));
        assert!(decode_definition(&bytes[..len - PART_BYTES]).is_none());

        let handle_width = BLADE_ONLY_BYTES;
        let width = bytes[handle_width..handle_width + 4].to_vec();
        bytes[handle_width..handle_width + 4].copy_from_slice(&0f32.to_le_bytes());
        assert!(decode_definition(&bytes[..len]).is_none());
        bytes[handle_width..handle_width + 4].copy_from_slice(&width);
        bytes[len - 4..len].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode_definition(&bytes[..len]).is_none());
    }

    #[test]
    fn extruded_blade_round_trips_through_caller_owned_buffers() {
        let source = concat!(
            include_str!("../examples/etched-blade.scriptsaber"),
            "\nhandle { box { size = (28mm, 24mm, 180mm) } }",
        );
        let definition = open(source.as_bytes()).unwrap();
        let mut open_result = OpenResult::default();
        // SAFETY: Source and result are disjoint live buffers. Empty outputs use null.
        let status = unsafe {
            scriptsaber_open_v1(
                source.as_ptr(),
                source.len(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                &mut open_result,
            )
        };
        assert!(matches!(status, Status::BufferTooSmall));
        assert!(open_result.definition_bytes > BLADE_AND_HANDLE_BYTES);
        let mut bytes = vec![0; open_result.definition_bytes];
        // SAFETY: Source, output and result are separate live allocations.
        let status = unsafe {
            scriptsaber_open_v1(
                source.as_ptr(),
                source.len(),
                bytes.as_mut_ptr(),
                bytes.len(),
                ptr::null_mut(),
                0,
                &mut open_result,
            )
        };
        assert!(matches!(status, Status::Ok));
        assert_eq!(bytes[..HEADER_BYTES], DEFINITION_V4_HEADER);
        assert_eq!(decode_definition(&bytes), Some(definition));

        let mut build_result = BuildResult::default();
        // SAFETY: Definition and result are disjoint live buffers. Empty outputs use null.
        let status = unsafe {
            scriptsaber_build_v1(
                bytes.as_ptr(),
                bytes.len(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                &mut build_result,
            )
        };
        assert!(matches!(status, Status::BufferTooSmall));
        assert_eq!(
            (build_result.vertex_count, build_result.index_count),
            (156, 300)
        );
        let mut vertices: Vec<Vertex> = Vec::with_capacity(build_result.vertex_count);
        let mut indices: Vec<u32> = Vec::with_capacity(build_result.index_count);
        // SAFETY: The disjoint allocations are live and the caller owns their writable capacities.
        let status = unsafe {
            scriptsaber_build_v1(
                bytes.as_ptr(),
                bytes.len(),
                vertices.as_mut_ptr(),
                vertices.capacity(),
                indices.as_mut_ptr(),
                indices.capacity(),
                &mut build_result,
            )
        };
        assert!(matches!(status, Status::Ok));
        // SAFETY: A successful build initialized both buffers through their reported lengths.
        unsafe {
            vertices.set_len(build_result.vertex_count);
            indices.set_len(build_result.index_count);
        }
        assert_eq!(indices.len(), 300);
        assert_eq!(vertices[0].position, [-0.02, 0.0, 0.0]);

        let mut material = MaterialResult::default();
        // SAFETY: The initialized input and writable result are disjoint live allocations.
        let status = unsafe { scriptsaber_material_v1(bytes.as_ptr(), bytes.len(), &mut material) };
        assert!(matches!(status, Status::Ok));
        assert_eq!(material.color_srgb, 0x00A4_ADB9);
        assert_eq!(material.emission, 1.15);

        assert!(decode_definition(&bytes[..bytes.len() - 1]).is_none());
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_definition(&bytes).is_none());
    }

    #[test]
    fn indexed_abi_exposes_order_names_materials_and_meshes() {
        let source = include_bytes!("../examples/etched-saber-static.scriptsaber");
        let definition = open(source).unwrap();
        let bytes = encode_definition(&definition);
        assert_eq!(bytes[..HEADER_BYTES], DEFINITION_V5_HEADER);
        assert_eq!(decode_definition(&bytes).as_ref(), Some(&definition));

        let mut info = MeshInfoResult::default();
        for (index, expected) in definition.meshes().iter().enumerate() {
            let index = index as u32;
            let mut name = [0xAA; 12];
            // SAFETY: All supplied ranges are live and disjoint.
            let status = unsafe {
                scriptsaber_mesh_info_v1(
                    bytes.as_ptr(),
                    bytes.len(),
                    index,
                    name.as_mut_ptr(),
                    1,
                    &mut info,
                )
            };
            assert!(matches!(status, Status::BufferTooSmall));
            assert_eq!(name, [0xAA; 12]);
            assert_eq!(info.name_bytes, expected.name().len());
            // SAFETY: All supplied ranges are live and disjoint.
            let status = unsafe {
                scriptsaber_mesh_info_v1(
                    bytes.as_ptr(),
                    bytes.len(),
                    index,
                    name.as_mut_ptr(),
                    name.len(),
                    &mut info,
                )
            };
            assert!(matches!(status, Status::Ok));
            assert_eq!(&name[..info.name_bytes], expected.name().as_bytes());
            assert_eq!(name[info.name_bytes], 0xAA);
            assert_eq!(info.kind, expected.kind() as u32);
            let material = MaterialResult::from(expected.material());
            assert_eq!(
                (info.color_srgb, info.emission),
                (material.color_srgb, material.emission)
            );

            let mut counts = BuildResult::default();
            // SAFETY: The input and result are disjoint, and empty buffers use null.
            let status = unsafe {
                scriptsaber_build_mesh_v1(
                    bytes.as_ptr(),
                    bytes.len(),
                    index,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    0,
                    &mut counts,
                )
            };
            assert!(matches!(status, Status::BufferTooSmall));
            let expected = build_mesh(expected);
            assert_eq!(
                (counts.vertex_count, counts.index_count),
                (expected.positions.len(), expected.indices.len())
            );
            let mut vertices = Vec::<Vertex>::with_capacity(counts.vertex_count);
            let mut indices = vec![u32::MAX; counts.index_count];
            // SAFETY: All supplied ranges are live and disjoint. The vertex allocation is writable through capacity.
            let status = unsafe {
                scriptsaber_build_mesh_v1(
                    bytes.as_ptr(),
                    bytes.len(),
                    index,
                    vertices.as_mut_ptr(),
                    vertices.capacity(),
                    indices.as_mut_ptr(),
                    indices.len(),
                    &mut counts,
                )
            };
            assert!(matches!(status, Status::Ok));
            // SAFETY: The successful run initialized the reported vertex count.
            unsafe { vertices.set_len(counts.vertex_count) };
            assert_eq!(indices, expected.indices);
            for (i, vertex) in vertices.iter().enumerate() {
                assert_eq!(vertex.position, expected.positions[i]);
                assert_eq!(vertex.normal, expected.normals[i]);
                assert_eq!(vertex.uv, expected.uvs[i]);
            }
        }

        let end = definition.meshes().len() as u32;
        let mut counts = BuildResult::default();
        // SAFETY: The two records and input are disjoint, and empty buffers use null.
        unsafe {
            assert!(matches!(
                scriptsaber_mesh_info_v1(
                    bytes.as_ptr(),
                    bytes.len(),
                    end,
                    ptr::null_mut(),
                    0,
                    &mut info
                ),
                Status::PartMissing
            ));
            assert!(matches!(
                scriptsaber_build_mesh_v1(
                    bytes.as_ptr(),
                    bytes.len(),
                    end,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    0,
                    &mut counts
                ),
                Status::PartMissing
            ));
        }
        assert_eq!(info.name_bytes, 0);
        assert_eq!((counts.vertex_count, counts.index_count), (0, 0));
    }

    #[test]
    fn named_definition_rejects_incomplete_and_inconsistent_records() {
        let definition =
            open(b"blade { let a = box(2mm, 3mm, 4mm) let b = box(5mm, 6mm, 7mm) }").unwrap();
        let bytes = encode_definition(&definition);
        for truncated in 0..bytes.len() {
            assert!(
                decode_definition(&bytes[..truncated]).is_none(),
                "truncation at {truncated}"
            );
        }
        let mut extended = bytes.clone();
        extended.push(0);
        assert!(decode_definition(&extended).is_none());

        const KIND: usize = 8;
        const TAG: usize = 12;
        const X_COORD: usize = 16;
        const NAME_SIZE: usize = 28;
        const NAME: usize = 36;
        const SECOND_NAME: usize = NAME + 4 + 4 + 12 + 8 + 1 + PART_BYTES;
        for (offset, value) in [
            (4, 33u32.to_le_bytes().as_slice()),
            (KIND, 2u32.to_le_bytes().as_slice()),
            (TAG, 9u32.to_le_bytes().as_slice()),
            (X_COORD, f32::INFINITY.to_le_bytes().as_slice()),
            (X_COORD, 1e6f32.to_le_bytes().as_slice()),
            (NAME_SIZE, u64::MAX.to_le_bytes().as_slice()),
            (NAME, [0xFF].as_slice()),
            (NAME, b"0".as_slice()),
            (SECOND_NAME, b"a".as_slice()),
        ] {
            let mut corrupted = bytes.clone();
            corrupted[offset..offset + value.len()].copy_from_slice(value);
            assert!(decode_definition(&corrupted).is_none(), "field at {offset}");
        }
    }

    #[test]
    fn source_and_indexed_definitions_enforce_the_aggregate_vertex_limit() {
        let mut source = String::from("blade { let path = path2(0mm, 0mm)");
        for i in 1..500 {
            write!(source, ".lineTo({i}mm, {}mm)", i * i).unwrap();
        }
        source.push_str(".close()");

        let first = format!("{source} let mesh0 = path.extrude(1mm) }}");
        let first = open(first.as_bytes()).unwrap();
        assert_eq!(first.meshes()[0].geometry.vertex_count(), 3000);
        let mut encoded = encode_definition(&first);
        assert_eq!(encoded[..HEADER_BYTES], DEFINITION_V5_HEADER);
        const RECORD_OFFSET: usize = HEADER_BYTES + size_of::<u32>();
        const NAME_IN_RECORD: usize =
            2 * size_of::<u32>() + 3 * size_of::<f32>() + size_of::<u64>();
        let mut record = encoded[RECORD_OFFSET..].to_vec();
        source.push_str(" let mesh0 = path.extrude(1mm)");
        for i in 1..=5 {
            write!(source, " let mesh{i} = path.extrude(1mm)").unwrap();
            record[NAME_IN_RECORD + b"mesh".len()] = b'0' + i;
            encoded.extend_from_slice(&record);
        }
        encoded[HEADER_BYTES..RECORD_OFFSET].copy_from_slice(&6u32.to_le_bytes());
        assert_eq!(decode_definition(&encoded).unwrap().meshes().len(), 6);
        let replace = format!("{source} delete mesh0 let mesh6 = path.extrude(1mm) }}");
        assert_eq!(open(replace.as_bytes()).unwrap().meshes().len(), 6);

        let overflow = format!("{source} let mesh6 = path.extrude(1mm) }}");
        let error = open(overflow.as_bytes()).unwrap_err();
        assert!(error.message.contains("20000 live vertices"), "{error}");
        assert_eq!(error.byte_offset, overflow.rfind("path.extrude").unwrap());

        record[NAME_IN_RECORD + b"mesh".len()] = b'6';
        encoded.extend_from_slice(&record);
        encoded[HEADER_BYTES..RECORD_OFFSET].copy_from_slice(&7u32.to_le_bytes());
        assert!(decode_definition(&encoded).is_none());
    }
}
