use std::{mem::size_of, panic::catch_unwind, ptr, slice};

use crate::{
    BladeColor, Dimension, GradientStop, MAX_GRADIENT_STOPS, ParameterDefinition, TrailColor,
    TrailKind, TrailSample, build_mesh, open_with_parameters,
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

#[repr(C)]
#[derive(Default)]
struct OpenResult {
    definition_bytes: usize,
    parameter_bytes: usize,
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
struct MeshInfoResult {
    name_bytes: usize,
    kind: u32,
    color_srgb: u32,
    emission: f32,
}

#[repr(C)]
#[derive(Default)]
struct TrailInfoResult {
    name_bytes: usize,
    kind: u32,
    color_srgb: u32,
    emission: f32,
    duration: f32,
    opacity: f32,
    bottom: f32,
    top: f32,
    z: f32,
    width: f32,
    blend: u32,
}

fn color_code(color: BladeColor) -> u32 {
    match color {
        BladeColor::PlayerColor => PLAYER_COLOR,
        BladeColor::FixedSrgb([red, green, blue]) => u32::from_be_bytes([0, red, green, blue]),
    }
}

fn trail_color_code(color: &TrailColor) -> u32 {
    match color {
        TrailColor::Solid(color) => color_code(*color),
        TrailColor::Gradient(stops) => color_code(stops[0].color),
    }
}

fn decode_color(code: u32) -> Option<BladeColor> {
    match code {
        PLAYER_COLOR => Some(BladeColor::PlayerColor),
        fixed @ 0..=0x00FF_FFFF => {
            let [_, red, green, blue] = fixed.to_be_bytes();
            Some(BladeColor::FixedSrgb([red, green, blue]))
        }
        _ => None,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TrailStop {
    position: f32,
    color_srgb: u32,
}

#[repr(C)]
#[derive(Default)]
struct TrailGradientResult {
    stop_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TrailColorSample {
    color_srgb: u32,
    bloom_alpha: f32,
}

#[repr(C)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

/// Opens source with optional numeric overrides into caller-owned definition
/// and parameter metadata buffers, or returns a source diagnostic.
///
/// # Safety
///
/// Every nonempty range must be live for the duration of the call and inside a
/// single allocation. Source bytes must be initialized. The input, outputs and
/// result must be disjoint, and outputs and result must be exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_open_v2(
    source: *const u8,
    source_len: usize,
    overrides: *const f64,
    override_count: usize,
    definition: *mut u8,
    definition_capacity: usize,
    parameters: *mut u8,
    parameter_capacity: usize,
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
        || !valid_buffer(overrides, override_count)
        || !valid_buffer(definition, definition_capacity)
        || !valid_buffer(parameters, parameter_capacity)
        || !valid_buffer(diagnostic, diagnostic_capacity)
    {
        return Status::InvalidArgument;
    }

    // SAFETY: The checked inputs are initialized by the caller.
    let source = unsafe { input_bytes(source, source_len) };
    let overrides = if override_count == 0 {
        &[]
    } else {
        // SAFETY: This is a nonempty checked input range.
        unsafe { slice::from_raw_parts(overrides, override_count) }
    };
    match catch_unwind(|| {
        open_with_parameters(source, overrides).map(|value| {
            (
                encode_definition(&value),
                encode_parameters(value.parameters()),
            )
        })
    }) {
        Ok(Ok((bytes, metadata))) => {
            // SAFETY: The caller provides a writable result record.
            unsafe {
                (*result).definition_bytes = bytes.len();
                (*result).parameter_bytes = metadata.len();
            }
            if definition_capacity < bytes.len() || parameter_capacity < metadata.len() {
                return Status::BufferTooSmall;
            }
            // SAFETY: The outputs are large enough and disjoint from the local bytes.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), definition, bytes.len()) };
            if !metadata.is_empty() {
                // SAFETY: The nonempty parameter buffer was checked above.
                unsafe { ptr::copy_nonoverlapping(metadata.as_ptr(), parameters, metadata.len()) };
            }
            Status::Ok
        }
        Ok(Err(error)) => {
            let message = error.message.as_bytes();
            // SAFETY: The caller provides a writable result record.
            unsafe {
                result.write(OpenResult {
                    definition_bytes: 0,
                    parameter_bytes: 0,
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

// Declaration order is also the order of the caller's overrides array.
fn encode_parameters(parameters: &[ParameterDefinition]) -> Vec<u8> {
    let mut bytes = Vec::new();
    if !parameters.is_empty() {
        bytes.extend((parameters.len() as u32).to_le_bytes());
    }
    for parameter in parameters {
        let dimension: u32 = match parameter.dimension {
            Dimension::Scalar => 0,
            Dimension::Length => 1,
            Dimension::Angle => 2,
            Dimension::Time => 3,
            Dimension::Speed => 4,
        };
        bytes.extend(dimension.to_le_bytes());
        for value in [
            parameter.default,
            parameter.min,
            parameter.max,
            parameter.step,
        ] {
            bytes.extend(value.to_le_bytes());
        }
        for text in [&parameter.name, &parameter.label] {
            let length = u32::try_from(text.len()).expect("parameter text length fits in u32");
            bytes.extend(length.to_le_bytes());
            bytes.extend(text.as_bytes());
        }
    }
    bytes
}

/// Builds the mesh at the selected index in source order.
///
/// # Safety
///
/// Every nonempty range must be live for the duration of the call and inside a
/// single allocation. Definition bytes must be initialized. The input, outputs
/// and result must be disjoint, and outputs and result must be exclusively writable.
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
    // SAFETY: The definition range has been checked and the caller guarantees its contents.
    let bytes = unsafe { input_bytes(definition, definition_len) };
    let mesh = match catch_unwind(|| {
        let value = decode_definition(bytes).ok_or(Status::InvalidDefinition)?;
        value
            .meshes()
            .get(index as usize)
            .map(build_mesh)
            .ok_or(Status::PartMissing)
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
    let material = mesh.material();
    // SAFETY: The caller provides a writable result record.
    unsafe {
        result.write(MeshInfoResult {
            name_bytes: mesh_name.len(),
            kind: mesh.kind() as u32,
            color_srgb: color_code(material.color),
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

/// Reads a trail's name, kind, and parameters at the selected index.
/// The name is written as UTF-8 bytes without a terminator on success.
///
/// # Safety
///
/// Nonempty ranges must be live for the duration of the call and inside a
/// single allocation. Definition bytes must be initialized. Ranges must be
/// disjoint, and both outputs must be exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_trail_info_v1(
    definition: *const u8,
    definition_len: usize,
    index: u32,
    name: *mut u8,
    name_capacity: usize,
    result: *mut TrailInfoResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(TrailInfoResult::default()) };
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
    let Some(trail) = value.trails().get(index as usize) else {
        return Status::PartMissing;
    };
    let trail_name = trail.name().as_bytes();
    let kind = match trail.kind() {
        TrailKind::Stock => 0,
        TrailKind::Plane => 1,
        TrailKind::Line => 2,
    };
    let blend = match trail.blend() {
        crate::TrailBlend::Additive => 0,
        crate::TrailBlend::Alpha => 1,
    };
    // SAFETY: The caller provides a writable result record.
    unsafe {
        result.write(TrailInfoResult {
            name_bytes: trail_name.len(),
            kind,
            color_srgb: trail_color_code(trail.color()),
            emission: trail.emission(),
            duration: trail.duration_s(),
            opacity: trail.opacity(),
            bottom: trail.bottom_m(),
            top: trail.top_m(),
            z: trail.z_m(),
            width: trail.width_m(),
            blend,
        });
    }
    if name_capacity < trail_name.len() {
        return Status::BufferTooSmall;
    }
    // SAFETY: Validated trail names are nonempty and the caller provides disjoint space.
    unsafe { ptr::copy_nonoverlapping(trail_name.as_ptr(), name, trail_name.len()) };
    Status::Ok
}

/// Reads a static trail gradient's ordered stops.
///
/// # Safety
///
/// Nonempty ranges must be live for the call and inside a single allocation.
/// Definition bytes must be initialized. Ranges must be disjoint, and both
/// outputs exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_trail_gradient_v1(
    definition: *const u8,
    definition_len: usize,
    index: u32,
    stops: *mut TrailStop,
    stop_capacity: usize,
    result: *mut TrailGradientResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(TrailGradientResult::default()) };
    if !valid_buffer(definition, definition_len) || !valid_buffer(stops, stop_capacity) {
        return Status::InvalidArgument;
    }

    // SAFETY: The checked input range is initialized for the call.
    let bytes = unsafe { input_bytes(definition, definition_len) };
    let value = match catch_unwind(|| decode_definition(bytes)) {
        Ok(Some(value)) => value,
        Ok(None) => return Status::InvalidDefinition,
        Err(_) => return Status::InternalError,
    };
    let Some(trail) = value.trails().get(index as usize) else {
        return Status::PartMissing;
    };
    let TrailColor::Gradient(trail_stops) = trail.color() else {
        return Status::PartMissing;
    };
    // SAFETY: The caller provides a writable result record.
    unsafe { (*result).stop_count = trail_stops.len() };
    if stop_capacity < trail_stops.len() {
        return Status::BufferTooSmall;
    }
    for (slot, stop) in trail_stops.iter().enumerate() {
        // SAFETY: The caller supplies enough writable, disjoint space for all stops.
        unsafe {
            stops.add(slot).write(TrailStop {
                position: stop.position,
                color_srgb: color_code(stop.color),
            });
        }
    }
    Status::Ok
}

/// Samples a gradient for an array of ages. Colors are sRGB bytes and Bloom
/// alphas are resolved from the stop color sources and emission.
///
/// # Safety
///
/// Nonempty ranges must be live for the call and inside a single allocation.
/// Ranges must be disjoint, and outputs exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_trail_colors_v1(
    stops: *const TrailStop,
    stop_count: u32,
    ages: *const f32,
    age_count: usize,
    player_color_srgb: u32,
    emission: f32,
    samples: *mut TrailColorSample,
    sample_capacity: usize,
    count: *mut usize,
) -> Status {
    if !valid_buffer(count, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable count.
    unsafe { count.write(0) };
    if !valid_buffer(stops, stop_count as usize)
        || !valid_buffer(ages, age_count)
        || !valid_buffer(samples, sample_capacity)
        || !(2..=MAX_GRADIENT_STOPS as u32).contains(&stop_count)
        || !(0.0..=crate::MAX_EMISSION as f32).contains(&emission)
    {
        return Status::InvalidArgument;
    }
    let Some(BladeColor::FixedSrgb(player_color)) = decode_color(player_color_srgb) else {
        return Status::InvalidArgument;
    };

    // SAFETY: The checked input ranges are initialized for the call.
    let stop_slice = unsafe { slice::from_raw_parts(stops, stop_count as usize) };
    let age_slice = unsafe { slice::from_raw_parts(ages, age_count) };
    let mut trail_stops = Vec::with_capacity(stop_slice.len());
    let mut previous = f32::NEG_INFINITY;
    for stop in stop_slice {
        if !stop.position.is_finite()
            || !(0.0..=1.0).contains(&stop.position)
            || stop.position < previous
        {
            return Status::InvalidDefinition;
        }
        let Some(color) = decode_color(stop.color_srgb) else {
            return Status::InvalidDefinition;
        };
        previous = stop.position;
        trail_stops.push(GradientStop {
            position: stop.position,
            color,
        });
    }
    if !age_slice.iter().all(|age| age.is_finite()) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable count.
    unsafe { count.write(age_count) };
    if sample_capacity < age_count {
        return Status::BufferTooSmall;
    }
    let gradient = TrailColor::Gradient(trail_stops);
    for (slot, age) in age_slice.iter().enumerate() {
        let TrailSample {
            color_srgb,
            bloom_alpha,
        } = gradient.sample(*age, player_color, emission);
        // SAFETY: The caller supplies enough writable, disjoint space for all samples.
        unsafe {
            samples.add(slot).write(TrailColorSample {
                color_srgb: u32::from_be_bytes([0, color_srgb[0], color_srgb[1], color_srgb[2]]),
                bloom_alpha,
            });
        }
    }
    Status::Ok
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

    use crate::open;

    use super::*;
    use definition::DEFINITION_HEADER;

    const HEADER_BYTES: usize = DEFINITION_HEADER.len();
    const MESH_COUNT: usize = HEADER_BYTES + 3 * size_of::<u64>();
    const FIRST_MESH: usize = MESH_COUNT + size_of::<u32>();
    const NAME_IN_RECORD: usize = 2 * size_of::<u32>() + 3 * size_of::<f32>() + size_of::<u64>();

    #[test]
    fn static_boxes_round_trip_with_and_without_a_grip() {
        for source in [
            include_bytes!("../examples/compact-prism-core.scriptsaber").as_slice(),
            include_bytes!("../examples/blade-and-grip.scriptsaber").as_slice(),
        ] {
            let definition = open(source).unwrap();
            let bytes = encode_definition(&definition);
            assert_eq!(bytes[..HEADER_BYTES], DEFINITION_HEADER);
            assert_eq!(decode_definition(&bytes), Some(definition));
        }
    }

    #[test]
    fn rejects_invalid_serialized_color_codes_and_emission_values() {
        let definition =
            open(include_bytes!("../examples/compact-prism-core.scriptsaber")).unwrap();
        let mut bytes = encode_definition(&definition);
        let name_bytes = definition.meshes()[0].name().len();
        let color_offset = FIRST_MESH + NAME_IN_RECORD + name_bytes + 3 * size_of::<f32>();
        let emission_offset = color_offset + size_of::<u32>();
        for color in [0x0100_FF00u32, 0x0200_0000, u32::MAX] {
            bytes[color_offset..emission_offset].copy_from_slice(&color.to_le_bytes());
            assert!(decode_definition(&bytes).is_none(), "color {color:#010x}");
        }
        bytes[color_offset..emission_offset].copy_from_slice(&PLAYER_COLOR.to_le_bytes());

        for emission in [-0.01f32, 8.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            bytes[emission_offset..emission_offset + size_of::<f32>()]
                .copy_from_slice(&emission.to_le_bytes());
            assert!(decode_definition(&bytes).is_none(), "emission {emission}");
        }
    }

    #[test]
    fn indexed_abi_exposes_order_names_materials_and_meshes() {
        let source = include_bytes!("../examples/etched-saber.scriptsaber");
        let definition = open(source).unwrap();
        let mut open_result = OpenResult::default();
        // SAFETY: Source and result are disjoint live buffers. Empty outputs use null.
        let status = unsafe {
            scriptsaber_open_v2(
                source.as_ptr(),
                source.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                &mut open_result,
            )
        };
        assert!(matches!(status, Status::BufferTooSmall));
        assert!(open_result.definition_bytes > FIRST_MESH);
        let mut bytes = vec![0; open_result.definition_bytes];
        // SAFETY: Source, output and result are separate live allocations.
        let status = unsafe {
            scriptsaber_open_v2(
                source.as_ptr(),
                source.len(),
                ptr::null(),
                0,
                bytes.as_mut_ptr(),
                bytes.len(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                &mut open_result,
            )
        };
        assert!(matches!(status, Status::Ok));
        assert_eq!(bytes[..HEADER_BYTES], DEFINITION_HEADER);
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
            let material = expected.material();
            assert_eq!(
                (info.color_srgb, info.emission),
                (color_code(material.color), material.emission)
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
            open(b"blade { let a = box(2mm, 3mm, 4mm) let b = box(5mm, 6mm, 7mm) } grip {} trail {} on frame {}").unwrap();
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

        const KIND: usize = FIRST_MESH;
        const TAG: usize = KIND + size_of::<u32>();
        const X_COORD: usize = TAG + size_of::<u32>();
        const NAME: usize = FIRST_MESH + NAME_IN_RECORD;
        const NAME_SIZE: usize = NAME - size_of::<u64>();
        const SECOND_NAME: usize =
            NAME + NAME_IN_RECORD + 1 + 3 * size_of::<f32>() + size_of::<u32>() + size_of::<f32>();
        for (offset, value) in [
            (0, b"BAD".as_slice()),
            (3, &[7]),
            (MESH_COUNT, 33u32.to_le_bytes().as_slice()),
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

        let path = source.clone();
        for i in 0..6 {
            write!(source, " let mesh{i} = path.extrude(1mm)").unwrap();
        }
        let valid_source = format!("{source} }} grip {{}} trail {{}} on frame {{}}");
        let mut valid = open(valid_source.as_bytes()).unwrap();
        assert_eq!(valid.meshes().len(), 6);
        assert_eq!(valid.meshes()[0].geometry.vertex_count(), 3000);
        assert_eq!(
            decode_definition(&encode_definition(&valid)).as_ref(),
            Some(&valid)
        );
        let replace = format!(
            "{source} delete mesh0 let mesh6 = path.extrude(1mm) }} grip {{}} trail {{}} on frame {{}}"
        );
        assert_eq!(open(replace.as_bytes()).unwrap().meshes().len(), 6);

        let overflow =
            format!("{source} let mesh6 = path.extrude(1mm) }} grip {{}} trail {{}} on frame {{}}");
        let error = open(overflow.as_bytes()).unwrap_err();
        assert!(error.message.contains("20000 live vertices"), "{error}");
        assert_eq!(error.byte_offset, overflow.rfind("path.extrude").unwrap());

        let single =
            format!("{path} let mesh6 = path.extrude(1mm) }} grip {{}} trail {{}} on frame {{}}");
        let mut single = open(single.as_bytes()).unwrap();
        valid.meshes.push(single.meshes.pop().unwrap());
        assert!(decode_definition(&encode_definition(&valid)).is_none());
    }

    const TRAIL_COUNT: usize = HEADER_BYTES + 3 * size_of::<u64>();

    fn trail_start(bytes: &[u8]) -> usize {
        let mesh_length =
            u64::from_le_bytes(bytes[HEADER_BYTES..HEADER_BYTES + 8].try_into().unwrap()) as usize;
        let mesh_count =
            u32::from_le_bytes(bytes[TRAIL_COUNT..TRAIL_COUNT + 4].try_into().unwrap()) as usize;
        TRAIL_COUNT
            + mesh_length
            + mesh_count * super::surface_api::SURFACE_BYTES
            + size_of::<u32>()
    }

    fn trail_name_len(bytes: &[u8], record: usize) -> usize {
        u64::from_le_bytes(bytes[record + 4..record + 12].try_into().unwrap()) as usize
    }

    fn trail_params(bytes: &[u8], record: usize) -> usize {
        record + 12 + trail_name_len(bytes, record)
    }

    fn next_trail(bytes: &[u8], record: usize) -> usize {
        let params = trail_params(bytes, record);
        let color_kind = u32::from_le_bytes(bytes[params + 24..params + 28].try_into().unwrap());
        if color_kind == 1 {
            let stops =
                u32::from_le_bytes(bytes[params + 28..params + 32].try_into().unwrap()) as usize;
            params + 40 + stops * 8
        } else {
            params + 40
        }
    }

    fn with_bytes(bytes: &[u8], offset: usize, value: &[u8]) -> Vec<u8> {
        let mut corrupted = bytes.to_vec();
        corrupted[offset..offset + value.len()].copy_from_slice(value);
        corrupted
    }

    #[test]
    fn trail_records_reject_invalid_ranges_kinds_and_colors() {
        let plane = open(b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let sheet = plane(bottom = 0mm, top = 5mm) } on frame {}").unwrap();
        let bytes = encode_definition(&plane);
        let record = trail_start(&bytes);
        let params = trail_params(&bytes, record);
        const BOTTOM: usize = 0;
        const TOP: usize = 4;
        const DURATION: usize = 16;
        const OPACITY: usize = 20;
        const COLOR_KIND: usize = 24;
        const COLOR: usize = 28;
        const EMISSION: usize = 32;
        const BLEND: usize = 36;

        let mut cases = Vec::new();
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
            cases.push((params + BOTTOM, value.to_le_bytes().to_vec()));
        }
        for value in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            cases.push((params + TOP, value.to_le_bytes().to_vec()));
        }
        for value in [f32::NAN, f32::INFINITY, 0.0, 2.1] {
            cases.push((params + DURATION, value.to_le_bytes().to_vec()));
        }
        for value in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            cases.push((params + OPACITY, value.to_le_bytes().to_vec()));
        }
        for value in [f32::NAN, f32::INFINITY, -0.1, 8.1] {
            cases.push((params + EMISSION, value.to_le_bytes().to_vec()));
        }
        for color in [0x0100_FF00u32, 0x0200_0000, u32::MAX] {
            cases.push((params + COLOR, color.to_le_bytes().to_vec()));
        }
        cases.push((record, 3u32.to_le_bytes().to_vec()));
        cases.push((params + COLOR_KIND, 2u32.to_le_bytes().to_vec()));
        cases.push((params + BLEND, 2u32.to_le_bytes().to_vec()));
        for (offset, value) in cases {
            let corrupted = with_bytes(&bytes, offset, &value);
            assert!(decode_definition(&corrupted).is_none(), "field at {offset}");
        }

        let mut trailing = bytes.clone();
        let trail_length = u64::from_le_bytes(bytes[12..20].try_into().unwrap());
        trailing[12..20].copy_from_slice(&(trail_length + 1).to_le_bytes());
        trailing.push(0);
        assert!(decode_definition(&trailing).is_none());

        let line = open(b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let edge = line(z = 5mm, width = 1mm) } on frame {}").unwrap();
        let bytes = encode_definition(&line);
        let record = trail_start(&bytes);
        let params = trail_params(&bytes, record);
        const Z: usize = 8;
        const WIDTH: usize = 12;
        let mut cases = Vec::new();
        for value in [f32::NAN, f32::INFINITY, -1.0] {
            cases.push((params + Z, value.to_le_bytes().to_vec()));
        }
        for value in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            cases.push((params + WIDTH, value.to_le_bytes().to_vec()));
        }
        cases.push((params + WIDTH, 0.11f32.to_le_bytes().to_vec()));
        for (offset, value) in cases {
            let corrupted = with_bytes(&bytes, offset, &value);
            assert!(decode_definition(&corrupted).is_none(), "field at {offset}");
        }
    }

    #[test]
    fn trail_gradient_abi_returns_stops_and_samples() {
        let definition = open(b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let sheet = plane(bottom = 0mm, top = 5mm, color = gradient(0 context.playerColor, 0.5 #00FF00, 1 #FF0000)) } on frame {}").unwrap();
        let bytes = encode_definition(&definition);
        let mut stops = [TrailStop::default(); 4];
        let mut gradient = TrailGradientResult::default();
        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_trail_gradient_v1(
                bytes.as_ptr(),
                bytes.len(),
                0,
                stops.as_mut_ptr(),
                stops.len(),
                &mut gradient,
            )
        };
        assert!(matches!(status, Status::Ok));
        assert_eq!(gradient.stop_count, 3);
        assert_eq!(stops[0].position, 0.0);
        assert_eq!(stops[0].color_srgb, PLAYER_COLOR);
        assert_eq!(stops[1].color_srgb, 0x0000_FF00);

        let ages = [0.0f32, 0.5, 1.0];
        let mut samples = [TrailColorSample::default(); 3];
        let mut count = 0;
        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_trail_colors_v1(
                stops.as_ptr(),
                3,
                ages.as_ptr(),
                ages.len(),
                0x0000_0302,
                1.0,
                samples.as_mut_ptr(),
                samples.len(),
                &mut count,
            )
        };
        assert!(matches!(status, Status::Ok));
        assert_eq!(count, 3);
        assert_eq!(samples[0].color_srgb, 0x0000_0302);
        assert_eq!(samples[0].bloom_alpha, 1.0);
        assert_eq!(samples[1].color_srgb, 0x0000_FF00);
        assert_eq!(samples[1].bloom_alpha, 0.0);
        assert_eq!(samples[2].color_srgb, 0x00FF_0000);
    }

    #[test]
    fn trail_records_reject_duplicate_names_and_multiple_stock_bindings() {
        let definition = open(b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let aa = line(z = 1mm, width = 1mm) let bb = line(z = 1mm, width = 1mm) } on frame {}").unwrap();
        let bytes = encode_definition(&definition);
        let second = next_trail(&bytes, trail_start(&bytes));
        let duplicate = with_bytes(&bytes, second + 12, b"aa");
        assert!(decode_definition(&duplicate).is_none());

        let definition = open(b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let a = stock let b = line(z = 1mm, width = 1mm) } on frame {}").unwrap();
        let bytes = encode_definition(&definition);
        let second = next_trail(&bytes, trail_start(&bytes));
        let params = trail_params(&bytes, second);
        let mut stock = with_bytes(&bytes, second, &0u32.to_le_bytes());
        stock[params + 8..params + 16].fill(0);
        assert!(decode_definition(&stock).is_none());
    }

    #[test]
    fn trail_info_abi_reports_records_and_rejects_invalid_input() {
        let definition = open(b"blade { let body = box(1mm, 1mm, 1mm) } grip {} trail { let sheet = plane(bottom = 0mm, top = 600mm, duration = 250ms, opacity = 0.5, color = #123456, emission = 1.5) } on frame {}").unwrap();
        let bytes = encode_definition(&definition);
        let trail = &definition.trails()[0];
        let mut info = TrailInfoResult::default();
        let mut name = [0xAA; 8];
        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_trail_info_v1(
                bytes.as_ptr(),
                bytes.len(),
                0,
                name.as_mut_ptr(),
                1,
                &mut info,
            )
        };
        assert!(matches!(status, Status::BufferTooSmall));
        assert_eq!(name, [0xAA; 8]);
        assert_eq!(info.name_bytes, trail.name().len());
        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_trail_info_v1(
                bytes.as_ptr(),
                bytes.len(),
                0,
                name.as_mut_ptr(),
                name.len(),
                &mut info,
            )
        };
        assert!(matches!(status, Status::Ok));
        assert_eq!(&name[..info.name_bytes], trail.name().as_bytes());
        assert_eq!(name[info.name_bytes], 0xAA);
        assert_eq!(info.kind, 1);
        assert_eq!(info.color_srgb, 0x0012_3456);
        assert_eq!(info.blend, 0);
        for (actual, expected) in [
            (info.emission, trail.emission()),
            (info.duration, trail.duration_s()),
            (info.opacity, trail.opacity()),
            (info.bottom, trail.bottom_m()),
            (info.top, trail.top_m()),
            (info.z, trail.z_m()),
            (info.width, trail.width_m()),
        ] {
            assert_eq!(actual, expected);
        }

        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_trail_info_v1(
                bytes.as_ptr(),
                bytes.len(),
                1,
                name.as_mut_ptr(),
                name.len(),
                &mut info,
            )
        };
        assert!(matches!(status, Status::PartMissing));
        assert_eq!(info.name_bytes, 0);
        assert_eq!(info.kind, 0);
        assert_eq!(info.color_srgb, 0);
        assert_eq!(
            (info.emission, info.duration, info.opacity),
            (0.0, 0.0, 0.0)
        );
        assert_eq!(
            (info.bottom, info.top, info.z, info.width),
            (0.0, 0.0, 0.0, 0.0)
        );
        assert_eq!(info.blend, 0);

        let mut trailing = bytes.clone();
        let trail_length = u64::from_le_bytes(bytes[12..20].try_into().unwrap());
        trailing[12..20].copy_from_slice(&(trail_length + 1).to_le_bytes());
        trailing.push(0);
        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_trail_info_v1(
                trailing.as_ptr(),
                trailing.len(),
                0,
                name.as_mut_ptr(),
                name.len(),
                &mut info,
            )
        };
        assert!(matches!(status, Status::InvalidDefinition));
        assert_eq!(info.name_bytes, 0);

        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_trail_info_v1(
                bytes.as_ptr(),
                bytes.len(),
                0,
                name.as_mut_ptr(),
                name.len(),
                ptr::null_mut(),
            )
        };
        assert!(matches!(status, Status::InvalidArgument));
    }
}
