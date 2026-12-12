use super::super::*;
use super::support::camera_distance;

#[test]
fn ai_camera_fits_the_right_hand_target_and_handles_pole_views() {
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command: &str, source: &str| {
        let mut reply = serde_json::Value::Null;
        app.studio_command(command, source, |value| {
            reply = value;
            true
        });
        assert_eq!(reply["ok"], true, "{reply}");
        reply["result"].take()
    };
    run(
        &mut app,
        "ai write",
        include_str!("../../../lang/tests/fixtures/blade-and-grip.scriptsaber"),
    );
    run(&mut app, "ai capture focus all", "");
    let all = app.preview_scene();
    assert_eq!(all.mesh_count, 4);
    assert_ne!(all.grid_count, 0);
    assert!(all.eye_m[0] < 0.0);
    run(&mut app, "ai capture focus blade", "");
    let blade = app.preview_scene();
    assert_eq!(blade.mesh_count, 2);
    assert!((blade.fit_center_m[2] - 0.35).abs() < 1e-6);
    assert_eq!(blade.grid_count, 0);
    let grip = run(&mut app, "ai capture focus grip", "");
    assert_eq!(grip["focus"], "grip");
    let grip = app.preview_scene();
    assert!((grip.fit_center_m[2] + 0.075).abs() < 1e-6);
    assert!((grip.fit_center_m[1] + 0.12).abs() < 1e-6);
    assert!(camera_distance(grip) < camera_distance(blade));
    run(&mut app, "ai capture focus grip.body zoom 2", "");
    let zoomed = app.preview_scene();
    assert_eq!(zoomed.fit_center_m, grip.fit_center_m);
    assert_eq!(zoomed.fov_y_radians, grip.fov_y_radians);
    assert!((camera_distance(zoomed) * 2.0 - camera_distance(grip)).abs() < 1e-6);

    for (preset, sign) in [("top", 1.0_f32), ("bottom", -1.0)] {
        let result = run(&mut app, &format!("ai capture view {preset}"), "");
        assert_eq!(result["pitchDeg"], 89.0 * sign);
        let scene = app.preview_scene();
        assert!(scene.eye_m.into_iter().chain(scene.up).all(f32::is_finite));
        let back_x = scene.eye_m[0] - scene.target_m[0];
        let back_z = scene.eye_m[2] - scene.target_m[2];
        assert!(back_x < 0.0 && back_z * sign > -45.0 * back_x);
        assert!((scene.up[0] - sign * 89.0_f32.to_radians().sin()).abs() < 1e-6);
        assert_ne!(scene.grid_count, 0);
    }
    let side = run(&mut app, "ai capture view side", "");
    assert_eq!(side["angleDeg"], 90.0);
    assert_eq!(side["pitchDeg"], 0.0);
    let iso = run(&mut app, "ai capture view iso", "");
    assert_eq!(iso["angleDeg"], 35.0);
    assert_eq!(iso["pitchDeg"], 30.0);
    let explicit = run(&mut app, "ai capture angle 10 view iso pitch -25", "");
    assert_eq!(explicit["angleDeg"], 10.0);
    assert_eq!(explicit["pitchDeg"], -25.0);
    for invalid in [
        "zoom 0",
        "zoom inf",
        "pitch 91",
        "pitch NaN",
        "focus grip.missing",
    ] {
        app.studio_command(&format!("ai capture {invalid}"), "", |reply| {
            assert_eq!(reply["ok"], false, "{invalid}: {reply}");
            true
        });
    }
    run(&mut app, "ai capture", "");
    assert_eq!(app.preview_scene(), all);
}

#[test]
fn ai_focus_keeps_camera_distance_when_surrounding_geometry_changes_clip_planes() {
    let source = "blade { let body = box(20mm, 20mm, 1m).move(z = 500mm) }
        grip { let body = box(40mm, 40mm, 200mm).move(z = -100mm) } trail {}";
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command, source| {
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            true
        });
    };
    run(&mut app, "ai write", source);
    run(&mut app, "ai capture focus grip pitch -60 isolate", "");
    let isolated = app.preview_scene();
    run(&mut app, "ai capture focus grip pitch -60", "");
    let full = app.preview_scene();
    assert_eq!(full.mesh_count, 2);
    assert_eq!(full.eye_m, isolated.eye_m);
    assert_eq!(full.target_m, isolated.target_m);
    assert_eq!(full.fov_y_radians, isolated.fov_y_radians);
    assert!(full.far_m > isolated.far_m);
    assert!(full.near_m >= 0.001);
}
