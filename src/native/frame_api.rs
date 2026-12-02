use std::{panic::catch_unwind, ptr};

use crate::frame::{MAX_FRAME_STEPS, evaluate_program, valid_speed};

use super::{Status, decode_definition, input_bytes, valid_buffer};

#[repr(C)]
#[derive(Default)]
struct FrameProgramResult {
    program_bytes: usize,
    max_updates: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct FrameUpdate {
    target_kind: u32,
    target_index: u32,
    color_kind: u32,
    stop_count: u32,
    colors: [u32; 4],
    positions: [f32; 4],
}

fn color_code(color: crate::BladeColor) -> u32 {
    match color {
        crate::BladeColor::PlayerColor => 0x0100_0000,
        crate::BladeColor::FixedSrgb([red, green, blue]) => {
            u32::from_be_bytes([0, red, green, blue])
        }
    }
}

/// Copies the immutable frame program into caller-owned storage.
/// An absent program returns `PartMissing` and leaves both counts zero.
///
/// # Safety
/// Nonempty ranges must be live for the call and inside a single allocation.
/// Definition bytes must be initialized. Ranges must be disjoint and both
/// outputs exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_frame_program_v3(
    definition: *const u8,
    definition_len: usize,
    program: *mut u8,
    program_capacity: usize,
    result: *mut FrameProgramResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller supplies a writable result record.
    unsafe { result.write(FrameProgramResult::default()) };
    if !valid_buffer(definition, definition_len) || !valid_buffer(program, program_capacity) {
        return Status::InvalidArgument;
    }

    // SAFETY: The checked input range is initialized for the call.
    let bytes = unsafe { input_bytes(definition, definition_len) };
    let value = match catch_unwind(|| decode_definition(bytes)) {
        Ok(Some(value)) => value,
        Ok(None) => return Status::InvalidDefinition,
        Err(_) => return Status::InternalError,
    };
    let Some(frame) = value.frame_program() else {
        return Status::PartMissing;
    };
    let frame_bytes = frame.bytes();
    // SAFETY: The caller supplies a writable result record.
    unsafe {
        result.write(FrameProgramResult {
            program_bytes: frame_bytes.len(),
            max_updates: frame.update_count(),
        });
    }
    if program_capacity < frame_bytes.len() {
        return Status::BufferTooSmall;
    }
    // SAFETY: The nonempty program and the sufficiently large, disjoint output are live for this call.
    unsafe { ptr::copy_nonoverlapping(frame_bytes.as_ptr(), program, frame_bytes.len()) };
    Status::Ok
}

/// Evaluates ordered color updates for one hand at a speed in meters per second.
///
/// # Safety
/// Nonempty ranges must be live for the call and inside a single allocation.
/// Program bytes must be initialized. Ranges must be disjoint and both outputs
/// exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_evaluate_frame_v3(
    program: *const u8,
    program_len: usize,
    speed: f32,
    updates: *mut FrameUpdate,
    update_capacity: usize,
    count: *mut usize,
) -> Status {
    if !valid_buffer(count, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable count.
    unsafe { count.write(0) };
    if !valid_buffer(program, program_len)
        || !valid_buffer(updates, update_capacity)
        || !valid_speed(speed)
    {
        return Status::InvalidArgument;
    }

    // SAFETY: The checked input range is initialized for the call.
    let bytes = unsafe { input_bytes(program, program_len) };
    let (scratch, updates_written) = match catch_unwind(|| {
        let mut scratch = [crate::FrameUpdate::default(); MAX_FRAME_STEPS];
        let written = evaluate_program(bytes, speed, &mut scratch)?;
        Some((scratch, written))
    }) {
        Ok(Some(result)) => result,
        Ok(None) => return Status::InvalidDefinition,
        Err(_) => return Status::InternalError,
    };
    // SAFETY: The caller provides a writable count.
    unsafe { count.write(updates_written) };
    if update_capacity < updates_written {
        return Status::BufferTooSmall;
    }
    for (index, update) in scratch[..updates_written].iter().enumerate() {
        let (target_kind, target_index) = match update.target {
            crate::FrameTarget::Mesh(index) => (0, index as u32),
            crate::FrameTarget::Trail(index) => (1, index as u32),
        };
        let (color_kind, stop_count, colors, positions) = match update.paint {
            crate::FramePaint::Solid([red, green, blue]) => (
                0,
                1,
                [u32::from_be_bytes([0, red, green, blue]), 0, 0, 0],
                [0.0; 4],
            ),
            crate::FramePaint::Gradient(gradient) => {
                let stops = gradient.stops();
                let mut colors = [0; 4];
                let mut positions = [0.0; 4];
                for (slot, stop) in stops.iter().enumerate() {
                    colors[slot] = color_code(stop.color);
                    positions[slot] = stop.position;
                }
                (1, stops.len() as u32, colors, positions)
            }
        };
        // SAFETY: The caller supplies enough writable, disjoint space for all updates.
        unsafe {
            updates.add(index).write(FrameUpdate {
                target_kind,
                target_index,
                color_kind,
                stop_count,
                colors,
                positions,
            });
        }
    }
    Status::Ok
}

#[cfg(test)]
mod tests {
    use crate::{native::encode_definition, open};

    use super::*;

    fn solid(target_index: u32, color_srgb: u32) -> FrameUpdate {
        FrameUpdate {
            target_kind: 0,
            target_index,
            color_kind: 0,
            stop_count: 1,
            colors: [color_srgb, 0, 0, 0],
            positions: [0.0; 4],
        }
    }

    const RIB_MOTION: &[u8] = b"let etchedSteel = material().color(#A4ADB9).emission(1.15)\nlet ribRest = #275D88\nlet ribFast = #80E8F2\n\nblade {\n    let body = box(40mm, 12mm, 700mm).move(z = 350mm).material(etchedSteel)\n    let rib = cylinder(1.5mm, 680mm)\n        .move(y = 7mm, z = 350mm)\n        .material(etchedSteel)\n        .color(ribRest)\n        .emission(1.5)\n}\n\ngrip {}\n\ntrail {}\n\non frame {\n    let t = (saber.speed / (8m / 1s)).clamp(0, 1)\n    blade.rib.color(mix(ribRest, ribFast, t))\n}\n";
    const COMPACT: &[u8] = include_bytes!("../../examples/compact-prism-core.scriptsaber");

    #[test]
    fn extracts_the_program_and_replays_independent_speed_inputs() {
        let definition = open(RIB_MOTION).unwrap();
        let encoded = encode_definition(&definition);
        assert_eq!(&encoded[..4], b"SSB\x0C");
        assert_eq!(decode_definition(&encoded), Some(definition));
        let program = read_program(&encoded, 1);
        let mut left = [FrameUpdate::default()];
        let mut right = [FrameUpdate::default()];
        for (speed, tint) in [
            (0.0, 0x275D88),
            (4.0, 0x54A3BD),
            (8.0, 0x80E8F2),
            (f32::MAX, 0x80E8F2),
            (0.0, 0x275D88),
        ] {
            run_abi(&program, speed, &mut left, 1);
            run_abi(&program, 8.0, &mut right, 1);
            assert_eq!(left, [solid(1, tint)]);
            assert_eq!(right, [solid(1, 0x80E8F2)]);
        }
        assert_eq!(program, read_program(&encoded, 1));
    }

    #[test]
    fn resolves_numeric_locals_and_preserves_ordered_repeated_writes() {
        let source = br#"
            let pale = #A36943
            grip { let h = box(1mm, 1mm, 1mm) }
            blade { let b = box(1mm, 1mm, 1mm) }
            trail {}
            on frame {
                let distance = 400cm
                let duration = 500ms
                let maxSpeed = distance / duration
                let ratio = saber.speed / maxSpeed
                let lower = -1
                let t = ratio.clamp(lower, 2)
                blade.b.color(pale)
                grip.h.color(mix(#000001, #010002, 0.5))
                blade.b.color(mix(#010203, pale, t))
            }
        "#;
        let definition = open(source).unwrap();
        let program = read_program(&encode_definition(&definition), 3);
        let mut output = [FrameUpdate::default(); 3];
        run_abi(&program, 4.0, &mut output, 3);
        assert_eq!(
            output,
            [solid(1, 0xA36943), solid(0, 0x010002), solid(1, 0x523623)]
        );
        let rust_program = definition.frame_program().unwrap();
        assert_eq!(rust_program.update_count(), output.len());
        let mut rust_output = [crate::FrameUpdate::default(); 3];
        assert_eq!(rust_program.evaluate(4.0, &mut rust_output), Ok(3));
        for (native, rust) in output.iter().zip(rust_output) {
            assert_eq!(
                (native.target_kind, native.target_index),
                match rust.target {
                    crate::FrameTarget::Mesh(index) => (0, index as u32),
                    crate::FrameTarget::Trail(index) => (1, index as u32),
                }
            );
            let rust_color = match rust.paint {
                crate::FramePaint::Solid(color) => color,
                crate::FramePaint::Gradient(_) => panic!("expected a solid update"),
            };
            assert_eq!(native.colors[0].to_be_bytes()[1..], rust_color);
        }
        run_abi(&program, 16.0, &mut output, 3);
        assert_eq!(output[2].colors[0], 0xA36943);

        let early =
            b"grip { let h = box(1mm, 1mm, 1mm) } trail {} on frame { grip.h.color(#010203) }
            blade { let b = box(1mm, 1mm, 1mm) }";
        let definition = encode_definition(&open(early).unwrap());
        let program = read_program(&definition, 1);
        run_abi(&program, 0.0, &mut output, 1);
        assert_eq!(output[0], solid(0, 0x010203));
    }

    #[test]
    fn rejects_invalid_wire_and_speed_without_writing_update_buffers() {
        let encoded = encode_definition(&open(RIB_MOTION).unwrap());
        let program = read_program(&encoded, 1);
        let sentinel = FrameUpdate {
            target_kind: 0,
            target_index: 99,
            color_kind: 0,
            stop_count: 1,
            colors: [u32::MAX; 4],
            positions: [0.0; 4],
        };
        let mut output = [sentinel];
        let mut count = usize::MAX;
        // SAFETY: The input ranges and the two output ranges used here are live and disjoint.
        unsafe {
            let status = scriptsaber_evaluate_frame_v3(
                program.as_ptr(),
                program.len(),
                0.0,
                output.as_mut_ptr(),
                0,
                &mut count,
            );
            assert!(matches!(status, Status::BufferTooSmall));
            assert_eq!(count, 1);
            for (speed, capacity) in [
                (-1.0, 1),
                (f32::NAN, 1),
                (f32::INFINITY, 1),
                (f32::NEG_INFINITY, 1),
                (f32::NAN, 0),
            ] {
                let status = scriptsaber_evaluate_frame_v3(
                    program.as_ptr(),
                    program.len(),
                    speed,
                    output.as_mut_ptr(),
                    capacity,
                    &mut count,
                );
                assert!(matches!(status, Status::InvalidArgument));
                assert_eq!(count, 0);
                assert_eq!(output, [sentinel]);
            }
            for shortened in 0..program.len() {
                let status = scriptsaber_evaluate_frame_v3(
                    program.as_ptr(),
                    shortened,
                    0.0,
                    output.as_mut_ptr(),
                    1,
                    &mut count,
                );
                assert!(matches!(status, Status::InvalidDefinition));
                assert_eq!(count, 0);
                assert_eq!(output, [sentinel]);
            }
            for (offset, value) in [
                (4, [0].as_slice()),
                (5, [255].as_slice()),
                (6, [0].as_slice()),
                (7, [0].as_slice()),
                (9, [9].as_slice()),
                (11, f64::NAN.to_le_bytes().as_slice()),
                (21, 2f64.to_le_bytes().as_slice()),
                (38, [2].as_slice()),
                (39, [3].as_slice()),
                (43, [1].as_slice()),
                (47, [1].as_slice()),
                (48, [5].as_slice()),
                (49, [3].as_slice()),
            ] {
                let mut invalid = program.clone();
                invalid[offset..offset + value.len()].copy_from_slice(value);
                let status = scriptsaber_evaluate_frame_v3(
                    invalid.as_ptr(),
                    invalid.len(),
                    0.0,
                    output.as_mut_ptr(),
                    1,
                    &mut count,
                );
                assert!(
                    matches!(status, Status::InvalidDefinition),
                    "field at {offset}"
                );
                assert_eq!(count, 0);
                assert_eq!(output, [sentinel]);
            }
        }

        let mut invalid = encoded.clone();
        invalid[4..12].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(decode_definition(&invalid).is_none());
        let mut invalid = encoded.clone();
        let program_offset = encoded.len() - program.len();
        invalid[program_offset + 4] = 3;
        assert!(decode_definition(&invalid).is_none());
        let mut appended = encoded;
        appended.push(0);
        assert!(decode_definition(&appended).is_none());
    }

    #[test]
    fn reports_trail_targets_through_the_abi() {
        let source = br#"blade { let body = box(1mm, 1mm, 1mm) }
            grip {}
            trail { let ribbon = plane(bottom = 0mm, top = 5mm) }
            on frame { trail.ribbon.color(#123456) }"#;
        let definition = open(source).unwrap();
        let program = read_program(&encode_definition(&definition), 1);
        let mut output = [FrameUpdate::default()];
        run_abi(&program, 0.0, &mut output, 1);
        assert_eq!(
            output[0],
            FrameUpdate {
                target_kind: 1,
                target_index: 0,
                color_kind: 0,
                stop_count: 1,
                colors: [0x123456, 0, 0, 0],
                positions: [0.0; 4],
            }
        );
    }

    #[test]
    fn rejects_old_definition_and_program_headers() {
        let encoded = encode_definition(&open(RIB_MOTION).unwrap());
        let mut old_definition = encoded.clone();
        old_definition[..4].copy_from_slice(b"SSB\x09");
        assert!(decode_definition(&old_definition).is_none());

        let program = read_program(&encoded, 1);
        let mut old_program = program.clone();
        old_program[..4].copy_from_slice(b"SSF\x01");
        let mut output = [FrameUpdate::default()];
        let mut count = 0;
        // SAFETY: All supplied ranges are live and disjoint.
        let status = unsafe {
            scriptsaber_evaluate_frame_v3(
                old_program.as_ptr(),
                old_program.len(),
                0.0,
                output.as_mut_ptr(),
                output.len(),
                &mut count,
            )
        };
        assert!(matches!(status, Status::InvalidDefinition));
        assert_eq!(count, 0);
    }

    #[test]
    fn static_and_no_op_frame_sources_have_no_program() {
        let static_source =
            b"blade { let b = box(1mm, 1mm, 1mm) } grip {} trail { let s = stock } on frame {}\n";
        let no_op_source = b"blade { let b = box(1mm, 1mm, 1mm) } grip {} trail { let s = stock } on frame { let t = saber.speed }\n";
        let static_encoded = encode_definition(&open(static_source).unwrap());
        let no_op_encoded = encode_definition(&open(no_op_source).unwrap());
        assert_eq!(no_op_encoded, static_encoded);
        for source in [static_source.as_slice(), no_op_source.as_slice(), COMPACT] {
            let definition = encode_definition(&open(source).unwrap());
            let mut result = FrameProgramResult::default();
            // SAFETY: The input and output record are live and disjoint. The empty buffer is null.
            let status = unsafe {
                scriptsaber_frame_program_v3(
                    definition.as_ptr(),
                    definition.len(),
                    ptr::null_mut(),
                    0,
                    &mut result,
                )
            };
            assert!(matches!(status, Status::PartMissing));
            assert_eq!((result.program_bytes, result.max_updates), (0, 0));
        }
    }

    #[test]
    fn rejects_live_division_overflow_and_underflow_without_publishing_partial_output() {
        let tiny = format!("0.{}1", "0".repeat(299));
        let huge = format!("1{}", "0".repeat(308));
        for (first, second, speed) in [(&tiny, &huge, f32::MAX), (&huge, &tiny, f32::from_bits(1))]
        {
            let source = format!(
                "blade {{ let b = box(1mm, 1mm, 1mm) }} grip {{}} trail {{}} on frame {{\n\
                    blade.b.color(#ABCDEF)\n\
                    let t = saber.speed / (8m / 1s) / {first} / {second}\n\
                    blade.b.color(mix(#000000, #FFFFFF, t))\n\
                 }}"
            );
            let definition = encode_definition(&open(source.as_bytes()).unwrap());
            let program = read_program(&definition, 2);
            let sentinel = FrameUpdate {
                target_kind: 0,
                target_index: 99,
                color_kind: 0,
                stop_count: 1,
                colors: [u32::MAX; 4],
                positions: [0.0; 4],
            };
            let mut output = [sentinel; 2];
            let mut count = usize::MAX;
            for capacity in [output.len(), output.len() - 1] {
                // SAFETY: All supplied ranges are live and disjoint.
                let status = unsafe {
                    scriptsaber_evaluate_frame_v3(
                        program.as_ptr(),
                        program.len(),
                        speed,
                        output.as_mut_ptr(),
                        capacity,
                        &mut count,
                    )
                };
                assert!(matches!(status, Status::InvalidDefinition));
                assert_eq!(count, 0);
                assert_eq!(output, [sentinel; 2]);
            }
            run_abi(&program, 0.0, &mut output, 2);
            assert_eq!(output[1].colors[0], 0);
        }
    }

    fn read_program(definition: &[u8], expected_updates: usize) -> Vec<u8> {
        let mut result = FrameProgramResult::default();
        // SAFETY: The input and result are disjoint live allocations; the empty output is null.
        let status = unsafe {
            scriptsaber_frame_program_v3(
                definition.as_ptr(),
                definition.len(),
                ptr::null_mut(),
                0,
                &mut result,
            )
        };
        assert!(matches!(status, Status::BufferTooSmall));
        assert_eq!(result.max_updates, expected_updates);
        let mut program = vec![0; result.program_bytes];
        // SAFETY: All supplied ranges are valid, live and disjoint.
        let status = unsafe {
            scriptsaber_frame_program_v3(
                definition.as_ptr(),
                definition.len(),
                program.as_mut_ptr(),
                program.len(),
                &mut result,
            )
        };
        assert!(matches!(status, Status::Ok));
        assert_eq!(result.max_updates, expected_updates);
        program
    }

    fn run_abi(program: &[u8], speed: f32, output: &mut [FrameUpdate], expected_count: usize) {
        let mut count = 0;
        // SAFETY: All supplied ranges are valid, live and disjoint.
        let status = unsafe {
            scriptsaber_evaluate_frame_v3(
                program.as_ptr(),
                program.len(),
                speed,
                output.as_mut_ptr(),
                output.len(),
                &mut count,
            )
        };
        assert!(matches!(status, Status::Ok));
        assert_eq!(count, expected_count);
    }
}
