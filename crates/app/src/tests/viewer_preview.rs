use super::super::*;
use super::support::{
    PRISM, WORKSPACE_SIZES, action, assert_preview_fits, click, click_control, complete_action,
    framing, has_glyph, preview_point, viewer,
};
use scriptsaber_model::{FrameHand, FrameNotification};
use scriptsaber_ui::theme::THEME;
use scriptsaber_views::TempoChange;

#[test]
fn extreme_viewports_keep_meshes_and_scene_finite() {
    for host in [
        HostKind::Desktop,
        HostKind::Web,
        HostKind::Vr,
        HostKind::VrSolo,
    ] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        for (width, height) in [(200.0, 120.0), (120.0, 200.0), (1.0, 1.0)] {
            for pane in Pane::ALL
                .into_iter()
                .filter(|&pane| pane == Pane::Main || host == HostKind::Vr)
            {
                app.set_viewport(
                    pane,
                    Viewport {
                        width,
                        height,
                        ..Viewport::default()
                    },
                )
                .unwrap();
            }
            for page in Page::ALL {
                app.set_page(page);
                app.step(0.0).unwrap();
                for pane in Pane::ALL.into_iter().filter(|&pane| app.has_pane(pane)) {
                    let ui = app.ui_mesh(pane).unwrap();
                    assert!(
                        ui.vertices
                            .iter()
                            .all(|vertex| vertex.pos.iter().all(|v| v.is_finite()))
                    );
                    for batch in &ui.batches {
                        let [x0, y0, x1, y1] = batch.clip_rect;
                        assert!((0.0..=x1).contains(&x0) && x1 <= width);
                        assert!((0.0..=y1).contains(&y0) && y1 <= height);
                    }
                }
                let scene = app.preview_scene();
                let [x0, y0, x1, y1] = scene.clip_rect;
                assert!(x1 >= x0 && y1 >= y0);
                assert!(
                    scene
                        .eye_m
                        .into_iter()
                        .chain(scene.fit_center_m)
                        .chain(scene.clip_rect)
                        .all(f32::is_finite)
                );
            }
        }
    }
}

#[test]
fn swing_remembers_tempo_after_stop_and_state_reload() {
    use UiAction::{SwingPlayback, Tempo};
    use scriptsaber_views::TempoChange::{Faster, Slower};

    let mut app = App::new().unwrap();
    click_control(&mut app, SwingPlayback);
    assert_eq!(
        app.swing.json(),
        serde_json::json!({"bpm": 15.0, "phase": 0.25})
    );
    assert!(app.next_action().is_none());
    click_control(&mut app, Tempo(Faster));
    let (id, saved) = action(&mut app, ActionKind::SaveState);
    app.complete_io(id, IoResult::Success, b"").unwrap();
    assert_eq!(viewer(&app)["settings"]["swing_bpm"], 30.0);
    app.step(0.5).unwrap();
    assert_ne!(app.swing.json()["phase"], 0.25);
    click_control(&mut app, SwingPlayback);
    assert_eq!(app.swing, Swing::Stopped);
    let tempo = app.layout(Pane::Main).slot(SlotId::TempoLabel);
    assert!(has_glyph(&mut app, tempo, '3', THEME.text.small));
    click_control(&mut app, Tempo(Slower));
    assert_eq!(app.swing, Swing::Stopped);
    assert_eq!(app.settings.swing_bpm, 30.0);
    click_control(&mut app, SwingPlayback);
    assert_eq!(
        app.swing.json(),
        serde_json::json!({"bpm": 30.0, "phase": 0.25})
    );
    assert!(app.next_action().is_none());

    let mut restored = App::new().unwrap();
    restored.load_state(&saved).unwrap();
    assert_eq!(restored.swing, Swing::Stopped);
    click_control(&mut restored, SwingPlayback);
    assert_eq!(restored.swing.json(), app.swing.json());

    click_control(&mut app, Tempo(Slower));
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["swing_bpm"],
        15.0
    );
    click_control(&mut app, Tempo(Slower));
    assert_eq!(app.swing, Swing::Stopped);
    click_control(&mut app, SwingPlayback);
    assert_eq!(app.swing.bpm(), Some(15.0));
    assert!(app.next_action().is_none());

    click_control(&mut restored, SwingPlayback);
    click_control(&mut restored, Tempo(Faster));
    assert_eq!(restored.swing.bpm(), Some(15.0));
    assert_eq!(
        complete_action(&mut restored, ActionKind::SaveState)["swing_bpm"],
        15.0
    );
}

#[test]
fn viewer_swing_uses_both_hands_and_keeps_gameplay_history_separate() {
    use scriptsaber_views::TempoChange::{Faster, Slower};
    let body = br#"
blade {
    let body = box(35mm, 24mm, 600mm).move(z = 300mm).onFrame {
        self.color(if events.combo > 0 { #FF0000 } else {
            if saber.speed > (1m / 1s) { #FFFFFF } else { #223344 }
        })
    }
}
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 400mm, color = context.playerColor) }
adjust { length = 1.5 }
"#;
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"body","name":"Body"}]"#)
        .unwrap();
    app.select_source("body").unwrap();
    app.register_catalog_source("body", body).unwrap();
    app.set_preview_player_colors([125, 20, 30], [5, 105, 205]);
    let right = FrameHand::Right;
    let active = app
        .saber_mesh(crate::ContentKind::Active, right, 0)
        .unwrap()
        .vertices
        .clone();
    let geometry = |app: &App| app.preview_mesh(1).unwrap().vertices.clone();
    let color = |app: &App| app.preview_mesh(1).unwrap().info.color;
    click_control(&mut app, UiAction::Page(Page::Adjustments));
    app.notify(1.0, FrameNotification::Combo(10)).unwrap();
    app.step(0.0).unwrap();
    let rest = geometry(&app);
    assert_eq!(app.preview_scene().mesh_count, 2);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_eq!(app.preview_scene().trail_count, 0);
    assert_eq!(color(&app), 0xff443322);

    click_control(&mut app, UiAction::Tempo(Faster));
    let speed = app.preview_scene().speed_mps;
    let expected = 0.9 * 60_f32.to_radians() * std::f32::consts::TAU / 4.0;
    assert!((speed - expected).abs() < 1e-5);
    assert_eq!(color(&app), 0xffff_ffff);
    assert_eq!(app.preview_scene().trail_count, 2);
    let mut trail_colors: Vec<_> = (0..2)
        .map(|i| app.preview_trail(i).unwrap().vertices[0].color & 0xffffff)
        .collect();
    trail_colors.sort_unstable();
    assert_eq!(trail_colors, [0x1e147d, 0xcd6905]);
    app.step(1.0).unwrap();
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_ne!(geometry(&app), rest);
    assert_eq!(
        app.saber_mesh(crate::ContentKind::Active, right, 0)
            .unwrap()
            .vertices,
        active
    );
    assert_eq!(
        app.trail_pose_count(crate::ContentKind::Active, right, 0),
        Some(0)
    );
    assert_eq!(app.song_time(), 1.0);
    let paint = app
        .evaluate(crate::ContentKind::Active, right, 1.0, 0.0, usize::MAX)
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(paint.paint.stops[0].color, 0xff0000ff);

    app.step(0.125).unwrap();
    click_control(&mut app, UiAction::Tempo(Slower));
    assert_eq!(app.swing, Swing::Stopped);
    assert_eq!(geometry(&app), rest);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    assert_eq!(app.preview_scene().trail_count, 0);
    assert_eq!(color(&app), 0xff443322);
    assert!(app.step(1.0).unwrap().flags & 2 == 0);

    app.adjust_widget(&Widget::TrailVisible, None);
    click_control(&mut app, UiAction::Tempo(Faster));
    app.step(0.05).unwrap();
    assert_ne!(geometry(&app), rest);
    assert_eq!(app.preview_scene().trail_count, 0);
}

#[test]
fn viewer_grid_matches_the_camera_and_stays_fixed_during_swing_and_drag() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.sync_catalog(br#"[{"id":"short","name":"Short"}]"#)
            .unwrap();
        app.select_source("short").unwrap();
        app.register_catalog_source(
            "short",
            b"blade { let body = box(25mm, 15mm, 700mm).move(z = 350mm) }
grip { let handle = box(20mm, 20mm, 100mm).move(z = -50mm) }
trail {}",
        )
        .unwrap();
        app.step(0.0).unwrap();
        let scene = app.preview_scene();
        let clip = Rect(scene.clip_rect);
        let lines = app.preview_grid().to_owned();
        assert_eq!(lines.len(), 2 + 7 + 9);
        let marks: Vec<_> = lines.iter().filter(|line| line.mark != 0).collect();
        let pixels_per_metre =
            clip.height() / (2.0 * -scene.eye_m[0] * (scene.fov_y_radians * 0.5).tan());
        let labels = app.projected_grid.unwrap().labels;
        for ((line, z), label) in marks.into_iter().zip([0.0, 1.0]).zip(labels) {
            assert_eq!(line.start_m, [0.0, 0.3, z]);
            assert_eq!(line.end_m, [0.0, -0.3, z]);
            let [x, y] = label.unwrap();
            let expected_x = clip.left()
                + clip.width() * 0.5
                + (scene.target_m[1] - line.end_m[1]) * pixels_per_metre;
            let expected_y = clip.center_y() + (scene.target_m[2] - z) * pixels_per_metre;
            assert!((x - expected_x).abs() < 0.01 && (y - expected_y).abs() < 0.01);
        }
        for (index, line) in lines[2..9].iter().enumerate() {
            let y = (index as f32 - 3.0) / 10.0;
            assert_eq!((line.start_m, line.end_m), ([0.0, y, 0.0], [0.0, y, 1.0]));
        }

        let rest = app.preview_mesh(0).unwrap().vertices[0];
        click_control(&mut app, UiAction::SwingPlayback);
        let phased = app.step(0.75).unwrap();
        assert_eq!(phased.flags & Pane::Main.flag(), 0);
        let swung = app.preview_mesh(0).unwrap().vertices[0];
        assert_ne!(swung, rest);
        assert_eq!(app.preview_grid(), lines);
        let from = preview_point(&app, 0.25, 0.5);
        let to = preview_point(&app, 0.5, 0.5);
        app.push_input(Pane::Main, Input::Press(from)).unwrap();
        app.push_input(Pane::Main, Input::Release(to)).unwrap();
        app.step(0.0).unwrap();
        assert_ne!(app.preview_mesh(0).unwrap().vertices[0], swung);
        assert_eq!(app.preview_grid(), lines);
        assert_eq!(app.projected_grid.unwrap().labels, labels);
    }
}

#[test]
fn world_preview_fit_reserves_trail_space_when_swing_is_stopped() {
    for host in [HostKind::Vr, HostKind::VrSolo] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.sync_catalog(br#"[{"id":"fit","name":"Fit"}]"#).unwrap();
        app.select_source("fit").unwrap();
        app.register_catalog_source(
            "fit",
            b"blade { let body = box(25mm, 15mm, 700mm).move(z = 350mm) }
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 1.5m, duration = 150ms) }",
        )
        .unwrap_or_else(|error| panic!("{error:?}: {}", app.status));
        app.step(0.0).unwrap();
        let rest = framing(&app);
        let scene = app.preview_scene();
        let height = 2.0 * scene.fit_half_size_m[2];
        assert!(height > 1.5);
        assert!((scene.model_scale * height - 0.5).abs() < 1e-6);
        assert_eq!(app.preview_scene().grid_count, 18);
        assert_eq!(app.preview_scene().trail_count, 0);

        click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
        app.step(0.75).unwrap();
        assert_eq!(app.preview_scene().grid_count, 18);
        assert_eq!(app.preview_scene().trail_count, 2);
        assert_eq!(framing(&app), rest);
        assert_preview_fits(&app);

        click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
        assert_eq!(app.preview_scene().trail_count, 0);
        assert_eq!(framing(&app), rest);
    }
}

#[test]
fn viewer_fits_adjusted_bodies_and_visible_trails_in_different_viewports() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"fit","name":"Fit"}]"#).unwrap();
    app.select_source("fit").unwrap();
    for (length, grip) in [(1300, 24), (240, 200)] {
        let source = format!(
            "blade {{ let body = box(25mm, 15mm, {length}mm).move(z = {}mm) }}
grip {{ let hilt = box({grip}mm, 20mm, 100mm).move(z = -50mm) }}
trail {{
let ribbon = plane(bottom = 0mm, top = 1.5m, duration = 150ms)
let edge = line(z = 1.6m, width = 60mm, duration = 150ms)
}}",
            length / 2
        );
        app.register_catalog_source("fit", source.as_bytes())
            .unwrap();
        let with_trails = matches!(length, 1300);
        if !with_trails {
            app.adjust_widget(&Widget::TrailVisible, None);
        }
        app.swing = Swing::Stopped;
        let mut previous = None;
        for (width, height) in WORKSPACE_SIZES {
            app.set_viewport(
                Pane::Main,
                Viewport {
                    width,
                    height,
                    ..Viewport::default()
                },
            )
            .unwrap();
            app.step(0.0).unwrap();
            assert_preview_fits(&app);
            let rest = framing(&app);
            let clip = app.preview_scene().clip_rect;
            if let Some(previous_clip) = previous {
                assert_ne!(clip, previous_clip);
            }
            previous = Some(clip);

            click_control(&mut app, UiAction::Page(Page::Adjustments));
            click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
            assert_eq!(
                app.preview_scene().trail_count,
                if with_trails { 4 } else { 0 }
            );
            let playing = framing(&app);
            assert_eq!(rest == playing, !with_trails);
            let start = preview_point(&app, 0.2, 0.5);
            let end = preview_point(&app, 0.45, 0.5);
            app.push_input(Pane::Main, Input::Press(start)).unwrap();
            app.push_input(Pane::Main, Input::Release(end)).unwrap();
            for dt in [0.0, 0.5, 0.5, 2.0] {
                app.step(dt).unwrap();
                assert_eq!(framing(&app), playing);
                assert_preview_fits(&app);
            }
            click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
            assert_eq!(framing(&app), rest);
        }
    }
}

#[test]
fn viewer_drag_captures_the_preview_and_reset_and_selection_clear_the_rotation() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"prism","name":"Prism"},{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.register_catalog_source("prism", PRISM).unwrap();
    app.load_state(br#"{"selected":"prism","events":[true,true,true,true,false]}"#)
        .unwrap();
    let vertex = |app: &App| app.preview_mesh(0).unwrap().vertices[0].position;
    let rest = vertex(&app);
    let framing = app.preview_scene();
    let a = preview_point(&app, 0.125, 0.5);
    let b = preview_point(&app, 0.375, 0.5);
    let out = preview_point(&app, 0.125, 1.1);
    let send = |app: &mut App, inputs: &[fn([f32; 2]) -> Input], points: &[[f32; 2]]| {
        for (input, point) in inputs.iter().zip(points) {
            app.push_input(Pane::Main, input(*point)).unwrap();
        }
        app.step(0.0).unwrap();
    };
    send(
        &mut app,
        &[Input::Press, Input::Move, Input::Release],
        &[out, a, b],
    );
    assert_eq!(vertex(&app), rest);
    send(
        &mut app,
        &[Input::Press, Input::Move, Input::Release, Input::Move],
        &[a, b, [-1.0; 2], a],
    );
    let [x, y, z] = vertex(&app);
    assert!(
        (x + (rest[1] - 0.12)).abs() < 1e-6 && ((y - 0.12) - rest[0]).abs() < 1e-6 && z == rest[2]
    );
    let rotated = vertex(&app);
    assert_eq!(
        app.axial_drag.camera(),
        scriptsaber_preview::PreviewCamera::default()
    );
    assert_eq!(app.preview_scene().eye_m, framing.eye_m);
    assert!(!app.preview_grid().is_empty());
    for event in [Input::Press(b), Input::FocusLost, Input::Move(a)] {
        app.push_input(Pane::Main, event).unwrap();
    }
    assert!(app.step(0.0).unwrap().flags & 2 == 0);
    assert_eq!(vertex(&app), rotated);

    click_control(&mut app, UiAction::Page(Page::Adjustments));
    click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
    app.step(0.33).unwrap();
    click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rotated);

    let key = app.parent.as_ref().unwrap().content_id.clone();
    let row = app.layout(Pane::Main).list(SlotId::RowsList).row(1, 0.0);
    click(&mut app, row);
    assert_ne!(app.adjusted[&key].definition.adjustments().thickness, 1.0);
    assert!(!app.settings.events[4]);
    click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
    click_control(&mut app, UiAction::Page(Page::Events));
    let playing = app.swing.json();
    click_control(&mut app, UiAction::Reset);
    assert_eq!(app.page, Page::Events);
    assert_eq!(app.swing.json()["bpm"], playing["bpm"]);
    assert_eq!(app.settings.events, [true; 5]);
    assert!(!app.adjusted.contains_key(&key));
    click_control(&mut app, UiAction::Page(Page::Adjustments));
    click_control(&mut app, UiAction::Tempo(TempoChange::Slower));
    assert_eq!(vertex(&app), rest);

    send(&mut app, &[Input::Press, Input::Release], &[a, b]);
    app.select_source("other").unwrap();
    app.select_source("prism").unwrap();
    app.step(0.0).unwrap();
    assert_eq!(vertex(&app), rest);
}

#[test]
fn preview_hand_limits_parts_trails_fit_and_grid_and_survives_view_reset() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"hands","name":"Hands"}]"#)
        .unwrap();
    app.select_source("hands").unwrap();
    app.register_catalog_source(
        "hands",
        b"blade { let body = box(20mm, 15mm, 1m).move(z = 500mm) }
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 1m, duration = 150ms) }",
    )
    .unwrap();
    app.step(0.0).unwrap();
    click_control(&mut app, UiAction::SwingPlayback);
    app.step(0.75).unwrap();
    let both = app.preview_scene();
    assert_eq!(
        (both.mesh_count, both.trail_count, both.grid_count),
        (2, 2, 18)
    );
    let has_checker = |app: &App| {
        app.ui_mesh(Pane::Main)
            .unwrap()
            .vertices
            .iter()
            .any(|vertex| vertex.color == scriptsaber_ui::painter::rgba(0x484848))
    };
    assert!(!has_checker(&app));
    click_control(&mut app, UiAction::TogglePreviewChecker);
    assert!(has_checker(&app));
    let checker = app.preview_scene();
    assert_eq!(checker.grid_count, 0);
    assert!(app.projected_grid.is_none());
    assert_eq!(checker.eye_m, both.eye_m);
    assert_eq!(checker.target_m, both.target_m);
    assert_eq!(checker.fit_center_m, both.fit_center_m);
    assert_eq!(checker.fit_half_size_m, both.fit_half_size_m);
    assert_eq!(checker.hand, both.hand);
    assert_eq!(checker.trail_count, both.trail_count);
    click_control(&mut app, UiAction::TogglePreviewChecker);
    assert_eq!(app.preview_scene().grid_count, both.grid_count);
    assert!(!has_checker(&app));
    for (hand, y, [min, max]) in [
        (HandSelection::Right, -0.12, [-0.3, 0.0]),
        (HandSelection::Left, 0.12, [0.0, 0.3]),
    ] {
        click_control(&mut app, UiAction::CyclePreviewHand);
        let scene = app.preview_scene();
        assert_eq!(scene.hand, hand as u32);
        assert_eq!(
            (scene.mesh_count, scene.trail_count, scene.grid_count),
            (1, 1, 15)
        );
        assert!((scene.fit_center_m[1] - y).abs() < 1e-6);
        assert!(scene.fit_half_size_m[1] < both.fit_half_size_m[1]);
        let root = app.preview_grid()[0];
        assert_eq!((root.end_m[1], root.start_m[1]), (min, max));
        click_control(&mut app, UiAction::ResetPreviewView);
        assert_eq!(app.preview_scene().hand, hand as u32);
    }
    click_control(&mut app, UiAction::CyclePreviewHand);
    assert_eq!(app.preview_scene().hand, HandSelection::Both as u32);
}
