use scriptsaber_core::TrailBlend;
use serde_json::{Value, json};
use studio_engine::{CommandOutput, RenderTrail, Session, TrailPoints};

const EMPTY: &str = "blade {}\ngrip {}\ntrail {}\non frame {}";

const TRAILS: &str = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail {
    let ribbon = plane(bottom = 100mm, top = 500mm, duration = 100ms, opacity = 0.5, color = #112233, emission = 2)
    let glow = line(z = 250mm, width = 20mm, duration = 100ms, opacity = 0.6)
    let standard = stock
}
on frame {}";

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0)
}

fn finish(session: &mut Session) {
    let last = session.steps().entries().count();
    session.step(Some(last), |_| Ok(())).unwrap();
}

fn run(session: &mut Session, line: &str) -> Value {
    let (command, arg) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let mut output = Value::Null;
    let handled = session
        .execute(command, arg.trim_start(), |response| {
            if let CommandOutput::Json(value) = response {
                output = value;
            }
            Ok(())
        })
        .unwrap();
    assert!(handled, "unhandled command: {line}");
    output
}

fn swing_session(source: &str) -> Session {
    let mut session = Session::new("swing.scriptsaber", source).unwrap();
    let mut settings = *session.view_settings();
    settings.swing.enabled = true;
    settings.swing.time_s = 0.0;
    session.set_view_settings(settings).unwrap();
    session
}

#[test]
fn swing_motion_reciprocates_with_the_tip_speed() {
    let mut session = swing_session(EMPTY);

    let start = session.motion(0.0);
    assert!(close(
        start["hands"]["left"]["pose"]["rotationDeg"][0]
            .as_f64()
            .unwrap(),
        60.0
    ));
    assert!(close(
        start["hands"]["right"]["pose"]["speedMps"]
            .as_f64()
            .unwrap(),
        0.0
    ));

    let middle = session.motion(0.25);
    assert!(close(
        middle["hands"]["left"]["pose"]["rotationDeg"][0]
            .as_f64()
            .unwrap(),
        0.0
    ));
    let maximum = (2.0 * std::f64::consts::PI / 3.0) * std::f64::consts::PI;
    assert!(close(
        middle["hands"]["left"]["pose"]["speedMps"]
            .as_f64()
            .unwrap(),
        maximum
    ));

    let bottom = session.motion(0.5);
    assert!(close(
        bottom["hands"]["left"]["pose"]["rotationDeg"][0]
            .as_f64()
            .unwrap(),
        -60.0
    ));

    let rising = session.motion(0.75);
    assert!(close(
        rising["hands"]["left"]["pose"]["rotationDeg"][0]
            .as_f64()
            .unwrap(),
        0.0
    ));
    assert!(close(
        rising["hands"]["left"]["pose"]["speedMps"]
            .as_f64()
            .unwrap(),
        maximum
    ));

    let mut settings = *session.view_settings();
    settings.swing.time_s = 0.5;
    session.set_view_settings(settings).unwrap();
    let scene = session.render_scene();
    assert_eq!(scene.swing, settings.swing);
    assert!(close(scene.hands[0].pose.rotation_deg[0], -60.0));
    assert!(close(scene.hands[1].pose.rotation_deg[0], -60.0));
    assert_eq!(scene.hands[0].configured_pose.rotation_deg, [0.0, 0.0, 0.0]);
}

#[test]
fn static_gradient_samples_age_and_per_stop_bloom() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail {
    let ribbon = plane(bottom = 100mm, top = 500mm, duration = 200ms, emission = 2,
        color = gradient(0 context.playerColor, 1 #AABBCC))
}
on frame {}";
    let mut session = swing_session(source);
    finish(&mut session);
    let mut settings = *session.view_settings();
    settings.swing.time_s = 0.2;
    session.set_view_settings(settings).unwrap();
    let scene = session.render_scene();
    let ribbon = scene.hands[0]
        .trails
        .iter()
        .find(|trail| trail.name == "ribbon")
        .unwrap();
    assert_eq!(ribbon.colors_srgb.last(), Some(&[255, 50, 65]));
    assert_eq!(ribbon.bloom_alphas.last(), Some(&1.0));
    assert!(ribbon.colors_srgb.first().unwrap()[2] > 100);
    assert!(ribbon.colors_srgb.first().unwrap()[0] > 100);
    assert_eq!(ribbon.bloom_alphas.first(), Some(&0.0));
}

#[test]
fn frame_updates_trail_color_and_clears_its_bloom_alpha() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail { let ribbon = plane(bottom = 100mm, top = 500mm, color = #112233, emission = 2) }
on frame {
    let t = (saber.speed / (8m / 1s)).clamp(0, 1)
    trail.ribbon.color(mix(#112233, #AABBCC, t))
}";
    let mut session = swing_session(source);
    finish(&mut session);
    let mut settings = *session.view_settings();
    settings.frame_enabled = true;
    settings.swing.time_s = 0.0;
    session.set_view_settings(settings).unwrap();
    let start = session.render_scene();
    let start_ribbon = start.hands[0]
        .trails
        .iter()
        .find(|trail| trail.name == "ribbon")
        .unwrap();
    assert!(
        start_ribbon
            .colors_srgb
            .iter()
            .all(|color| *color == [0x11, 0x22, 0x33])
    );
    assert!(start_ribbon.bloom_alphas.iter().all(|alpha| *alpha == 0.0));

    settings.swing.time_s = 0.25;
    session.set_view_settings(settings).unwrap();
    let moving = session.render_scene();
    let moving_ribbon = moving.hands[0]
        .trails
        .iter()
        .find(|trail| trail.name == "ribbon")
        .unwrap();
    assert!(
        moving_ribbon
            .colors_srgb
            .iter()
            .any(|color| *color != [0x11, 0x22, 0x33])
    );
    assert!(moving_ribbon.bloom_alphas.iter().all(|alpha| *alpha == 0.0));
}

#[test]
fn on_frame_gradient_samples_dynamic_positions_and_player_color() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail { let ribbon = plane(bottom = 100mm, top = 500mm, emission = 2) }
on frame {
    let t = (saber.speed / (8m / 1s)).clamp(0, 1)
    trail.ribbon.color(gradient(t context.playerColor, 1 #FF0000))
}";
    let mut session = swing_session(source);
    finish(&mut session);
    let mut settings = *session.view_settings();
    settings.frame_enabled = true;
    settings.swing.time_s = 0.25;
    session.set_view_settings(settings).unwrap();
    let scene = session.render_scene();
    let ribbon = scene.hands[0]
        .trails
        .iter()
        .find(|trail| trail.name == "ribbon")
        .unwrap();
    assert_ne!(ribbon.colors_srgb.first(), ribbon.colors_srgb.last());
    assert_eq!(ribbon.colors_srgb.last(), Some(&[255, 50, 65]));
    assert_eq!(ribbon.bloom_alphas.last(), Some(&1.0));
    assert_eq!(ribbon.colors_srgb.first(), Some(&[0xFF, 0, 0]));
    assert!(*ribbon.bloom_alphas.first().unwrap() < 1e-5);
}

#[test]
fn swing_trails_report_blend_and_distant_first_order() {
    const MIXED: &str = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail {
    let additive = plane(bottom = 100mm, top = 500mm, duration = 100ms)
    let alpha = plane(bottom = 100mm, top = 500mm, duration = 100ms, opacity = 0.5, blend = alpha, color = context.playerColor)
    let edge = line(z = 250mm, width = 20mm, duration = 100ms, blend = alpha)
}
on frame {}";
    let mut session = swing_session(MIXED);
    finish(&mut session);
    let mut settings = *session.view_settings();
    settings.swing.time_s = 0.2;
    session.set_view_settings(settings).unwrap();

    let scene = session.render_scene();
    let trails: Vec<&RenderTrail> = scene
        .hands
        .iter()
        .flat_map(|hand| hand.trails.iter())
        .collect();
    assert_eq!(trails.len(), 6);
    assert!(
        trails
            .iter()
            .any(|trail| trail.name == "additive" && trail.blend == TrailBlend::Additive)
    );
    assert!(
        trails
            .iter()
            .filter(|trail| trail.kind != scriptsaber_core::TrailKind::Stock)
            .filter(|trail| trail.blend == TrailBlend::Alpha)
            .count()
            >= 2
    );

    let camera = scene.camera;
    let (sy, cy) = camera.yaw_deg.to_radians().sin_cos();
    let (sp, cp) = camera.pitch_deg.to_radians().sin_cos();
    let eye: [f64; 3] = std::array::from_fn(|axis| {
        [-cp * cy, sp, -cp * sy][axis].mul_add(camera.distance_m, camera.target_m[axis])
    });
    let center = |trail: &RenderTrail| -> [f64; 3] {
        let mut minimum = [f64::INFINITY; 3];
        let mut maximum = [f64::NEG_INFINITY; 3];
        let mut include = |point: &[f64; 3]| {
            for (axis, value) in point.iter().enumerate() {
                minimum[axis] = minimum[axis].min(*value);
                maximum[axis] = maximum[axis].max(*value);
            }
        };
        match &trail.points {
            TrailPoints::Ribbon { bottom_m, top_m } => {
                for point in bottom_m.iter().chain(top_m) {
                    include(point);
                }
            }
            TrailPoints::Line { center_m, .. } => {
                for point in center_m {
                    include(point);
                }
            }
        }
        std::array::from_fn(|axis| (minimum[axis] + maximum[axis]) * 0.5)
    };
    let mut orders: Vec<_> = trails
        .iter()
        .map(|trail| {
            let center = center(trail);
            let distance = center
                .iter()
                .zip(eye)
                .map(|(value, eye)| (value - eye).powi(2))
                .sum::<f64>();
            (trail.order, distance)
        })
        .collect();
    orders.sort_by_key(|(order, _)| *order);
    assert_eq!(
        orders.iter().map(|(order, _)| *order).collect::<Vec<_>>(),
        (0..orders.len() as u32).collect::<Vec<_>>()
    );
    assert!(orders.windows(2).all(|pair| pair[0].1 >= pair[1].1));
}

#[test]
fn swing_trails_sample_every_ribbon_kind_from_newest_to_oldest() {
    let mut session = swing_session(TRAILS);
    finish(&mut session);
    let mut settings = *session.view_settings();
    settings.swing.time_s = 0.2;
    session.set_view_settings(settings).unwrap();

    let scene = session.render_scene();
    let trails = &scene.hands[0].trails;
    assert_eq!(trails.len(), 3);

    let plane = trails.iter().find(|trail| trail.name == "ribbon").unwrap();
    assert!(
        plane
            .colors_srgb
            .iter()
            .all(|color| *color == [0x11, 0x22, 0x33])
    );
    assert_eq!(plane.emission, 2.0);
    assert!(plane.bloom_alphas.iter().all(|alpha| *alpha == 0.0));
    assert_eq!(plane.intensity.len(), 13);
    assert!(plane.intensity.last().unwrap() - 0.5 < 1e-6);
    assert!(*plane.intensity.first().unwrap() < 1e-6);
    let TrailPoints::Ribbon { bottom_m, top_m } = &plane.points else {
        panic!("plane trails are ribbons");
    };
    assert_eq!(bottom_m.len(), 13);
    assert_eq!(top_m.len(), 13);
    let length = (0..3)
        .map(|axis| (top_m[0][axis] - bottom_m[0][axis]).powi(2))
        .sum::<f64>()
        .sqrt();
    assert!(close(length, 0.4));
    assert!(bottom_m[0] != bottom_m[1]);

    let line = trails.iter().find(|trail| trail.name == "glow").unwrap();
    assert!(line.colors_srgb.iter().all(|color| *color == [255, 50, 65]));
    assert!(line.bloom_alphas.iter().all(|alpha| *alpha == 1.0));
    assert_eq!(line.intensity.len(), 13);
    let TrailPoints::Line { center_m, width_m } = &line.points else {
        panic!("line trails expose centers");
    };
    assert_eq!(center_m.len(), 13);
    assert!(close(*width_m, 0.02));

    let stock = trails
        .iter()
        .find(|trail| trail.name == "standard")
        .unwrap();
    assert!(
        stock
            .colors_srgb
            .iter()
            .all(|color| *color == [255, 50, 65])
    );
    assert!(stock.bloom_alphas.iter().all(|alpha| *alpha == 1.0));
    assert_eq!(stock.intensity.len(), 19);
    let TrailPoints::Ribbon { bottom_m, top_m } = &stock.points else {
        panic!("stock trails are ribbons");
    };
    let blade_length = scene.hands[0]
        .meshes
        .iter()
        .flat_map(|mesh| &mesh.mesh.positions_m)
        .map(|position| f64::from(position[2]))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(close(bottom_m[0][1], 0.12));
    let length = (0..3)
        .map(|axis| (top_m[0][axis] - bottom_m[0][axis]).powi(2))
        .sum::<f64>()
        .sqrt();
    assert!(close(length, blade_length));

    let json = scene.to_json();
    assert_eq!(json["swing"], settings.swing.json());
    let trails = json["hands"]["left"]["trails"].as_array().unwrap();
    assert_eq!(trails.len(), 3);
    let plane = trails
        .iter()
        .find(|trail| trail["name"] == "ribbon")
        .unwrap();
    assert_eq!(plane["kind"], "plane");
    assert_eq!(plane["colorsSrgb"][0], json!([0x11, 0x22, 0x33]));
    assert_eq!(plane["bottomM"].as_array().unwrap().len(), 13);
    let line = trails.iter().find(|trail| trail["name"] == "glow").unwrap();
    assert_eq!(line["kind"], "line");
    assert!(line["bottomM"].is_null());
    assert_eq!(line["centerM"].as_array().unwrap().len(), 13);
    let stock = trails
        .iter()
        .find(|trail| trail["name"] == "standard")
        .unwrap();
    assert_eq!(stock["kind"], "stock");
}

#[test]
fn swing_off_keeps_static_poses_and_empty_trails() {
    let mut session = swing_session(TRAILS);
    let mut settings = *session.view_settings();
    settings.swing.enabled = false;
    settings.left.rotation_deg[0] = 15.0;
    settings.left.speed_mps = 2.0;
    session.set_view_settings(settings).unwrap();

    let scene = session.render_scene();
    assert!(scene.hands[0].trails.is_empty());
    assert_eq!(scene.hands[0].pose.rotation_deg[0], 15.0);
    assert_eq!(scene.hands[0].pose.speed_mps, 2.0);
    let motion = session.motion(0.25);
    assert!(
        motion["hands"]["left"]["trails"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(motion["hands"]["left"]["pose"]["rotationDeg"][0], 15.0);
}

#[test]
fn on_frame_uses_the_swing_tip_speed() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm) }
grip {}
trail {}
on frame {
    let t = (saber.speed / (8m / 1s)).clamp(0, 1)
    blade.body.color(mix(#000000, #FF0000, t))
}";
    let mut session = swing_session(source);
    finish(&mut session);
    let mut settings = *session.view_settings();
    settings.frame_enabled = true;
    settings.swing.time_s = 0.0;
    session.set_view_settings(settings).unwrap();
    let rest = session.render_scene();
    assert_eq!(rest.hands[0].meshes[0].frame_color_srgb, Some([0, 0, 0]));

    settings.swing.time_s = 0.25;
    session.set_view_settings(settings).unwrap();
    let moving = session.render_scene();
    let color = moving.hands[0].meshes[0].frame_color_srgb.unwrap();
    assert!(color[0] > 0);
    assert_eq!(color[1], 0);
    assert!(moving.hands[0].pose.speed_mps > 0.0);
    assert_eq!(
        moving.hands[0].pose.speed_mps,
        moving.hands[1].pose.speed_mps
    );
}

#[test]
fn swing_command_validates_values_and_motion_is_read_only() {
    let mut session = Session::new("swing.scriptsaber", EMPTY).unwrap();
    assert_eq!(
        run(&mut session, "swing"),
        json!({"enabled": false, "ebpm": 120.0, "timeS": 0.0})
    );
    assert_eq!(
        run(&mut session, "swing on"),
        json!({"enabled": true, "ebpm": 120.0, "timeS": 0.0})
    );
    assert_eq!(
        run(&mut session, "swing ebpm 150"),
        json!({"enabled": true, "ebpm": 150.0, "timeS": 0.0})
    );
    assert_eq!(
        run(&mut session, "swing time 1.25"),
        json!({"enabled": true, "ebpm": 150.0, "timeS": 1.25})
    );

    for (line, message) in [
        ("swing ebpm 29.9", "eBPM"),
        ("swing ebpm 600.1", "eBPM"),
        ("swing ebpm NaN", "eBPM"),
        ("swing ebpm inf", "eBPM"),
        ("swing time -0.1", "time"),
        ("swing time 3600.1", "time"),
        ("swing time NaN", "time"),
        ("swing invalid", "swing accepts"),
    ] {
        let error = session
            .execute(
                line.split_once(' ').unwrap().0,
                line.split_once(' ').unwrap().1,
                |_| Ok(()),
            )
            .unwrap_err();
        assert!(error.to_string().contains(message), "{line}: {error}");
    }
    assert_eq!(
        run(&mut session, "swing"),
        json!({"enabled": true, "ebpm": 150.0, "timeS": 1.25})
    );

    let before = session.snapshot().unwrap();
    let settings = *session.view_settings();
    let motion = run(&mut session, "motion 0.25");
    assert_eq!(motion["timeS"], 0.25);
    assert_eq!(session.snapshot().unwrap(), before);
    assert_eq!(*session.view_settings(), settings);

    assert_eq!(
        run(&mut session, "swing reset"),
        json!({"enabled": false, "ebpm": 120.0, "timeS": 0.0})
    );
    assert_eq!(run(&mut session, "swing off")["enabled"], false);
}

#[test]
fn swing_settings_round_trip_through_the_session_toml() {
    let mut session = Session::new("swing.scriptsaber", EMPTY).unwrap();
    run(&mut session, "swing on");
    run(&mut session, "swing ebpm 150");
    run(&mut session, "swing time 1.25");

    let dump = session.snapshot().unwrap();
    assert!(dump.starts_with("format = \"scriptsaber-studio-state\"\nversion = 5\n"));
    assert!(dump.contains("[view.swing]\nenabled = true\nebpm = 150.0\ntime_s = 1.25"));

    let restored = Session::restore(&dump).unwrap();
    assert_eq!(*restored.view_settings(), *session.view_settings());
    assert_eq!(
        restored.render_scene().to_json()["swing"],
        json!({"enabled": true, "ebpm": 150.0, "timeS": 1.25})
    );
}
