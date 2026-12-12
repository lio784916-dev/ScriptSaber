use super::super::*;
use super::support::{camera_distance, click_control, point, preview_point};
use scriptsaber_geometry::trail::project_centered;

#[test]
fn preview_pitch_and_wheel_zoom_update_only_the_active_3d_clip() {
    let mut app = App::new().unwrap();
    app.step(0.0).unwrap();
    let baseline = app.preview_scene();
    let center = preview_point(&app, 0.5, 0.5);
    let down = preview_point(&app, 0.5, 0.75);
    let send = |app: &mut App, input: Input| {
        app.push_input(Pane::Main, input).unwrap();
        app.step(0.0).unwrap()
    };
    let scroll = |app: &mut App, position, delta_y| {
        send(app, Input::Scroll { position, delta_y });
    };
    send(&mut app, Input::Press(center));
    send(&mut app, Input::Move(down));
    assert!((app.axial_drag.camera().pitch - 45.0).abs() < 1e-4);
    let pitched = app.preview_scene();
    assert!(pitched.eye_m[2] > pitched.target_m[2]);
    assert_eq!(pitched.grid_count, baseline.grid_count);
    send(&mut app, Input::Move([down[0], 2.0]));
    assert_eq!(app.axial_drag.camera().pitch, 89.0);
    let top = app.preview_scene();
    send(&mut app, Input::Move([down[0], -2.0]));
    assert_eq!(app.axial_drag.camera().pitch, -89.0);
    for scene in [pitched, top, app.preview_scene()] {
        assert!((camera_distance(scene) - camera_distance(baseline)).abs() < 1e-6);
        assert_eq!(scene.fov_y_radians, 38.0_f32.to_radians());
    }
    send(&mut app, Input::Release([-1.0; 2]));
    click_control(&mut app, UiAction::ResetPreviewView);
    assert_eq!(app.preview_scene(), baseline);

    let rows = app.layout(Pane::Main).slot(SlotId::RowsList);
    let outside = point(app.views[0], rows.left() + 5.0, rows.center_y());
    scroll(&mut app, outside, -120.0);
    assert_eq!(app.axial_drag.camera().zoom, 1.0);
    click_control(&mut app, UiAction::FileMenu);
    scroll(&mut app, center, -120.0);
    assert_eq!(app.axial_drag.camera().zoom, 1.0);
    send(&mut app, Input::Key(Key::Escape));
    scroll(&mut app, center, -120.0);
    assert!((app.axial_drag.camera().zoom - 1.12).abs() < 1e-6);
    assert_eq!(app.preview_scene().fov_y_radians, baseline.fov_y_radians);
    assert!(camera_distance(app.preview_scene()) < camera_distance(baseline));
    assert_eq!(app.preview_scene().grid_count, baseline.grid_count);
    scroll(&mut app, center, -100_000.0);
    assert_eq!(app.axial_drag.camera().zoom, 16.0);
    scroll(&mut app, center, 100_000.0);
    assert_eq!(app.axial_drag.camera().zoom, 0.25);
    app.load_state(b"{}").unwrap();
    assert_eq!(
        app.axial_drag.camera(),
        scriptsaber_preview::PreviewCamera::default()
    );
    assert_eq!(app.preview_scene(), baseline);
    scroll(&mut app, center, -120.0);
    app.sync_catalog(br#"[{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.select_source("other").unwrap();
    assert_eq!(
        app.axial_drag.camera(),
        scriptsaber_preview::PreviewCamera::default()
    );
}

#[test]
fn wheel_converges_on_grip_and_tip_and_increases_perspective() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"depth","name":"Depth"}]"#)
        .unwrap();
    app.select_source("depth").unwrap();
    app.register_catalog_source(
        "depth",
        b"blade { let body = box(200mm, 25mm, 1m).move(z = 500mm) }
grip { let handle = box(50mm, 50mm, 150mm).move(z = -75mm) }
trail {}",
    )
    .unwrap();
    app.step(0.0).unwrap();
    click_control(&mut app, UiAction::CyclePreviewHand);
    let initial = app.preview_scene();
    let clip = Rect(initial.clip_rect);
    let project = |scene: PreviewScene, point| {
        project_centered(&scriptsaber_preview::projection(scene, clip), point).unwrap()
    };
    let vertical_scale = |scene: PreviewScene, x| {
        let [_, y, z] = initial.target_m;
        project(scene, [x, y, z + 0.01])[1] - project(scene, [x, y, z - 0.01])[1]
    };
    let initial_ratio = vertical_scale(initial, -0.1) / vertical_scale(initial, 0.1);
    for v in [0.13, 0.87] {
        let position = preview_point(&app, 0.5, v);
        let scroll = |app: &mut App, delta_y| {
            app.push_input(Pane::Main, Input::Scroll { position, delta_y })
                .unwrap();
            app.step(0.0).unwrap();
        };
        let [x, y, z] = initial.target_m;
        let dz = (1.0 - v * 2.0) * camera_distance(initial) * (initial.fov_y_radians * 0.5).tan();
        let aimed = [x, y, z + dz];
        let before = project(initial, aimed);
        scroll(&mut app, -720.0);
        let closer = app.preview_scene();
        let after = project(closer, aimed);
        assert!((after[0] - before[0]).abs() < 0.02 && (after[1] - before[1]).abs() < 0.02);
        assert_eq!(closer.target_m[..2], initial.target_m[..2]);
        assert!((closer.target_m[2] - z) * dz > 0.0);
        assert_eq!(closer.fov_y_radians, initial.fov_y_radians);
        assert!(vertical_scale(closer, -0.1) / vertical_scale(closer, 0.1) > initial_ratio);
        assert_eq!(
            app.projected_grid.unwrap().labels.iter().flatten().count(),
            1
        );

        let zoom = app.axial_drag.camera().zoom;
        scroll(&mut app, 360.0);
        let fraction = (app.axial_drag.camera().zoom - 1.0) / (zoom - 1.0);
        let expected = z + (closer.target_m[2] - z) * fraction;
        assert!((app.preview_scene().target_m[2] - expected).abs() < 1e-6);
        scroll(&mut app, 720.0);
        assert_eq!(app.preview_scene().target_m, initial.target_m);
        click_control(&mut app, UiAction::ResetPreviewView);
        assert_eq!(app.preview_scene().hand, HandSelection::Right as u32);
        assert_eq!(app.preview_scene(), initial);
    }
}

#[test]
fn vr_zoom_axis_uses_the_latest_main_sample_and_stays_in_range() {
    for host in [
        HostKind::Vr,
        HostKind::VrSolo,
        HostKind::Desktop,
        HostKind::Web,
    ] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.step(0.0).unwrap();
        let sample = |axis| Input::ZoomAxis {
            position: [0.5; 2],
            axis,
        };
        let send = |app: &mut App, pane, input, dt| {
            app.push_input(pane, input).unwrap();
            app.step(dt).unwrap()
        };
        if host == HostKind::Vr {
            for pane in [Pane::Left, Pane::Right] {
                send(&mut app, pane, sample(1.0), 1.0);
            }
        }
        for axis in [-0.2, 0.1, 0.2] {
            send(&mut app, Pane::Main, sample(axis), 1.0);
            assert_eq!(app.axial_drag.camera().zoom, 1.0);
        }
        app.push_input(Pane::Main, sample(1.0)).unwrap();
        send(&mut app, Pane::Main, Input::FocusLost, 1.0);
        assert_eq!(app.axial_drag.camera().zoom, 1.0);
        if !uses_world_preview(host) {
            send(&mut app, Pane::Main, sample(1.0), 1.0);
            assert_eq!(app.axial_drag.camera().zoom, 1.0);
            continue;
        }
        let fit = app.preview_scene();
        let middle = preview_point(&app, 0.5, 0.5);
        let upper = preview_point(&app, 0.5, 0.2);
        send(&mut app, Pane::Main, Input::Press(middle), 0.0);
        send(&mut app, Pane::Main, Input::Move(upper), 0.0);
        send(&mut app, Pane::Main, Input::Release(upper), 0.0);
        assert_eq!(app.axial_drag.camera().pitch, 0.0);
        assert_eq!(app.preview_scene(), fit);
        send(&mut app, Pane::Main, sample(1.0), 0.5);
        let zoom = app.axial_drag.camera().zoom;
        assert!((zoom - 2.0_f32.powf(0.6)).abs() < 1e-6);
        assert!(app.preview_scene().model_scale > fit.model_scale);
        assert_eq!(app.preview_scene().grid_count, fit.grid_count);
        app.step(1.0).unwrap();
        assert_eq!(app.axial_drag.camera().zoom, zoom);
        send(&mut app, Pane::Main, sample(-1.0), 0.25);
        assert!(app.axial_drag.camera().zoom < zoom);
        send(&mut app, Pane::Main, sample(1.0), 60.0);
        assert_eq!(app.axial_drag.camera().zoom, 4.0);
        assert_eq!(
            app.preview_scene().model_scale,
            fit.model_scale * fit.model_zoom_max
        );
        send(&mut app, Pane::Main, sample(-1.0), 60.0);
        assert_eq!(app.axial_drag.camera().zoom, 0.5);
        assert_eq!(
            app.preview_scene().model_scale,
            fit.model_scale * fit.model_zoom_min
        );
        click_control(&mut app, UiAction::ResetPreviewView);
        assert_eq!(app.preview_scene(), fit);
    }
}

#[test]
fn rotation_axis_is_analog_and_only_applies_for_the_current_panel_sample() {
    let mut app = App::new().unwrap();
    app.set_host(HostKind::Vr);
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 960.0,
            height: 600.0,
            dpi_scale: 1.0,
        },
    )
    .unwrap();
    app.step(0.0).unwrap();
    let inside = |axis| Input::RotationAxis {
        position: [0.1, 0.1],
        axis,
    };
    let outside = || Input::RotationAxis {
        position: [1.0, 0.1],
        axis: 1.0,
    };

    for studio in [false, true] {
        if studio {
            app.set_page(Page::Source);
            app.step(0.0).unwrap();
        }
        for pane in [Pane::Left, Pane::Right] {
            app.push_input(pane, inside(1.0)).unwrap();
            assert_eq!(app.step(1.0).unwrap().flags, 0);
        }
        assert_eq!(app.preview_scene().studio != 0, studio);
        let index = app
            .preview_mesh(0)
            .unwrap()
            .vertices
            .iter()
            .position(|vertex| vertex.normal[0].hypot(vertex.normal[1]) > 0.5)
            .unwrap();
        let normal = |app: &App| app.preview_mesh(0).unwrap().vertices[index].normal;
        let rest = normal(&app);

        for inputs in [
            vec![inside(-0.2)],
            vec![inside(1.0), outside()],
            vec![inside(1.0), Input::FocusLost],
        ] {
            for input in inputs {
                app.push_input(Pane::Main, input).unwrap();
            }
            assert!(app.step(1.0).unwrap().flags & 2 == 0);
            assert_eq!(normal(&app), rest);
        }
        app.push_input(Pane::Main, inside(1.0)).unwrap();
        assert!(app.step(0.0).unwrap().flags & 2 == 0);

        for _ in 0..2 {
            app.push_input(Pane::Main, inside(0.6)).unwrap();
        }
        let step = app.step(1.0).unwrap();
        assert!(step.flags == 2);
        let [x, y, z] = normal(&app);
        assert!((x + rest[1]).abs() < 1e-6 && (y - rest[0]).abs() < 1e-6 && z == rest[2]);
        assert!(app.step(1.0).unwrap().flags & 2 == 0);
        assert_eq!(normal(&app), [x, y, z]);
        app.push_input(Pane::Main, inside(-1.0)).unwrap();
        app.step(0.5).unwrap();
        for (actual, expected) in normal(&app).into_iter().zip(rest) {
            assert!((actual - expected).abs() < 1e-6);
        }
    }
}
