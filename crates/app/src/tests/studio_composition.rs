use super::super::*;
use super::support::viewer;
use scriptsaber_abi::UI_PANEL;
use scriptsaber_model::{FrameHand, FrameNotification};
use scriptsaber_ui::theme::THEME;

#[test]
fn preview_content_matches_viewer_and_studio_and_tracks_static_changes() {
    use crate::ContentKind::{Active, Preview};

    let source = r#"
blade {
    let body = box(20mm, 30mm, 600mm).move(z = 300mm).onFrame {
        self.color(if events.combo > 0 { #FF0000 } else { #223344 })
    }
}
grip { let base = box(40mm, 40mm, 160mm).move(z = -80mm) }
trail { let ribbon = plane(bottom = 0mm, top = 500mm, color = #112233) }
"#;
    let mut app = App::new().unwrap();
    let initial = app.step(0.0).unwrap().preview_content_generation;
    app.sync_catalog(br#"[{"id":"body","name":"Body"}]"#)
        .unwrap();
    app.select_source("body").unwrap();
    app.register_catalog_source("body", source.as_bytes())
        .unwrap();
    let viewer = app.step(0.0).unwrap().preview_content_generation;
    assert!(viewer > initial);

    let verify_content = |app: &mut App| {
        let counts =
            [FrameHand::Left, FrameHand::Right].map(|hand| app.saber(Preview, hand).mesh_count);
        assert_eq!(app.preview_scene().mesh_count, counts.iter().sum::<u32>());
        for hand in [FrameHand::Left, FrameHand::Right] {
            let hand_index = hand as usize;
            let paints: Vec<_> = app
                .evaluate(Preview, hand, 0.0, 0.0, usize::MAX)
                .unwrap()
                .collect();
            for index in 0..counts[hand_index] {
                let local = app.saber_mesh(Preview, hand, index).unwrap();
                let placed_index = if hand == FrameHand::Right {
                    counts[0] + index
                } else {
                    index
                };
                let placed = app.preview_mesh(placed_index).unwrap();
                assert_eq!(local.name, placed.name);
                assert_eq!(local.indices, placed.indices);
                let mut material = local.material;
                if material.color_source != 0 {
                    material.color =
                        scriptsaber_preview::rgb(app.preview_player_colors[hand_index]);
                    material.color_source = 0;
                }
                if let Some(update) = paints.iter().find(|p| p.target == 0 && p.index == index) {
                    material.color = update.paint.stops[0].color;
                }
                assert_eq!(material, placed.material);
                for (local, placed) in local.vertices.iter().zip(&placed.vertices) {
                    let offset = if hand == FrameHand::Left { 0.12 } else { -0.12 };
                    assert_eq!(local.normal, placed.normal);
                    assert_eq!(local.uv, placed.uv);
                    assert!((placed.position[1] - local.position[1] - offset).abs() < 1e-6);
                }
            }
        }
    };
    verify_content(&mut app);
    assert_eq!(app.saber_trail_name(Preview, 0), Some("ribbon"));
    assert_eq!(app.saber_trail(Preview, 0), app.saber_trail(Active, 0));
    app.notify(0.0, FrameNotification::Combo(10)).unwrap();
    assert_eq!(
        app.evaluate(Active, FrameHand::Right, 0.0, 0.0, usize::MAX)
            .unwrap()
            .next()
            .unwrap()
            .paint
            .stops[0]
            .color,
        0xff0000ff
    );
    assert_eq!(
        app.evaluate(Preview, FrameHand::Right, 0.0, 0.0, usize::MAX)
            .unwrap()
            .next()
            .unwrap()
            .paint
            .stops[0]
            .color,
        0xff443322
    );
    assert_eq!(app.step(0.0).unwrap().preview_content_generation, viewer);

    let command = |app: &mut App, command, source| {
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            true
        });
        app.step(0.0).unwrap().preview_content_generation
    };
    let studio = command(&mut app, "ai write", source);
    assert!(studio > viewer);
    verify_content(&mut app);
    assert_eq!(app.saber_trail_name(Preview, 0), Some("ribbon"));
    assert_eq!(command(&mut app, "ai combo 10", ""), studio);
    verify_content(&mut app);
    assert_eq!(app.preview_mesh(0).unwrap().material.color, 0xff0000ff);
    assert_eq!(command(&mut app, "ai rotate 15", ""), studio);
    assert_eq!(command(&mut app, "ai rotate 0", ""), studio);
    let stepped = command(&mut app, "ai step blade.body", "");
    assert!(stepped > studio);
    assert_eq!(app.saber(Preview, FrameHand::Right).mesh_count, 1);
    assert_eq!(app.saber(Preview, FrameHand::Right).trail_count, 0);
    assert_eq!(app.saber(Active, FrameHand::Right).mesh_count, 2);
    assert_eq!(
        command(&mut app, "ai capture mode 3d step blade.body", ""),
        stepped
    );
    verify_content(&mut app);
    assert_eq!(command(&mut app, "ai step blade.body", ""), stepped);
}

#[test]
fn studio_grid_appears_only_in_the_saber_preview_below_the_mode_row() {
    let source = include_str!("../../../lang/tests/fixtures/etched-saber.scriptsaber");
    for host in [HostKind::Desktop, HostKind::Vr] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.studio_command("open", source, |reply| reply["ok"] == true);
        for (step, mode) in [
            ("0", "preview"),
            ("1", "texture"),
            ("2", "material"),
            ("17", "section"),
            ("last", "preview"),
        ] {
            app.studio_command(&format!("step {step}"), "", |reply| {
                assert_eq!(reply["ok"], true, "{reply}");
                true
            });
            app.step(0.0).unwrap();
            let layout = app.layout(Pane::Main);
            assert_eq!(viewer(&app)["source"]["displayMode"], mode);
            let scene = app.preview_scene();
            assert_eq!(scene.clip_rect, layout.slot(SlotId::SourcePreviewContent).0);
            let has_grid = mode == "preview" && (host == HostKind::Desktop || step != "0");
            assert_eq!(scene.grid_count, if has_grid { 18 } else { 0 });
            assert_eq!(
                app.projected_grid.is_none(),
                host == HostKind::Vr || !has_grid
            );
            assert!(
                app.ui_mesh(Pane::Main)
                    .unwrap()
                    .vertices
                    .iter()
                    .any(|vertex| vertex.kind == UI_PANEL
                        && vertex.color == THEME.palette.preview_bg)
            );
        }
    }
}
