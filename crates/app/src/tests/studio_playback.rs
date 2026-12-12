use super::super::*;
use super::studio_support::{
    complete, hit, input, open_source, right_pose, session, workspace_hit,
};
use scriptsaber_ui::Viewport;
use scriptsaber_views::StudioAction;
use scriptsaber_views::{Page as WorkspacePage, UiAction as WorkspaceAction};
use serde_json::Value;
use serde_json::json;

#[test]
fn capture_camera_stays_live_through_manual_input_and_reset() {
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command: &str, source: &str| {
        let mut result = Value::Null;
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            result = reply["result"].clone();
            true
        });
        result
    };
    run(
        &mut app,
        "open",
        include_str!("../../../lang/tests/fixtures/blade-and-grip.scriptsaber"),
    );
    let capture = run(
        &mut app,
        "ai capture view iso focus grip.body zoom 2 hand left isolate",
        "",
    );
    let captured = app.preview_scene();
    assert_eq!(captured.mesh_count, 1);
    assert_eq!(captured.grid_count, 0);
    assert!((captured.fit_center_m[1] - 0.12).abs() < 1e-6);
    assert_eq!(capture["hand"], "left");
    assert_eq!(
        run(&mut app, "ai get --fields hand", ""),
        json!({"hand": "left"})
    );
    let fields = "ai get --fields angleDeg,pitchDeg,zoom,focus";
    assert_eq!(
        run(&mut app, fields, ""),
        json!({"angleDeg": 35.0, "pitchDeg": 30.0, "zoom": 2.0, "focus": "grip.body"})
    );
    assert_eq!(capture["zoom"], 2.0);

    let a = crate::tests::support::preview_point(&app, 0.25, 0.25);
    let b = crate::tests::support::preview_point(&app, 0.50, 0.50);
    input(
        &mut app,
        [
            Input::Press(a),
            Input::Move(b),
            Input::Release(b),
            Input::Scroll {
                position: b,
                delta_y: -120.0,
            },
        ],
    );
    let changed = run(&mut app, fields, "");
    assert!((changed["angleDeg"].as_f64().unwrap() - 125.0).abs() < 1e-4);
    assert!((changed["pitchDeg"].as_f64().unwrap() - 75.0).abs() < 1e-4);
    assert!((changed["zoom"].as_f64().unwrap() - 2.24).abs() < 1e-6);
    assert_eq!(changed["focus"], "grip.body");
    let live = app.preview_scene();
    assert_ne!(live.eye_m, captured.eye_m);
    assert_eq!(live.fov_y_radians, captured.fov_y_radians);
    assert_eq!(live.mesh_count, 1);

    workspace_hit(&mut app, UiAction::ResetPreviewView);
    assert_eq!(
        run(&mut app, fields, ""),
        json!({"angleDeg": 0.0, "pitchDeg": 0.0, "zoom": 1.0, "focus": "all"})
    );
    assert!(!app.studio.as_ref().unwrap().has_capture_for_test());
    let reset = app.preview_scene();
    assert_eq!(reset.mesh_count, 2);
    assert_ne!(reset.grid_count, 0);
    assert_eq!(reset.hand, scriptsaber_preview::HandSelection::Left as u32);
    assert_eq!(reset.eye_m[2], reset.target_m[2]);
}

#[test]
fn swing_controls_play_from_upright_and_stop_the_preview() {
    use scriptsaber_views::TempoChange::{Faster, Slower};
    let mut app = App::new().unwrap();
    open_source(&mut app);
    assert_eq!(right_pose(&app), (0.0, 0.0));

    let tempo = |app: &App| session(app).view_settings().swing.json();
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    assert_eq!(tempo(&app), serde_json::json!({"bpm": 15.0, "phase": 0.25}));
    app.step(0.25).unwrap();
    let moving = right_pose(&app);
    assert!(moving.0.abs() > 1.0 && moving.1 > 0.0);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    assert_eq!(tempo(&app)["bpm"], 30.0);
    assert_eq!(right_pose(&app), (moving.0, moving.1 * 2.0));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    workspace_hit(&mut app, WorkspaceAction::SwingPlayback);
    assert!(tempo(&app).is_null());
    assert_eq!(app.settings.swing_bpm, 30.0);
    workspace_hit(&mut app, WorkspaceAction::SwingPlayback);
    assert_eq!(tempo(&app), serde_json::json!({"bpm": 30.0, "phase": 0.25}));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    assert!(tempo(&app).is_null());
    assert_eq!(right_pose(&app), (0.0, 0.0));
    assert_eq!(app.preview_scene().trail_count, 0);
}

#[test]
fn studio_fits_both_hands_and_rotates_in_saber_space_during_playback() {
    use crate::tests::support::{assert_preview_fits, framing, preview_point};
    use scriptsaber_authoring::Rotation;
    use scriptsaber_views::TempoChange::{Faster, Slower};
    const SOURCE: &str = "blade { let body = box(40mm, 20mm, 1000mm).move(z = 500mm) }\ngrip {}\ntrail { let ribbon = plane(bottom = 0mm, top = 1.2m, duration = 150ms) }";
    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SOURCE.into())],
    );
    hit(&mut app, StudioAction::StepEnd);
    let right = |app: &App| app.preview_mesh(1).unwrap().vertices[0].position;
    let rest = right(&app);
    let still_fit = framing(&app);
    assert_eq!(app.preview_scene().mesh_count, 2);
    assert_preview_fits(&app);

    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    app.step(0.6).unwrap();
    assert_eq!(app.preview_scene().trail_count, 2);
    let fit = framing(&app);
    assert_ne!(fit, still_fit);
    let before = right(&app);
    let trails = |app: &App| {
        (0..2)
            .map(|i| app.preview_trail(i).unwrap().vertices.clone())
            .collect::<Vec<_>>()
    };
    let ribbon = trails(&app);
    let start = preview_point(&app, 0.3, 0.5);
    let end = preview_point(&app, 0.55, 0.5);
    let outside = preview_point(&app, 0.3, -0.01);
    input(
        &mut app,
        [
            Input::Press(outside),
            Input::Move(start),
            Input::Release(end),
        ],
    );
    assert_eq!(right(&app), before);
    input(
        &mut app,
        [Input::Press(start), Input::Move(end), Input::Release(end)],
    );
    let hand = &session(&app).render_scene().hands[1];
    let [x, y, z] = hand.meshes[0].mesh.positions_m[0].map(f64::from);
    let rotated = Rotation::new(hand.pose.rotation_deg).apply([-y, x, z]);
    for (axis, actual) in right(&app).into_iter().enumerate() {
        assert!((f64::from(actual) - rotated[axis] - hand.pose.position_m[axis]).abs() < 1e-6);
    }
    assert_eq!(trails(&app), ribbon);
    for hand in &session(&app).render_scene().hands {
        let tip = Rotation::new(hand.pose.rotation_deg).apply([0.0, 0.0, 1.2]);
        let trail_tip = hand.trails[0].vertices.last().unwrap().position_m;
        for axis in 0..3 {
            assert!((trail_tip[axis] - hand.pose.position_m[axis] - tip[axis]).abs() < 1e-6);
        }
    }
    for dt in [0.0, 0.4, 2.0] {
        app.step(dt).unwrap();
        assert_eq!(framing(&app), fit);
        assert_preview_fits(&app);
    }

    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    assert_eq!(framing(&app), still_fit);
    assert_ne!(right(&app), rest);
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 1280.0,
            height: 720.0,
            ..Viewport::default()
        },
    )
    .unwrap();
    app.step(0.0).unwrap();
    assert_ne!(framing(&app), still_fit);
    assert_preview_fits(&app);
    let rotation = app.axial_drag.rotation(session(&app).view_settings().right);
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    assert_preview_fits(&app);
    open_source(&mut app);
    assert_eq!(
        app.axial_drag
            .rotation(session(&app).view_settings().right)
            .apply([1.0, 0.0, 0.0]),
        rotation.apply([1.0, 0.0, 0.0])
    );
}
