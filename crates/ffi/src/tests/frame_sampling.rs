use super::{allocations::measure, viewer::*, *};

#[test]
fn gameplay_trail_uses_prepared_storage_from_first_pose_to_maximum_subdivision() {
    let mut handle = 0;
    let id = b"builtin/pulse-reactor";
    unsafe {
        assert_eq!(scriptsaber_create_v1(HOST_VR_SOLO, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_select_source_v1(handle, id.as_ptr(), id.len() as u32),
            Status::Ok
        );
        let mut sections = vec![TrailSection::default(); MAX_TRAIL_SECTIONS];
        let mut count = 0;
        let (_, allocations) = measure(|| {
            for i in 0..=MAX_TRAIL_SAMPLES {
                let pose = TrailFrame {
                    time: i as f32 * 0.0001,
                    bottom: [0.; 3],
                    rotation: [
                        [0., 0., 0., 1.],
                        [0., 1., 0., 1.],
                        [0., 1., 0., 0.],
                        [0., 1., 0., -1.],
                    ][i % 4],
                };
                if i == MAX_TRAIL_SAMPLES {
                    assert_eq!(
                        scriptsaber_trail_geometry_v1(
                            handle,
                            CONTENT_ACTIVE,
                            HAND_LEFT,
                            0,
                            &pose,
                            ptr::null(),
                            ptr::null_mut(),
                            0,
                            &mut count,
                        ),
                        Status::BufferTooSmall
                    );
                    assert_eq!(count as usize, MAX_TRAIL_SECTIONS);
                }
                assert_eq!(
                    scriptsaber_trail_geometry_v1(
                        handle,
                        CONTENT_ACTIVE,
                        HAND_LEFT,
                        0,
                        &pose,
                        ptr::null(),
                        sections.as_mut_ptr(),
                        sections.len() as u32,
                        &mut count,
                    ),
                    Status::Ok
                );
            }
        });
        assert_eq!(allocations, 0);
        assert_eq!(count as usize, MAX_TRAIL_SECTIONS);
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn gameplay_frames_and_two_trails_do_not_allocate_or_reuse_stale_paints() {
    let mut handle = 0;
    let id = b"builtin/pulse-reactor";
    unsafe {
        assert_eq!(scriptsaber_create_v1(HOST_VR_SOLO, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_select_source_v1(handle, id.as_ptr(), id.len() as u32),
            Status::Ok
        );
        let sample = FrameSample {
            hand: HAND_LEFT,
            time_s: 1.0,
            speed_mps: 3.0,
        };
        let evaluate = |frame: &FrameSample| {
            let mut paints = [EvaluatedPaint::default(); 4];
            let mut count = 0;
            assert_eq!(
                scriptsaber_evaluate_frame_v1(
                    handle,
                    CONTENT_ACTIVE,
                    frame,
                    paints.as_mut_ptr(),
                    4,
                    &mut count
                ),
                Status::Ok
            );
            assert_eq!(count, 3);
            paints
        };
        let ages = [0.0, 0.5, 1.0];
        let colors = |frame: &FrameSample, index, player| {
            let mut samples = [TrailColorSample::default(); 3];
            let mut count = 0;
            assert_eq!(
                scriptsaber_trail_colors_v1(
                    handle,
                    CONTENT_ACTIVE,
                    index,
                    frame,
                    player,
                    ages.as_ptr(),
                    3,
                    samples.as_mut_ptr(),
                    3,
                    &mut count
                ),
                Status::Ok
            );
            assert_eq!(count, 3);
            samples
        };
        let initial = evaluate(&sample);
        let gradient = colors(&sample, 0, 0xff112233);
        let fixed = colors(&sample, 1, 0xff112233);
        let (_, allocations) = measure(|| {
            for index in 0..100 {
                for hand in [HAND_LEFT, HAND_RIGHT] {
                    let frame = FrameSample {
                        hand,
                        time_s: 1.0 + f64::from(index) * 0.01,
                        speed_mps: 3.0 + (index % 6) as f32,
                    };
                    std::hint::black_box(evaluate(&frame));
                    std::hint::black_box(colors(&frame, 0, 0xff112233));
                    assert_eq!(colors(&frame, 1, 0xff445566), fixed);
                }
            }
        });
        assert_eq!(allocations, 0);
        assert_ne!(colors(&sample, 0, 0xff445566), gradient);
        assert_ne!(
            colors(
                &FrameSample {
                    speed_mps: 10.0,
                    ..sample
                },
                0,
                0xff112233
            ),
            gradient
        );
        assert_eq!(evaluate(&sample), initial);
        let note = GameNotification {
            time_s: sample.time_s,
            kind: EVENT_NOTE_CUT,
            hand: sample.hand,
            value: 0,
            reserved: 0,
        };
        let (cut, allocations) = measure(|| {
            assert_eq!(scriptsaber_notify_game_v1(handle, &note), Status::Ok);
            evaluate(&sample)
        });
        assert_eq!(allocations, 0);
        assert_ne!(cut, initial);
        assert_eq!(evaluate(&sample), cut);
        assert_eq!(
            evaluate(&FrameSample {
                time_s: 1.2,
                ..sample
            }),
            initial
        );
        assert_eq!(
            evaluate(&FrameSample {
                hand: HAND_RIGHT,
                ..sample
            }),
            initial
        );
        assert_eq!(evaluate(&sample), cut);
        let combo = GameNotification {
            kind: EVENT_COMBO,
            hand: HAND_SONG,
            value: 100,
            ..note
        };
        assert_eq!(scriptsaber_notify_game_v1(handle, &combo), Status::Ok);
        assert_ne!(evaluate(&sample), cut);
        assert_eq!(scriptsaber_reset_song_v1(handle), Status::Ok);
        assert_eq!(evaluate(&sample), initial);
        assert_eq!(
            evaluate(&FrameSample {
                time_s: 0.0,
                ..sample
            }),
            initial
        );
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn short_and_invalid_frame_requests_leave_output_arrays_untouched() {
    let mut handle = 0;
    let id = b"builtin/pulse-reactor";
    unsafe {
        assert_eq!(scriptsaber_create_v1(HOST_VR, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_select_source_v1(handle, id.as_ptr(), id.len() as u32),
            Status::Ok
        );
        let frame = FrameSample {
            time_s: 1.0,
            speed_mps: 3.0,
            hand: HAND_LEFT,
        };
        let mut paints = [EvaluatedPaint::default(); 3];
        let mut colors = [TrailColorSample::default(); 3];
        let ages = [0.0, 0.5, 1.0];
        let mut count = 99;
        for (sample, capacity, status, length) in [
            (frame, 0, Status::BufferTooSmall, 3),
            (frame, 2, Status::BufferTooSmall, 3),
            (
                FrameSample {
                    speed_mps: -1.0,
                    ..frame
                },
                3,
                Status::InvalidArgument,
                99,
            ),
            (
                FrameSample {
                    time_s: f64::NAN,
                    ..frame
                },
                3,
                Status::InvalidArgument,
                99,
            ),
        ] {
            count = 99;
            assert_eq!(
                scriptsaber_evaluate_frame_v1(
                    handle,
                    CONTENT_ACTIVE,
                    &sample,
                    paints.as_mut_ptr(),
                    capacity,
                    &mut count
                ),
                status
            );
            assert_eq!(count, length);
            assert_eq!(paints, [EvaluatedPaint::default(); 3]);
            count = 99;
            assert_eq!(
                scriptsaber_trail_colors_v1(
                    handle,
                    CONTENT_ACTIVE,
                    0,
                    &sample,
                    0xff112233,
                    ages.as_ptr(),
                    3,
                    colors.as_mut_ptr(),
                    capacity,
                    &mut count
                ),
                status
            );
            assert_eq!(count, length);
            assert_eq!(colors, [TrailColorSample::default(); 3]);
        }
        let invalid = [0.0, f32::NAN, 1.0];
        assert_eq!(
            scriptsaber_trail_colors_v1(
                handle,
                CONTENT_ACTIVE,
                0,
                ptr::null(),
                0,
                invalid.as_ptr(),
                3,
                colors.as_mut_ptr(),
                3,
                &mut count
            ),
            Status::InvalidArgument
        );
        assert_eq!(colors, [TrailColorSample::default(); 3]);
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn frame_and_trail_outputs_validate_pointers_and_allow_retry() {
    fn check<T: Copy + Default + PartialEq + std::fmt::Debug>(
        call: impl Fn(&FrameSample, *mut T, u32, *mut u32) -> Status,
    ) {
        let requested = FrameSample {
            hand: HAND_LEFT,
            time_s: 2.0,
            speed_mps: 3.0,
        };
        let previous = FrameSample {
            time_s: 1.0,
            ..requested
        };
        let mut direct = [T::default(); 3];
        let mut count = 0;
        assert_eq!(
            call(&requested, direct.as_mut_ptr(), 3, &mut count),
            Status::Ok
        );
        assert_eq!(count, 3);

        let mut output = [T::default(); 3];
        assert_eq!(
            call(&previous, output.as_mut_ptr(), 3, &mut count),
            Status::Ok
        );
        let previous_output = output;
        count = 99;
        let (_, allocations) = measure(|| {
            assert_eq!(
                call(&requested, output.as_mut_ptr(), 3, ptr::null_mut()),
                Status::InvalidArgument,
            );
            assert_eq!(
                call(&requested, ptr::null_mut(), 3, &mut count),
                Status::InvalidArgument,
            );
            assert_eq!(count, 99);
            for (data, capacity) in [(ptr::null_mut(), 0), (output.as_mut_ptr(), 2)] {
                count = 99;
                assert_eq!(
                    call(&requested, data, capacity, &mut count),
                    Status::BufferTooSmall,
                );
                assert_eq!(count, 3);
                assert_eq!(output, previous_output);
            }
        });
        assert_eq!(allocations, 0);
        assert_eq!(
            call(&requested, output.as_mut_ptr(), 3, &mut count),
            Status::Ok
        );
        assert_eq!(count, 3);
        assert_eq!(output, direct);
    }

    let mut handle = 0;
    let id = b"builtin/pulse-reactor";
    unsafe {
        assert_eq!(scriptsaber_create_v1(HOST_VR_SOLO, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_select_source_v1(handle, id.as_ptr(), id.len() as u32),
            Status::Ok
        );
        check(|frame, paints, capacity, count| {
            scriptsaber_evaluate_frame_v1(handle, CONTENT_ACTIVE, frame, paints, capacity, count)
        });
        let ages = [0.0, 0.5, 1.0];
        check(|frame, colors, capacity, count| {
            scriptsaber_trail_colors_v1(
                handle,
                CONTENT_ACTIVE,
                0,
                frame,
                0xff112233,
                ages.as_ptr(),
                3,
                colors,
                capacity,
                count,
            )
        });
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn invalid_output_pointers_skip_preview_frame_evaluation() {
    fn check<T: Default>(call: impl Fn(*mut T, u32, *mut u32) -> Status) {
        let mut output = [T::default(), T::default(), T::default()];
        let mut count = 0;
        // Preview evaluation allocates its paint list. A valid call verifies
        // that allocation can distinguish evaluation from early rejection.
        let (status, evaluated_allocations) = measure(|| call(output.as_mut_ptr(), 3, &mut count));
        assert_eq!(status, Status::Ok);
        assert_eq!(count, 3);
        assert!(evaluated_allocations > 0);

        for (data, count) in [
            (output.as_mut_ptr(), ptr::null_mut()),
            (ptr::null_mut(), &mut count as *mut u32),
        ] {
            let (status, allocations) = measure(|| call(data, 3, count));
            assert_eq!(status, Status::InvalidArgument);
            assert_eq!(allocations, 0);
        }
    }

    let mut handle = 0;
    let id = b"builtin/pulse-reactor";
    unsafe {
        assert_eq!(scriptsaber_create_v1(HOST_VR_SOLO, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_select_source_v1(handle, id.as_ptr(), id.len() as u32),
            Status::Ok
        );
        let frame = FrameSample {
            hand: HAND_LEFT,
            time_s: 2.0,
            speed_mps: 3.0,
        };
        check(|paints, capacity, count| {
            scriptsaber_evaluate_frame_v1(handle, CONTENT_PREVIEW, &frame, paints, capacity, count)
        });
        let ages = [0.0, 0.5, 1.0];
        check(|colors, capacity, count| {
            scriptsaber_trail_colors_v1(
                handle,
                CONTENT_PREVIEW,
                0,
                &frame,
                0xff112233,
                ages.as_ptr(),
                3,
                colors,
                capacity,
                count,
            )
        });
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}
