use super::super::*;
use super::{studio_support::reply, support::click_control};
use scriptsaber_views::TempoChange;

fn run(app: &mut App, command: &str, source: &str) {
    let result = reply(app, command, source);
    assert_eq!(result["ok"], true, "{result}");
}

#[test]
fn grip_extent_does_not_change_completed_preview_speed_or_frame_color() {
    for height in [100, 1200] {
        let source = format!(
            "blade {{ let body = box(20mm, 20mm, 600mm).move(z = 300mm).onFrame {{
            self.color(if saber.speed > (1.2m / 1s) {{ #FFFFFF }} else {{ #223344 }})
        }} }}
        grip {{ let handle = box(10mm, 10mm, 100mm).move(z = {height}mm) }}
        trail {{}}"
        );
        let mut app = App::new().unwrap();
        app.sync_catalog(br#"[{"id":"body","name":"Body"}]"#)
            .unwrap();
        app.select_source("body").unwrap();
        app.register_catalog_source("body", source.as_bytes())
            .unwrap();
        click_control(&mut app, UiAction::Page(Page::Adjustments));
        click_control(&mut app, UiAction::Tempo(TempoChange::Faster));
        let speed = app.preview_scene().speed_mps;
        assert!((speed - 0.6 * 60_f32.to_radians() * std::f32::consts::TAU / 4.0).abs() < 1e-5);
        assert_eq!(app.preview_mesh(0).unwrap().info.color, 0xff443322);
        run(&mut app, "ai write", &source);
        run(&mut app, "ai capture swing 15 0 hand both", "");
        assert_eq!(app.preview_scene().speed_mps, speed);
        assert_eq!(app.preview_mesh(0).unwrap().info.color, 0xff443322);
    }
}

#[test]
fn inverse_placement_recovers_mirrored_noise_positions_and_normals() {
    use scriptsaber_model::FrameHand;
    let mut app = App::new().unwrap();
    run(
        &mut app,
        "ai write",
        "blade { let body = box(20mm, 30mm, 700mm).move(x = 25mm, z = 350mm) }\ngrip {}\ntrail {}",
    );
    app.step(0.0).unwrap();
    for phase in [0.0, 0.125, 0.5] {
        run(
            &mut app,
            &format!("ai capture swing 60 {phase} hand both"),
            "",
        );
        for hand in [FrameHand::Left, FrameHand::Right] {
            let local = app.saber_mesh(ContentKind::Preview, hand, 0).unwrap();
            let mesh = app.preview_mesh(hand as u32).unwrap();
            assert_eq!(mesh.name, local.name);
            let m = mesh.inverse;
            for (a, b) in local.vertices.iter().zip(&mesh.vertices) {
                for (i, row) in [m.row_x, m.row_y, m.row_z].into_iter().enumerate() {
                    let dot = |v: [f32; 3]| row[0] * v[0] + row[1] * v[1] + row[2] * v[2];
                    assert!(
                        (dot(b.position) + row[3] - a.position[i]).abs() < 1e-6,
                        "{hand:?} {phase}: {:?} {:?} {m:?}",
                        a.position,
                        b.position
                    );
                    assert!((dot(b.normal) - a.normal[i]).abs() < 1e-6);
                }
            }
        }
    }
}

#[test]
fn invert_example_exposes_the_far_shell_around_an_opaque_blade_for_both_hands() {
    use scriptsaber_model::FrameHand;
    use scriptsaber_preview::PreviewMesh;

    // Cast parallel rays from +X. The signed area in YZ determines facing,
    // and the greatest surviving X is the fragment that passes the depth test.
    fn visible_x(mesh: &PreviewMesh, y: f32, z: f32) -> Option<f32> {
        let edge =
            |a: [f32; 3], b: [f32; 3]| (b[1] - a[1]) * (z - a[2]) - (b[2] - a[2]) * (y - a[1]);
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|triangle| {
                let [a, b, c] = triangle.map(|i| mesh.vertices[i as usize]);
                let weights = [
                    edge(b.position, c.position),
                    edge(c.position, a.position),
                    edge(a.position, b.position),
                ];
                let area: f32 = weights.iter().sum();
                if area <= 0.0 || weights.iter().any(|&weight| weight < 0.0) {
                    return None;
                }
                let x = weights
                    .into_iter()
                    .zip([a, b, c])
                    .map(|(weight, vertex)| {
                        assert!(
                            vertex.normal[0] > 0.0,
                            "front-facing triangle has a reversed normal: {:?}",
                            vertex.normal
                        );
                        weight * vertex.position[0]
                    })
                    .sum::<f32>();
                Some(x / area)
            })
            .max_by(f32::total_cmp)
    }

    let source = include_str!("../../../../examples/invert.scriptsaber");
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"invert","name":"Invert"}]"#)
        .unwrap();
    app.select_source("invert").unwrap();
    app.register_catalog_source("invert", source.as_bytes())
        .unwrap();
    app.step(0.0).unwrap();

    for kind in [ContentKind::Active, ContentKind::Preview] {
        for hand in [FrameHand::Left, FrameHand::Right] {
            let blade = app.saber_mesh(kind, hand, 0).unwrap();
            let shell = app.saber_mesh(kind, hand, 1).unwrap();
            assert_eq!(blade.material.color, 0xff000000);
            assert_eq!(blade.material.unlit, 1);
            assert_eq!(shell.material.unlit, 1);
            assert_eq!(shell.material.emission, 3.0);
            assert_eq!(shell.material.bloom, 1.0);
            assert_ne!(shell.material.color_source, 0);

            let blade_center = visible_x(blade, 0.001, 0.5).unwrap();
            let shell_center = visible_x(shell, 0.001, 0.5).unwrap();
            assert!(
                shell_center < 0.0 && blade_center > 0.0,
                "{kind:?} {hand:?}: expected blade in front of shell, got {blade_center} and {shell_center}"
            );
            assert!(visible_x(blade, 0.006, 0.5).is_none());
            assert!(visible_x(shell, 0.006, 0.5).is_some());
        }
    }
}

#[test]
fn placed_preview_keeps_the_other_hands_paint_after_a_frame_failure() {
    let divisor = format!("0.{}1", "0".repeat(299));
    let source = format!(
        "blade {{ let rib = box(2mm, 2mm, 20mm).color(#777777).onFrame {{
        self.color(#112233)
        let t = events.noteCut.count / {divisor} / 0.00000000000000000001
        self.color(mix(#000000, #FFFFFF, t))
    }} }}
    grip {{}}
    trail {{}}"
    );
    let mut app = App::new().unwrap();
    run(&mut app, "ai write", &source);
    run(&mut app, "ai event note-cut left", "");
    app.step(0.0).unwrap();
    assert_eq!(app.preview_scene().mesh_count, 2);
    assert_eq!(app.preview_mesh(0).unwrap().info.color, 0xff777777);
    assert_eq!(app.preview_mesh(1).unwrap().info.color, 0xff000000);
}

#[test]
fn ribbons_follow_the_fitted_eye_and_grid_labels_ignore_input_order() {
    let mut app = App::new().unwrap();
    run(
        &mut app,
        "ai write",
        "blade { let body = box(10mm, 10mm, 1m).move(z = 500mm) }
        grip {}
        trail {
            let root = line(z = 100mm, width = 8mm, color = #112233)
            let end = line(z = 900mm, width = 8mm, color = #445566)
            let same = line(z = 900mm, width = 8mm, color = #778899)
        }",
    );
    for pitch in [-45, 0, 45] {
        run(
            &mut app,
            &format!("ai capture pitch {pitch} swing 60 0.2 hand both"),
            "",
        );
        let scene = app.preview_scene();
        assert_eq!(scene.trail_count, 6);
        let mut previous = f32::INFINITY;
        let mut order = vec![];
        for index in 0..scene.trail_count {
            let strip = &app.preview_trail(index).unwrap().vertices;
            order.push(strip[0].color & 0xffffff);
            let mut low = [f32::INFINITY; 3];
            let mut high = [f32::NEG_INFINITY; 3];
            let (sections, remainder) = strip.as_chunks::<2>();
            assert!(remainder.is_empty());
            for section in sections {
                let mut width = 0.0;
                let mut eye_dot = 0.0;
                let mut tangent_dot = 0.0;
                for i in 0..3 {
                    let a = section[0].position[i];
                    let b = section[1].position[i];
                    let center = a.midpoint(b);
                    low[i] = low[i].min(center);
                    high[i] = high[i].max(center);
                    width += (b - a).powi(2);
                    eye_dot += (b - a) * (scene.eye_m[i] - center);
                    tangent_dot += (b - a) * section[0].direction[i];
                }
                assert!((width.sqrt() - 0.008).abs() < 1e-6);
                assert!(eye_dot.abs() < 1e-6 && tangent_dot.abs() < 1e-6);
            }
            let distance = (0..3)
                .map(|i| (scene.eye_m[i] - low[i].midpoint(high[i])).powi(2))
                .sum::<f32>();
            assert!(distance <= previous + 1e-5);
            previous = distance;
        }
        let ties: Vec<_> = order
            .into_iter()
            .filter(|color| *color != 0x332211)
            .collect();
        assert_eq!(ties, [0x665544, 0x998877, 0x665544, 0x998877]);
        let mut grid = app.preview_grid().to_vec();
        let labels = scriptsaber_preview::project_grid(scene, &grid)
            .unwrap()
            .labels;
        grid.reverse();
        assert_eq!(
            scriptsaber_preview::project_grid(scene, &grid)
                .unwrap()
                .labels,
            labels
        );
    }
}

#[test]
fn trail_emission_is_shared_by_static_and_frame_paints_in_preview() {
    let source = "blade { let body = box(10mm, 10mm, 1m).move(z = 500mm) }
        grip {}
        trail {
            let ribbon = plane(bottom = 0mm, top = 800mm, opacity = 0.6, emission = 2,
                blend = alpha, color = gradient(0 #661122, 1 #662233))
            let lineTrail = line(z = 900mm, width = 10mm, emission = 3)
                .onFrame { self.color(#224466) }
        }";
    let mut app = App::new().unwrap();
    for (adjust, emissions, color) in [
        ("trailEmission = 1.5", &[3.0, 4.5][..], 0x664422),
        (
            "trailEmission = 1.5 trailColor = #8899AA",
            &[3.0, 4.5][..],
            0xaa9988,
        ),
        ("trailEmission = 0", &[0.0][..], 0),
    ] {
        run(
            &mut app,
            "ai write",
            &format!("{source}\nadjust {{ {adjust} }}"),
        );
        run(&mut app, "ai capture swing 60 0.2 hand right", "");
        let mut trails: Vec<_> = (0..app.preview_scene().trail_count)
            .map(|index| app.preview_trail(index).unwrap())
            .collect();
        trails.sort_by(|a, b| a.info.emission.total_cmp(&b.info.emission));
        assert_eq!(
            trails
                .iter()
                .map(|trail| trail.info.emission)
                .collect::<Vec<_>>(),
            emissions
        );
        if trails.len() == 2 {
            assert!(
                trails[1]
                    .vertices
                    .iter()
                    .all(|vertex| vertex.color & 0xffffff == color)
            );
        } else {
            assert_eq!(trails[0].info.blend, scriptsaber_abi::BLEND_ALPHA);
            assert!(
                trails[0]
                    .vertices
                    .iter()
                    .any(|vertex| vertex.intensity > 0.0)
            );
        }
    }
}
