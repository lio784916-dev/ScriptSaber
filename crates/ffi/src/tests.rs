use super::{
    viewer::{
        scriptsaber_register_adjusted_source_v1, scriptsaber_studio_command_v1,
        scriptsaber_viewer_state_v1,
    },
    *,
};
use std::mem::{align_of, offset_of, size_of};

#[test]
fn c_layout_uses_documented_widths() {
    assert_eq!((size_of::<UiVertex>(), align_of::<UiVertex>()), (48, 4));
    assert_eq!(
        (
            offset_of!(UiVertex, color),
            offset_of!(UiVertex, sdf_params),
            offset_of!(UiVertex, border_color),
            offset_of!(UiVertex, corner_radius),
            offset_of!(UiVertex, border_width),
            offset_of!(UiVertex, reserved),
        ),
        (16, 24, 32, 36, 40, 44)
    );
    assert_eq!(
        (size_of::<UiDrawBatch>(), offset_of!(UiDrawBatch, clip_rect)),
        (32, 16)
    );
    assert_eq!(
        (size_of::<InputEvent>(), offset_of!(InputEvent, pane)),
        (24, 20)
    );
    assert_eq!(
        (
            size_of::<StepInfo>(),
            offset_of!(StepInfo, mesh_generations)
        ),
        (56, 4)
    );
    assert_eq!(offset_of!(StepInfo, atlas_generation), 16);
    assert_eq!(offset_of!(StepInfo, preview_content_generation), 36);
    assert_eq!(offset_of!(StepInfo, preview_handheld), 40);
    assert_eq!(offset_of!(StepInfo, preview_time_s), 48);
    use scriptsaber_app::SaberInfo;
    assert_eq!(
        (size_of::<SaberInfo>(), offset_of!(SaberInfo, enabled)),
        (24, 8)
    );
    assert_eq!(offset_of!(SaberInfo, stock_trail), 12);
    assert_eq!(size_of::<UiMeshInfo>(), 12);
    assert_eq!(size_of::<AtlasInfo>(), 16);
    assert_eq!(size_of::<ActionInfo>(), 12);
    assert_eq!(
        (
            size_of::<PreviewScene>(),
            offset_of!(PreviewScene, studio),
            offset_of!(PreviewScene, grid_count)
        ),
        (128, 112, 120)
    );
    assert_eq!(offset_of!(PreviewScene, model_zoom_min), 92);
    assert_eq!(offset_of!(PreviewScene, hand), 124);
    assert_eq!(size_of::<PreviewGridLine>(), 32);
    assert_eq!(offset_of!(PreviewGridLine, mark), 28);
    assert_eq!(size_of::<PreviewTrailInfo>(), 16);
    assert_eq!(size_of::<PreviewTrailVertex>(), 20);
    assert_eq!(size_of::<MeshVertex>(), 32);
    assert_eq!(size_of::<MeshInfo>(), 16);
}

#[test]
fn caller_buffers_are_atomic_and_handles_have_independent_lifecycles() {
    let (mut handle, mut other) = (0, 0);
    unsafe {
        assert_eq!(scriptsaber_create_v1(1, &mut handle), Status::Ok);
        assert_eq!(scriptsaber_create_v1(0, &mut other), Status::Ok);
        assert_ne!(handle, other);
        assert_eq!(
            scriptsaber_set_viewport_v1(handle, 0, 960.0, 600.0, 1.0),
            Status::Ok
        );
        assert_eq!(
            scriptsaber_set_viewport_v1(handle, 0, f32::NAN, 600.0, 1.0),
            Status::InvalidArgument
        );
        let mut step = StepInfo::default();
        assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
        assert_eq!(step.flags, 3);
        assert_eq!(step.atlas_pages, 1);

        let mut mesh = UiMeshInfo::default();
        assert_eq!(
            scriptsaber_ui_mesh_v1(
                handle,
                0,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                &mut mesh
            ),
            Status::BufferTooSmall
        );
        let batch = UiDrawBatch {
            reserved: 7,
            ..UiDrawBatch::default()
        };
        let vertex = UiVertex {
            kind: 99,
            ..UiVertex::default()
        };
        let mut batches = vec![batch; mesh.batch_count as usize];
        let mut vertices = vec![vertex; mesh.vertex_count as usize];
        let mut indices = vec![u32::MAX; mesh.index_count as usize];
        assert_eq!(
            scriptsaber_ui_mesh_v1(
                handle,
                0,
                batches.as_mut_ptr(),
                mesh.batch_count,
                vertices.as_mut_ptr(),
                mesh.vertex_count,
                indices.as_mut_ptr(),
                mesh.index_count - 1,
                &mut mesh
            ),
            Status::BufferTooSmall
        );
        assert!(batches.iter().all(|value| *value == batch));
        assert!(vertices.iter().all(|value| *value == vertex));
        assert!(indices.iter().all(|&value| value == u32::MAX));
        assert_eq!(
            scriptsaber_ui_mesh_v1(
                handle,
                0,
                batches.as_mut_ptr(),
                mesh.batch_count,
                vertices.as_mut_ptr(),
                mesh.vertex_count,
                indices.as_mut_ptr(),
                mesh.index_count,
                &mut mesh
            ),
            Status::Ok
        );
        assert!(vertices.iter().any(|vertex| vertex.kind == 1));
        assert!(indices.iter().all(|&index| index < mesh.vertex_count));
        let mut atlas = AtlasInfo::default();
        assert_eq!(
            scriptsaber_ui_atlas_v1(handle, 0, ptr::null_mut(), 0, &mut atlas),
            Status::BufferTooSmall
        );
        assert_eq!(
            (atlas.width, atlas.height, atlas.byte_count),
            (1024, 1024, 1024 * 1024)
        );
        let mut data = vec![42; atlas.byte_count as usize];
        assert_eq!(
            scriptsaber_ui_atlas_v1(handle, 0, data.as_mut_ptr(), atlas.byte_count, &mut atlas),
            Status::Ok
        );
        assert!(data.iter().any(|&texel| texel > 127));
        assert_eq!(
            scriptsaber_ui_atlas_v1(other, 0, ptr::null_mut(), 0, &mut atlas),
            Status::NotFound
        );
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
        assert_eq!(
            scriptsaber_step_v1(handle, 0.0, &mut step),
            Status::InvalidState
        );
        assert_eq!(scriptsaber_destroy_v1(other), Status::Ok);
    }
}

#[test]
fn vr_panes_publish_independent_mesh_generations() {
    unsafe {
        for host in [0, 1, 2, 3] {
            let mut handle = 0;
            assert_eq!(scriptsaber_create_v1(host, &mut handle), Status::Ok);
            let mut step = StepInfo::default();
            assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
            let probe = |pane| {
                let mut mesh = UiMeshInfo::default();
                let status = scriptsaber_ui_mesh_v1(
                    handle,
                    pane,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    0,
                    &mut mesh,
                );
                (status, mesh)
            };
            assert_eq!(probe(0).0, Status::BufferTooSmall);
            assert_eq!(probe(3).0, Status::InvalidArgument);
            if host == 0 {
                assert_eq!(step.flags, 15);
                assert_eq!(step.mesh_generations, [1; 3]);
                assert_eq!(probe(1).0, Status::BufferTooSmall);
                assert_eq!(probe(2).0, Status::BufferTooSmall);
                assert_eq!(
                    scriptsaber_set_viewport_v1(handle, 1, 400.0, 600.0, 1.0),
                    Status::Ok
                );
                assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
                assert_eq!((step.flags, step.mesh_generations), (4, [1, 2, 1]));
            } else {
                assert_eq!(step.flags, 3);
                assert_eq!(step.mesh_generations, [1, 0, 0]);
                assert_eq!(probe(1).0, Status::NotFound);
                assert_eq!(probe(2).0, Status::NotFound);
                assert_eq!(
                    scriptsaber_set_viewport_v1(handle, 2, 400.0, 600.0, 1.0),
                    Status::InvalidArgument
                );
            }
            assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
        }
    }
}

#[test]
fn adjusted_source_registration_and_reset_round_trip_through_c_abi() {
    let mut handle = 0;
    unsafe {
        assert_eq!(scriptsaber_create_v1(0, &mut handle), Status::Ok);
        let mut data = [0; 4096];
        let mut count = 0;
        assert_eq!(
            scriptsaber_viewer_state_v1(handle, data.as_mut_ptr(), data.len() as u32, &mut count),
            Status::Ok
        );
        let state = std::str::from_utf8(&data[..count as usize]).unwrap();
        let parent = state.split_once(r#""contentId":""#).unwrap().1[..64].to_owned();
        let source = format!(
            r#"meta {{"adjustedFrom":"{parent}"}}
blade {{ let body = box(12mm, 12mm, 700mm) }}
grip {{}}
trail {{ let original = stock }}
adjust {{ length = 1.5 }}
"#
        );
        assert_eq!(
            scriptsaber_register_adjusted_source_v1(
                handle,
                parent.as_ptr(),
                64,
                source.as_ptr(),
                source.len() as u32,
            ),
            Status::Ok
        );
        let mut saber = scriptsaber_app::SaberInfo::default();
        assert_eq!(
            viewer::scriptsaber_saber_v1(handle, 0, 1, &mut saber),
            Status::Ok
        );
        assert_eq!(
            (saber.enabled, saber.stock_trail, saber.mesh_count),
            (1, 1, 1)
        );
        assert_eq!(
            scriptsaber_set_preview_player_colors_v1(handle, 0xff030201, 0xff060504),
            Status::Ok
        );
        let mut step = StepInfo::default();
        assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
        for (index, expected_color) in [(0, 0xff030201), (1, 0xff060504)] {
            let mut mesh = MeshInfo::default();
            assert_eq!(
                scriptsaber_preview_mesh_v1(
                    handle,
                    index,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    0,
                    &mut mesh,
                ),
                Status::BufferTooSmall
            );
            assert_eq!(mesh.color, expected_color);
        }
        for kind in [1, 2] {
            let event = InputEvent {
                kind,
                pane: 1,
                x: 0.5,
                y: 72.0 / 600.0,
                ..InputEvent::default()
            };
            assert_eq!(
                scriptsaber_push_input_v1(handle, &event, ptr::null(), 0),
                Status::Ok
            );
        }
        assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
        let mut action = ActionInfo::default();
        assert_eq!(
            scriptsaber_poll_action_v1(handle, data.as_mut_ptr(), data.len() as u32, &mut action),
            Status::Ok
        );
        assert_eq!(action.kind, 7);
        assert_eq!(
            std::str::from_utf8(&data[..action.byte_count as usize]).unwrap(),
            format!(r#"{{"parentContentId":"{parent}","source":""}}"#),
        );
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action.id, 0, ptr::null(), 0),
            Status::Ok
        );
        assert_eq!(
            viewer::scriptsaber_saber_v1(handle, 0, 1, &mut saber),
            Status::Ok
        );
        assert_eq!(saber.stock_trail, 0);
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn host_can_load_mesh_and_save_source_through_actions() {
    let (mut handle, mut action_id) = (0, 0);
    let id = b"custom.scriptsaber";
    let catalog = br#"[{"id":"custom.scriptsaber","name":"Custom"}]"#;
    let source = include_bytes!("../../core/tests/fixtures/compact-prism-core.scriptsaber");
    unsafe {
        assert_eq!(scriptsaber_create_v1(1, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_sync_catalog_v1(handle, catalog.as_ptr(), catalog.len() as u32),
            Status::Ok
        );
        assert_eq!(
            scriptsaber_select_source_v1(handle, id.as_ptr(), id.len() as u32),
            Status::Ok
        );
        let mut action = ActionInfo::default();
        let mut data = [0; 4096];
        assert_eq!(
            scriptsaber_poll_action_v1(handle, data.as_mut_ptr(), data.len() as u32, &mut action),
            Status::Ok
        );
        assert_eq!(action.kind, 3);
        let state = std::str::from_utf8(&data[..action.byte_count as usize]).unwrap();
        assert!(state.contains(r#""selected":"custom.scriptsaber""#));
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action.id, 0, ptr::null(), 0),
            Status::Ok
        );
        assert_eq!(
            scriptsaber_poll_action_v1(handle, ptr::null_mut(), 0, &mut action),
            Status::BufferTooSmall
        );
        assert_eq!(action.kind, 2);
        assert_eq!(action.byte_count as usize, id.len());
        // A size probe does not make the request eligible for completion.
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action.id, 0, source.as_ptr(), source.len() as u32),
            Status::NotFound
        );
        assert_eq!(
            scriptsaber_poll_action_v1(handle, data.as_mut_ptr(), data.len() as u32, &mut action),
            Status::Ok
        );
        assert_eq!(&data[..id.len()], id);
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action.id, 0, source.as_ptr(), source.len() as u32),
            Status::Ok
        );
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action.id, 0, source.as_ptr(), source.len() as u32),
            Status::NotFound
        );
        let mut step = StepInfo::default();
        assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
        let mut scene = PreviewScene::default();
        assert_eq!(scriptsaber_preview_scene_v1(handle, &mut scene), Status::Ok);
        assert_eq!(scene.mesh_count, 2);
        assert_eq!(scene.visible, 1);
        assert_eq!(scene.grid_count, 18);
        assert_eq!(scene.hand, 0);
        assert_eq!(
            scriptsaber_preview_grid_v1(handle, ptr::null_mut(), 0),
            Status::BufferTooSmall
        );
        let mut lines = [PreviewGridLine::default(); 18];
        assert_eq!(
            scriptsaber_preview_grid_v1(handle, lines.as_mut_ptr(), 18),
            Status::Ok
        );
        assert_eq!(
            (lines[0].start_m, lines[0].end_m),
            ([0.0, 0.3, 0.0], [0.0, -0.3, 0.0])
        );
        assert_eq!(
            (lines[1].start_m, lines[1].end_m),
            ([0.0, 0.3, 1.0], [0.0, -0.3, 1.0])
        );
        assert_eq!(lines.iter().filter(|line| line.mark != 0).count(), 2);
        let mut mesh = MeshInfo::default();
        assert_eq!(
            scriptsaber_preview_mesh_v1(
                handle,
                0,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                &mut mesh
            ),
            Status::BufferTooSmall
        );
        assert_eq!((mesh.vertex_count, mesh.index_count), (24, 36));
        let mut vertices = [MeshVertex::default(); 24];
        let mut indices = [0; 36];
        assert_eq!(
            scriptsaber_preview_mesh_v1(
                handle,
                0,
                vertices.as_mut_ptr(),
                24,
                indices.as_mut_ptr(),
                36,
                &mut mesh
            ),
            Status::Ok
        );
        assert!(
            vertices
                .iter()
                .any(|vertex| (vertex.position[2] - 0.7).abs() < 0.0001)
        );
        assert_eq!(
            scriptsaber_save_source_v1(
                handle,
                id.as_ptr(),
                id.len() as u32,
                source.as_ptr(),
                source.len() as u32,
                &mut action_id
            ),
            Status::Ok
        );
        assert_eq!(
            scriptsaber_poll_action_v1(handle, data.as_mut_ptr(), data.len() as u32, &mut action),
            Status::Ok
        );
        assert_eq!((action.kind, action.id), (6, action_id));
        let payload = std::str::from_utf8(&data[..action.byte_count as usize]).unwrap();
        assert!(payload.contains("\"id\":\"custom.scriptsaber\""));
        assert!(payload.contains("\"source\":"));
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action_id, 0, ptr::null(), 0),
            Status::Ok
        );
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn rotation_axis_uses_normalized_panel_positions_and_step_seconds() {
    let mut handle = 0;
    unsafe {
        assert_eq!(scriptsaber_create_v1(0, &mut handle), Status::Ok);
        let step = |dt| {
            let mut info = StepInfo::default();
            assert_eq!(scriptsaber_step_v1(handle, dt, &mut info), Status::Ok);
            info
        };
        let vertices = || {
            let mut mesh = MeshInfo::default();
            assert_eq!(
                scriptsaber_preview_mesh_v1(
                    handle,
                    0,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    0,
                    &mut mesh
                ),
                Status::BufferTooSmall
            );
            let mut vertices = vec![MeshVertex::default(); mesh.vertex_count as usize];
            let mut indices = vec![0; mesh.index_count as usize];
            assert_eq!(
                scriptsaber_preview_mesh_v1(
                    handle,
                    0,
                    vertices.as_mut_ptr(),
                    mesh.vertex_count,
                    indices.as_mut_ptr(),
                    mesh.index_count,
                    &mut mesh,
                ),
                Status::Ok
            );
            vertices
        };
        let stick = |pane, x: f32, value: f32| {
            let event = InputEvent {
                kind: 8,
                pane,
                x,
                y: 0.1,
                value,
                ..InputEvent::default()
            };
            scriptsaber_push_input_v1(handle, &event, ptr::null(), 0)
        };

        step(0.0);
        let before = vertices();
        assert_eq!(stick(1, 0.1, 1.0), Status::Ok);
        assert_eq!(step(0.5).flags, 0);
        assert_eq!(stick(3, 0.1, 1.0), Status::InvalidArgument);
        assert_eq!(stick(0, 0.1, f32::NAN), Status::InvalidArgument);
        assert_eq!(stick(0, -0.1, 1.0), Status::Ok);
        assert_eq!(step(0.5).flags, 0);
        assert_eq!(stick(0, 0.1, 0.2), Status::Ok);
        assert_eq!(step(0.5).flags, 0);
        assert_eq!(vertices(), before);
        assert_eq!(stick(0, 0.1, 1.0), Status::Ok);
        assert_eq!(step(0.5).flags, 2);
        let after = vertices();
        assert_ne!(after, before);
        for (old, new) in before.iter().zip(after) {
            let [x, y, z] = old.position;
            let [turned_x, turned_y, turned_z] = new.position;
            assert!(
                (turned_x + (y - 0.12)).abs() < 1e-6
                    && ((turned_y - 0.12) - x).abs() < 1e-6
                    && turned_z == z
            );
        }
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn studio_commands_drive_the_source_tab_and_commit_only_when_the_reply_fits() {
    let mut handle = 0;
    unsafe {
        assert_eq!(scriptsaber_create_v1(1, &mut handle), Status::Ok);
        let source = b"blade {";
        let open = |source: &[u8], output: *mut u8, capacity, count| {
            scriptsaber_studio_command_v1(
                handle,
                b"open".as_ptr(),
                4,
                source.as_ptr(),
                source.len() as u32,
                output,
                capacity,
                count,
            )
        };
        let mut count = 0;
        assert_eq!(
            open(source, ptr::null_mut(), 0, &mut count),
            Status::BufferTooSmall
        );
        assert_eq!(
            session(handle, |app| {
                let state = app.viewer_json()?;
                assert!(
                    std::str::from_utf8(&state)
                        .unwrap()
                        .contains(r#""source":null"#)
                );
                Ok(())
            }),
            Status::Ok
        );
        let mut data = vec![0; count as usize];
        assert_eq!(
            open(source, data.as_mut_ptr(), count, &mut count),
            Status::Ok
        );
        let json = std::str::from_utf8(&data[..count as usize]).unwrap();
        assert!(json.contains(r#""ok":true"#));
        assert_eq!(
            session(handle, |app| {
                let state = app.viewer_json()?;
                assert!(
                    std::str::from_utf8(&state)
                        .unwrap()
                        .contains(r#""source":"blade {""#)
                );
                Ok(())
            }),
            Status::Ok
        );
        let command = |command: &str, data: &mut [u8], count: &mut u32| {
            scriptsaber_studio_command_v1(
                handle,
                command.as_ptr(),
                command.len() as u32,
                ptr::null(),
                0,
                data.as_mut_ptr(),
                data.len() as u32,
                count,
            )
        };
        let mut reply = [0; 4096];
        for name in ["edit", "share"] {
            assert_eq!(command(name, &mut reply, &mut count), Status::Ok);
            assert!(
                std::str::from_utf8(&reply[..count as usize])
                    .unwrap()
                    .contains(r#""ok":false"#)
            );
        }
        for (name, expected) in [
            ("step 0", r#""stop":0"#),
            ("revert", r#""file":"saber-edit.scriptsaber""#),
        ] {
            assert_eq!(command(name, &mut reply, &mut count), Status::Ok);
            let json = std::str::from_utf8(&reply[..count as usize]).unwrap();
            assert!(
                json.contains(r#""ok":true"#) && json.contains(expected),
                "{json}"
            );
        }
        let valid = b"blade { let outline = path2(0mm, 0mm).lineTo(4mm, 0mm).lineTo(0mm, 4mm).close()\nlet body = box(10mm, 10mm, 700mm) } grip {} trail {}";
        assert_eq!(
            open(valid, reply.as_mut_ptr(), reply.len() as u32, &mut count),
            Status::Ok
        );
        assert_eq!(command("step 1", &mut reply, &mut count), Status::Ok);
        assert_eq!(
            session(handle, |app| {
                let state = app.viewer_json()?;
                assert!(
                    std::str::from_utf8(&state)
                        .unwrap()
                        .contains(r#""displayMode":"section""#)
                );
                Ok(())
            }),
            Status::Ok
        );
        assert_eq!(command("save", &mut [], &mut count), Status::BufferTooSmall);
        assert_eq!(
            session(handle, |app| {
                assert!(app.next_action().is_none());
                Ok(())
            }),
            Status::Ok
        );
        assert_eq!(command("save", &mut reply, &mut count), Status::Ok);
        let mut action = ActionInfo::default();
        assert_eq!(
            scriptsaber_poll_action_v1(handle, reply.as_mut_ptr(), reply.len() as u32, &mut action),
            Status::Ok
        );
        assert_eq!(action.kind, 6);
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action.id, 0, ptr::null(), 0),
            Status::Ok
        );
        assert_eq!(
            session(handle, |app| {
                let state = app.viewer_json()?;
                let state = std::str::from_utf8(&state).unwrap();
                assert!(state.contains(r#""page":"source""#));
                assert!(state.contains(r#""dirty":false"#));
                Ok(())
            }),
            Status::Ok
        );
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn viewer_state_reports_stopped_or_playing_through_pointer_input() {
    let mut handle = 0;
    unsafe {
        assert_eq!(scriptsaber_create_v1(1, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_set_viewport_v1(handle, 0, 960.0, 600.0, 1.0),
            Status::Ok
        );
        let state = || {
            let mut data = [0; 4096];
            let mut count = 0;
            assert_eq!(
                scriptsaber_viewer_state_v1(
                    handle,
                    data.as_mut_ptr(),
                    data.len() as u32,
                    &mut count
                ),
                Status::Ok
            );
            std::str::from_utf8(&data[..count as usize])
                .unwrap()
                .to_owned()
        };
        let step = |dt| {
            let mut info = StepInfo::default();
            assert_eq!(scriptsaber_step_v1(handle, dt, &mut info), Status::Ok);
        };
        let click = |x: f32, y: f32| {
            for kind in [1, 2] {
                let event = InputEvent {
                    kind,
                    x: x / 960.0,
                    y: y / 600.0,
                    ..InputEvent::default()
                };
                assert_eq!(
                    scriptsaber_push_input_v1(handle, &event, ptr::null(), 0),
                    Status::Ok
                );
            }
            step(0.0);
        };

        let initial = state();
        assert!(initial.contains(r#""swingPlayback":null"#));
        assert!(!initial.contains(r#""swing":"#) && !initial.contains(r#""playing":"#));
        assert!(!initial.contains(r#""scale":"#));
        step(0.0);
        let preview = || {
            let mut scene = PreviewScene::default();
            assert_eq!(scriptsaber_preview_scene_v1(handle, &mut scene), Status::Ok);
            scene
        };
        let upright = preview();
        assert!(upright.eye_m[0] < 0.0);
        assert_eq!(upright.up, [0.0, 0.0, 1.0]);
        let [left, top, right, bottom] = upright.clip_rect;
        let y = top.midpoint(bottom) / 600.0;
        for (kind, x, y) in [
            (1, (left + (right - left) * 0.25) / 960.0, y),
            (0, left.midpoint(right) / 960.0, y),
            (2, -1.0, -1.0),
        ] {
            let event = InputEvent {
                kind,
                x,
                y,
                ..InputEvent::default()
            };
            assert_eq!(
                scriptsaber_push_input_v1(handle, &event, ptr::null(), 0),
                Status::Ok
            );
        }
        step(0.0);
        assert_eq!(preview(), upright);
        click(653.0, 36.0);
        assert!(state().contains(r#""page":"adjustments""#));
        let unit = (right - left - 20.0) / 5.85;
        let faster = left + 8.0 + (0.85 + 0.95 + 0.85 * 0.5) * unit;
        let playback = left + 4.0 + (0.85 + 0.95 * 0.5) * unit;
        click(faster, 561.0);
        assert!(state().contains(r#""swingPlayback":{"bpm":15.0,"phase":0.25}"#));
        step(0.25);
        assert!(state().contains(r#""swingPlayback":{"bpm":15.0,"phase":0.3125}"#));

        click(819.0, 36.0);
        let source = state();
        assert!(source.contains(r#""source":{"#));
        assert!(source.contains(r#""swingPlayback":{"bpm":15.0,"phase":0.3125}"#));
        assert!(source.contains(r#""page":"source""#));

        click(playback, 561.0);
        assert!(state().contains(r#""swingPlayback":null"#));
        click(526.0, 36.0);
        let stopped = state();
        assert!(
            stopped.contains(r#""page":"sabers""#) && stopped.contains(r#""swingPlayback":null"#)
        );
        let mut scene = PreviewScene::default();
        assert_eq!(scriptsaber_preview_scene_v1(handle, &mut scene), Status::Ok);
        assert_eq!((scene.speed_mps, scene.trail_count), (0.0, 0));
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}

#[test]
fn ai_command_and_capture_actions_round_trip_through_the_c_abi() {
    assert_eq!(scriptsaber_app::ActionKind::CapturePreview as u32, 8);
    assert!(
        include_str!("../include/scriptsaber.h").contains("SCRIPTSABER_ACTION_CAPTURE_PREVIEW = 8")
    );
    let mut handle = 0;
    unsafe {
        assert_eq!(scriptsaber_create_v1(1, &mut handle), Status::Ok);
        assert_eq!(
            scriptsaber_set_viewport_v1(handle, 0, 960.0, 600.0, 1.0),
            Status::Ok
        );
        let command = |name: &str, source: &str, output: &mut [u8], count: &mut u32| {
            scriptsaber_studio_command_v1(
                handle,
                name.as_ptr(),
                name.len() as u32,
                source.as_ptr(),
                source.len() as u32,
                output.as_mut_ptr(),
                output.len() as u32,
                count,
            )
        };
        let request = |name: &str, source: &str| -> String {
            let mut count = 0;
            assert_eq!(
                command(name, source, &mut [], &mut count),
                Status::BufferTooSmall
            );
            let mut output = vec![0; count as usize];
            assert_eq!(command(name, source, &mut output, &mut count), Status::Ok);
            output.truncate(count as usize);
            String::from_utf8(output).unwrap()
        };
        let hints = r#"{"exe":"C:\\Apps\\ScriptSaber.exe","pipe":"cli-test"}"#;
        assert!(request("ai-host", hints).contains(r#""configured":true"#));
        let guide = request("ai-guide", "");
        assert!(
            guide.contains(r#"C:\\Apps\\ScriptSaber.exe\" live --pipe cli-test ai write --stdin"#)
        );
        assert!(guide.contains("ScriptSaber v1 DSL reference"));
        assert!(guide.contains("capture [options] --out <path.png>"));

        let source = "blade { let probe = box(12mm, 18mm, 750mm) } grip {} trail {}";
        let mut count = 0;
        assert_eq!(
            command("ai write", source, &mut [], &mut count),
            Status::BufferTooSmall
        );
        assert_eq!(
            session(handle, |app| {
                assert!(
                    std::str::from_utf8(&app.viewer_json()?)
                        .unwrap()
                        .contains(r#""source":null"#)
                );
                Ok(())
            }),
            Status::Ok
        );
        assert!(request("ai write", source).contains(r#""diagnostics":[]"#));
        let get = request("ai get", "");
        assert!(get.contains(source) && get.contains(r#""stepCount":"#));
        assert!(!get.contains(r#""steps":"#));
        assert!(request("ai get --fields steps", "").contains(r#""target":"blade.probe""#));
        let diagnostics = request("ai diagnostics", "");
        assert!(diagnostics.contains(r#""diagnostics":[]"#) && !diagnostics.contains(source));
        assert!(request("ai bounds blade.probe", "").contains(r#""sizeMm":[12.0,18.0,750.0]"#));
        assert_eq!(
            command("ai combo 19", "", &mut [], &mut count),
            Status::BufferTooSmall
        );
        assert!(request("ai get", "").contains(r#""combo":0"#));
        assert!(request("ai combo 19", "").contains(r#""combo":19"#));
        assert_eq!(
            command("ai capture angle 90 step 0", "", &mut [], &mut count),
            Status::BufferTooSmall
        );
        let view = request("ai get", "");
        assert!(view.contains(r#""angleDeg":0.0"#) && !view.contains(r#""stop":0"#));
        let agent = request(
            "ai capture focus blade.probe view top angle 90 step blade.probe",
            "",
        );
        let (_, tail) = agent.split_once(r#""capturePreviewRect":"#).unwrap();
        let (rect, _) = tail.split_once(']').unwrap();
        assert!(agent.contains(r#""angleDeg":90.0"#));
        assert!(agent.contains(r#""pitchDeg":89.0"#));
        assert!(agent.contains(r#""focus":"blade.probe""#));
        assert!(agent.contains(r#""diagnostics":[]"#));

        let mut step = StepInfo::default();
        assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
        for kind in [1, 2] {
            let event = InputEvent {
                kind,
                x: 570.0 / 960.0,
                y: 361.0 / 600.0,
                ..InputEvent::default()
            };
            assert_eq!(
                scriptsaber_push_input_v1(handle, &event, ptr::null(), 0),
                Status::Ok
            );
        }
        assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
        let mut action = ActionInfo::default();
        let mut output = [0; 256];
        assert_eq!(
            scriptsaber_poll_action_v1(
                handle,
                output.as_mut_ptr(),
                output.len() as u32,
                &mut action
            ),
            Status::Ok
        );
        assert_eq!((action.kind, action.byte_count), (4, 0));
        let capture = b"capture";
        assert_eq!(
            scriptsaber_complete_io_v1(
                handle,
                action.id,
                0,
                capture.as_ptr(),
                capture.len() as u32
            ),
            Status::Ok
        );
        assert_eq!(
            scriptsaber_poll_action_v1(
                handle,
                output.as_mut_ptr(),
                output.len() as u32,
                &mut action
            ),
            Status::Ok
        );
        assert_eq!(action.kind, 8);
        let payload = std::str::from_utf8(&output[..action.byte_count as usize]).unwrap();
        assert_eq!(payload, format!(r#"{{"rect":{rect}]}}"#));
        let size = br#"{"width":418,"height":325}"#;
        assert_eq!(
            scriptsaber_complete_io_v1(handle, action.id, 0, size.as_ptr(), size.len() as u32),
            Status::Ok
        );
        assert_eq!(scriptsaber_step_v1(handle, 0.0, &mut step), Status::Ok);
        assert_eq!(step.pending_actions, 0);
        assert_eq!(scriptsaber_destroy_v1(handle), Status::Ok);
    }
}
