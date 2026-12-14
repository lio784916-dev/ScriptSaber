#[path = "../../lang/tests/support/allocations.rs"]
mod allocations;
mod frame_sampling;
mod host_actions;

use super::{
    viewer::{scriptsaber_register_adjusted_source_v1, scriptsaber_viewer_state_v1},
    *,
};

#[test]
fn native_exports_match_abi() {
    use crate::viewer::*;
    use std::collections::BTreeSet;

    // The reverse check catches new exports omitted from the ABI list.
    let mut actual = BTreeSet::new();
    for source in [include_str!("lib.rs"), include_str!("viewer.rs")] {
        for (attribute, declaration) in source.lines().zip(source.lines().skip(1)) {
            if attribute.trim() != "#[unsafe(no_mangle)]" {
                continue;
            }
            let (prefix, declaration) = declaration.split_once("extern \"C\" fn ").unwrap();
            let (name, _) = declaration.split_once('(').unwrap();
            let safety = if prefix.ends_with("unsafe ") {
                "unsafe"
            } else {
                ""
            };
            assert!(actual.insert((name, safety)));
        }
    }

    // Rust type-checks each implementation against its ABI function pointer type.
    macro_rules! check_signatures {
        ($(
            [$($safety:tt)?] fn $function:ident => $managed:ident $([$import_only:ident])? (
                $($arg:ident : $ty:ty $(=> $managed_ty:literal)?,)*
            ) -> $result:ty;
        )*) => {
            $(let _: $($safety)? extern "C" fn($($ty),*) -> $result = $function;)*
            let expected = BTreeSet::from([$((stringify!($function), stringify!($($safety)?))),*]);
            assert_eq!(actual, expected);
        };
    }
    scriptsaber_abi::abi_functions!(check_signatures);
}

#[test]
#[cfg(panic = "unwind")]
fn panic_discards_only_the_faulting_session() {
    let (mut fault, mut other) = (0, 0);
    unsafe {
        assert_eq!(scriptsaber_create_v1(HOST_DESKTOP, &mut fault), Status::Ok);
        assert_eq!(scriptsaber_create_v1(HOST_VR, &mut other), Status::Ok);
    }
    assert_eq!(
        session(fault, |_| Err(Status::InvalidArgument)),
        Status::InvalidArgument
    );
    assert_eq!(
        session(fault, |_| panic!("session isolation test")),
        Status::InternalError
    );
    let step = |handle| unsafe { scriptsaber_step_v1(handle, 0.0, &mut StepInfo::default()) };
    assert_eq!(step(fault), Status::InvalidState);
    assert_eq!(scriptsaber_destroy_v1(fault), Status::InvalidState);
    assert_eq!(step(other), Status::Ok);
    assert_eq!(scriptsaber_destroy_v1(other), Status::Ok);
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
        let mut saber = SaberInfo::default();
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
        let targets: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tools/TestHarness/fixtures/workspace-targets.json"
        ))
        .unwrap();
        let offset = |row: &str, name: &str| targets[row][name].as_f64().unwrap() as f32;
        let tab = |name| click(right + (960.0 - right) * offset("tabs", name), 36.0);
        let swing = |name| click(left + (right - left) * offset("swing", name), 561.0);
        tab("adjustments");
        assert!(state().contains(r#""page":"adjustments""#));
        swing("faster");
        assert!(state().contains(r#""swingPlayback":{"bpm":15.0,"phase":0.25}"#));
        step(0.25);
        assert!(state().contains(r#""swingPlayback":{"bpm":15.0,"phase":0.3125}"#));

        tab("source");
        let source = state();
        assert!(source.contains(r#""source":{"#));
        assert!(source.contains(r#""swingPlayback":{"bpm":15.0,"phase":0.3125}"#));
        assert!(source.contains(r#""page":"source""#));

        swing("play");
        assert!(state().contains(r#""swingPlayback":null"#));
        tab("sabers");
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
