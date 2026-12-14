use scriptsaber_authoring::{RenderScene, RenderTrail, Session, Swing, TempoChange};
use scriptsaber_model::{FrameEvent, FrameHand, FrameNotification, TrailBlend};
use serde_json::{Value, json};

const EMPTY: &str = "blade {}\ngrip {}\ntrail {}";

const TRAILS: &str = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail {
    let ribbon = plane(bottom = 100mm, top = 500mm, duration = 100ms, opacity = 0.5, color = #112233, emission = 2)
    let glow = line(z = 250mm, width = 20mm, duration = 100ms, opacity = 0.6)
    let standard = stock
}";

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0)
}

fn finish(session: &mut Session) {
    let last = session.steps().entries().count();
    session.step(Some(last), |_| Ok(())).unwrap();
}

fn change_tempo(session: &mut Session, change: TempoChange) -> Swing {
    let mut settings = *session.view_settings();
    settings.swing.change_tempo(change);
    session.set_view_settings(settings).unwrap();
    settings.swing
}

fn swing_session(source: &str) -> Session {
    let mut session = Session::new("swing.scriptsaber", source).unwrap();
    set_swing(&mut session, 0.0);
    session
}

fn set_swing(session: &mut Session, phase: f64) {
    let mut settings = *session.view_settings();
    settings.swing = Swing::playing(120.0, phase).unwrap();
    session.set_view_settings(settings).unwrap();
}

fn ribbon<'a>(scene: &'a RenderScene<'_>) -> &'a RenderTrail {
    scene.hands[0]
        .trails
        .iter()
        .find(|trail| trail.name == "ribbon")
        .unwrap()
}

#[test]
fn swing_motion_reciprocates_with_the_tip_speed() {
    let mut session = swing_session(TRAILS);
    finish(&mut session);

    let maximum = (4.0 * std::f64::consts::PI / 3.0) * std::f64::consts::PI;
    for (time, angle, speed, speed_hand) in [
        (0.0, 60.0, 0.0, "right"),
        (0.125, 0.0, maximum, "left"),
        (0.25, -60.0, 0.0, "left"),
        (0.375, 0.0, maximum, "left"),
    ] {
        let frame = session.sample_preview(time);
        let pose = &frame["hands"]["left"]["pose"];
        assert!(close(pose["rotationDeg"][0].as_f64().unwrap(), angle));
        let speed_mps = &frame["hands"][speed_hand]["pose"]["speedMps"];
        if time == 0.25 {
            assert_eq!(speed_mps, speed);
        } else {
            assert!(close(speed_mps.as_f64().unwrap(), speed));
        }
    }
    assert_eq!(
        session.sample_preview(0.5)["hands"],
        session.sample_preview(0.0)["hands"]
    );

    set_swing(&mut session, 0.5);
    let scene = session.render_scene();
    assert_eq!(scene.swing, session.view_settings().swing);
    assert!(close(scene.hands[0].pose.rotation_deg[0], -60.0));
    assert!(close(scene.hands[1].pose.rotation_deg[0], -60.0));
    assert_eq!(scene.hands[0].configured_pose.rotation_deg, [0.0, 0.0, 0.0]);
    let ribbon = &scene.hands[0].trails[0];
    let tip = ribbon.vertices.last().unwrap().position_m;
    assert!((tip[1] - (0.12 + 0.5 * 60.0_f64.to_radians().sin())).abs() < 1e-6);
    assert!((tip[2] - 0.25).abs() < 1e-6);
}

#[test]
fn static_gradient_samples_age_and_per_stop_bloom() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail {
    let ribbon = plane(bottom = 100mm, top = 500mm, duration = 200ms, emission = 2,
        color = gradient(0 context.playerColor, 1 #AABBCC))
}";
    let mut session = swing_session(source);
    finish(&mut session);
    set_swing(&mut session, 0.4);
    let scene = session.render_scene();
    let ribbon = ribbon(&scene);
    assert_eq!(
        ribbon.vertices.last().map(|v| &v.color_srgb),
        Some(&[255, 50, 65])
    );
    assert_eq!(ribbon.vertices.last().map(|v| &v.bloom_alpha), Some(&1.0));
    assert!(ribbon.vertices.first().map(|v| &v.color_srgb).unwrap()[2] > 100);
    assert!(ribbon.vertices.first().map(|v| &v.color_srgb).unwrap()[0] > 100);
    assert_eq!(ribbon.vertices.first().map(|v| &v.bloom_alpha), Some(&0.0));
}

#[test]
fn frame_updates_trail_color_and_clears_its_bloom_alpha() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail { let ribbon = plane(bottom = 100mm, top = 500mm, color = #112233, emission = 2).onFrame {
    let t = (saber.speed / (8m / 1s)).clamp(0, 1)
    self.color(mix(#112233, #AABBCC, t))
} }";
    let mut session = swing_session(source);
    finish(&mut session);
    set_swing(&mut session, 0.0);
    let start = session.render_scene();
    let start_ribbon = ribbon(&start);
    assert!(
        start_ribbon
            .vertices
            .iter()
            .all(|vertex| vertex.color_srgb == [0x11, 0x22, 0x33])
    );
    assert!(
        start_ribbon
            .vertices
            .iter()
            .all(|vertex| vertex.bloom_alpha == 0.0)
    );

    set_swing(&mut session, 0.25);
    let moving = session.render_scene();
    let moving_ribbon = ribbon(&moving);
    assert!(
        moving_ribbon
            .vertices
            .iter()
            .any(|vertex| vertex.color_srgb != [0x11, 0x22, 0x33])
    );
    assert!(
        moving_ribbon
            .vertices
            .iter()
            .all(|vertex| vertex.bloom_alpha == 0.0)
    );
}

#[test]
fn on_frame_gradient_samples_dynamic_positions_and_player_color() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail { let ribbon = plane(bottom = 100mm, top = 500mm, emission = 2).onFrame {
    let t = (saber.speed / (16m / 1s)).clamp(0, 1)
    self.color(gradient(t context.playerColor, 1 #FF0000))
} }";
    let mut session = swing_session(source);
    finish(&mut session);
    set_swing(&mut session, 0.25);
    let scene = session.render_scene();
    let ribbon = ribbon(&scene);
    assert_ne!(
        ribbon.vertices.first().map(|v| &v.color_srgb),
        ribbon.vertices.last().map(|v| &v.color_srgb)
    );
    assert_eq!(
        ribbon.vertices.last().map(|v| &v.color_srgb),
        Some(&[255, 50, 65])
    );
    assert_eq!(ribbon.vertices.last().map(|v| &v.bloom_alpha), Some(&1.0));
    assert_eq!(
        ribbon.vertices.first().map(|v| &v.color_srgb),
        Some(&[0xFF, 0, 0])
    );
    assert!(*ribbon.vertices.first().map(|v| &v.bloom_alpha).unwrap() < 1e-5);
}

#[test]
fn swing_trails_report_blend_and_distant_first_order() {
    const MIXED: &str = include_str!("fixtures/mixed-trails.scriptsaber");
    let mut session = swing_session(MIXED);
    finish(&mut session);
    set_swing(&mut session, 0.4);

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
            .filter(|trail| trail.kind != scriptsaber_model::TrailKind::Stock)
            .filter(|trail| trail.blend == TrailBlend::Alpha)
            .count()
            >= 2
    );

    let depth = |trail: &RenderTrail| {
        let (min, max) = trail
            .vertices
            .iter()
            .map(|vertex| vertex.position_m[0])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), x| {
                (min.min(x), max.max(x))
            });
        (min + max) * 0.5
    };
    let mut orders: Vec<_> = trails
        .iter()
        .map(|trail| (trail.order, depth(trail)))
        .collect();
    orders.sort_by_key(|(order, _)| *order);
    assert_eq!(
        orders.iter().map(|(order, _)| *order).collect::<Vec<_>>(),
        (0..orders.len() as u32).collect::<Vec<_>>()
    );
    assert!(orders.windows(2).all(|pair| pair[0].1 >= pair[1].1));

    let motion = session.sample_preview(0.2);
    for (name, hand) in ["left", "right"].into_iter().zip(&scene.hands) {
        let moving = motion["hands"][name]["trails"].as_array().unwrap();
        assert_eq!(moving.len(), hand.trails.len());
        for (trail, expected) in moving.iter().zip(&hand.trails) {
            assert_eq!(trail["name"], expected.name);
            assert_eq!(trail["order"], expected.order);
        }
    }
}

#[test]
fn swing_trails_publish_shared_geometry() {
    let mut session = swing_session(TRAILS);
    finish(&mut session);
    set_swing(&mut session, 0.4);
    let scene = session.render_scene();
    let trails = &scene.hands[0].trails;
    assert_eq!(trails.len(), 3);
    for trail in trails {
        assert!(trail.vertices.len() >= 4);
        assert!(!trail.indices.is_empty());
        assert!(
            trail
                .indices
                .iter()
                .all(|&i| (i as usize) < trail.vertices.len())
        );
        assert!(trail.vertices.first().unwrap().intensity < 1e-5);
        assert!(trail.vertices.last().unwrap().intensity > 0.0);
        if trail.kind == scriptsaber_model::TrailKind::Line {
            assert!(trail.vertices[0].half_width_m < 0.0);
            assert!(trail.vertices[1].half_width_m > 0.0);
            assert_eq!(trail.vertices[0].position_m, trail.vertices[1].position_m);
        } else {
            assert_eq!(trail.vertices[0].half_width_m, 0.0);
            assert_ne!(trail.vertices[0].position_m, trail.vertices[1].position_m);
        }
    }
    let json = scene.to_json();
    assert_eq!(
        json["hands"]["left"]["trails"][0]["vertices"]
            .as_array()
            .unwrap()
            .len(),
        trails[0].vertices.len()
    );
}

#[test]
fn short_trails_survive_large_time_and_translation() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm) }
grip {}
trail { let short = line(z = 500mm, width = 20mm, duration = 1ms) }";
    let mut session = swing_session(source);
    finish(&mut session);
    set_swing(&mut session, 0.5);
    let original: Vec<_> = session.render_scene().hands[0].trails[0]
        .vertices
        .iter()
        .map(|v| v.position_m)
        .collect();
    let mut settings = *session.view_settings();
    settings.left.position_m[0] += 1_000_000.0;
    session.set_view_settings(settings).unwrap();
    let sample = session.sample_preview(3599.25);
    let trail = &sample["hands"]["left"]["trails"][0];
    assert!(!trail["indices"].as_array().unwrap().is_empty());
    let vertices = trail["vertices"].as_array().unwrap();
    assert_eq!(vertices.len(), original.len());
    for (vertex, reference) in vertices.iter().zip(original) {
        let position = &vertex["positionM"];
        assert!((position[0].as_f64().unwrap() - 1_000_000.0 - reference[0]).abs() < 1e-8);
        assert!((position[1].as_f64().unwrap() - reference[1]).abs() < 1e-6);
        assert!((position[2].as_f64().unwrap() - reference[2]).abs() < 1e-6);
    }
}

#[test]
fn stopping_discards_the_swing_and_preserves_the_base_pose() {
    let mut session = swing_session(TRAILS);
    finish(&mut session);
    let mut settings = *session.view_settings();
    settings.swing = Swing::playing(15.0, 0.125).unwrap();
    settings.left.rotation_deg[2] = 15.0;
    settings.left.speed_mps = 2.0;
    session.set_view_settings(settings).unwrap();

    let moving = session.render_scene();
    assert!(moving.hands[0].pose.rotation_deg[0] > 0.0);
    assert!(moving.hands[0].pose.speed_mps > 0.0);
    assert!(!moving.hands[0].trails.is_empty());

    assert_eq!(
        change_tempo(&mut session, TempoChange::Slower),
        Swing::Stopped
    );
    let scene = session.render_scene();
    assert_eq!(scene.hands[0].pose.rotation_deg, [0.0, 0.0, 15.0]);
    assert_eq!(scene.hands[0].pose.speed_mps, 0.0);
    assert!(scene.hands[0].trails.is_empty());

    let sample = session.sample_preview(0.25);
    assert_eq!(
        sample["hands"]["left"]["pose"]["rotationDeg"],
        json!([0.0, 0.0, 15.0])
    );
    assert_eq!(sample["hands"]["left"]["pose"]["speedMps"], 0.0);
    assert_eq!(sample["hands"]["left"]["trails"], json!([]));
}

#[test]
fn on_frame_uses_the_swing_tip_speed_and_trial_events() {
    let source = "blade { let body = box(10mm, 10mm, 1000mm).move(z = 500mm).onFrame {
    self.color(if events.noteCut.elapsed < 200ms { #00FF00 } else {
        if saber.speed > (13m / 1s) { #FF0000 } else { #000000 }
    })
} }
grip {}
trail {}";
    let mut session = swing_session(source);
    finish(&mut session);
    set_swing(&mut session, 0.0);
    let rest = session.render_scene();
    assert_eq!(rest.hands[0].meshes[0].frame_color_srgb, Some([0, 0, 0]));

    set_swing(&mut session, 0.25);
    let moving = session.render_scene();
    let color = moving.hands[0].meshes[0].frame_color_srgb.unwrap();
    assert_eq!(color, [255, 0, 0]);
    assert!(moving.hands[0].pose.speed_mps > 0.0);
    assert_eq!(
        moving.hands[0].pose.speed_mps,
        moving.hands[1].pose.speed_mps
    );

    session
        .shoot(FrameNotification::Cut {
            kind: FrameEvent::NoteCut,
            hand: FrameHand::Left,
        })
        .unwrap();
    let trial = session.render_scene();
    assert_eq!(trial.hands[0].meshes[0].frame_color_srgb, Some([0, 255, 0]));
    assert_eq!(trial.hands[1].meshes[0].frame_color_srgb, Some([255, 0, 0]));

    let mut settings = *session.view_settings();
    settings.swing.set_tempo(15.0).unwrap();
    session.set_view_settings(settings).unwrap();
    change_tempo(&mut session, TempoChange::Slower);
    let event_color =
        |time| session.sample_preview(time)["hands"]["left"]["frameColors"][0]["colorSrgb"].clone();
    assert_eq!(event_color(0.1), json!([0, 255, 0]));
    assert_eq!(event_color(0.25), json!([0, 0, 0]));
}

#[test]
fn tempo_changes_step_through_stop_and_preserve_phase_while_playing() {
    let mut session = swing_session(TRAILS);
    finish(&mut session);
    assert_eq!(
        session.view_settings().swing.json(),
        json!({"bpm": 120.0, "phase": 0.0})
    );
    for expected in [json!(60.0), json!(30.0), json!(15.0), Value::Null] {
        let state = change_tempo(&mut session, TempoChange::Slower).json();
        assert_eq!(state["bpm"], expected);
        if !state.is_null() {
            assert_eq!(state["phase"], 0.0);
        }
    }
    assert_eq!(
        change_tempo(&mut session, TempoChange::Slower),
        Swing::Stopped
    );
    for bpm in [15.0, 30.0] {
        assert_eq!(
            change_tempo(&mut session, TempoChange::Faster).json(),
            json!({"bpm": bpm, "phase": 0.25})
        );
    }
    let mut settings = *session.view_settings();
    settings.swing.set_tempo(20.0).unwrap();
    assert_eq!(settings.swing.json()["bpm"], 20.0);
    session.set_view_settings(settings).unwrap();
    assert_eq!(
        change_tempo(&mut session, TempoChange::Slower).json()["bpm"],
        15.0
    );
    let mut swing = session.view_settings().swing;
    for bpm in [14.9, f64::NAN, f64::INFINITY] {
        assert!(swing.set_tempo(bpm).is_err());
    }

    let before = session.snapshot().unwrap();
    assert_eq!(session.sample_preview(0.25)["timeS"], 0.25);
    assert_eq!(session.snapshot().unwrap(), before);

    for _ in 0..1100 {
        change_tempo(&mut session, TempoChange::Faster);
    }
    assert_eq!(
        session.view_settings().swing.json(),
        json!({"bpm": f64::MAX, "phase": 0.25})
    );
    let scene = session.render_scene();
    for hand in &scene.hands {
        assert!(hand.pose.speed_mps.is_finite());
        assert!(hand.pose.rotation_deg.into_iter().all(f64::is_finite));
        assert!(
            hand.trails
                .iter()
                .flat_map(|trail| &trail.vertices)
                .all(|vertex| vertex.position_m.into_iter().all(f64::is_finite))
        );
    }
    assert!(session.sample_preview(1e300)["hands"]["right"]["pose"]["speedMps"].is_number());
}

#[test]
fn playing_and_stopped_round_trip_through_session_toml() {
    let mut session = swing_session(EMPTY);
    let mut settings = *session.view_settings();
    settings.swing = Swing::playing(600.1, 0.375).unwrap();
    session.set_view_settings(settings).unwrap();

    let dump = session.snapshot().unwrap();
    assert!(dump.starts_with("format = \"scriptsaber-studio-state\"\nversion = 11\n"));
    assert!(dump.contains("[view.swing_playback]\nbpm = 600.1\nphase = 0.375"));
    let restored = Session::restore(&dump).unwrap();
    assert_eq!(*restored.view_settings(), *session.view_settings());
    assert_eq!(
        restored.view_settings().swing.json(),
        json!({"bpm": 600.1, "phase": 0.375})
    );
    assert!(Session::restore(&dump.replace("600.1", "15.0")).is_ok());
    assert!(Session::restore(&dump.replace("600.1", "14.9")).is_err());
    assert!(Session::restore(&dump.replace("0.375", "1.0")).is_err());

    settings.swing.set_tempo(15.0).unwrap();
    session.set_view_settings(settings).unwrap();
    assert_eq!(
        change_tempo(&mut session, TempoChange::Slower),
        Swing::Stopped
    );
    let stopped = session.snapshot().unwrap();
    assert!(!stopped.contains("swing_playback"));
    assert_eq!(
        Session::restore(&stopped).unwrap().view_settings().swing,
        Swing::Stopped
    );
}

#[test]
fn incomplete_previews_estimate_a_missing_blade_only_until_completion() {
    let source = b"blade { let body = box(10mm, 10mm, 10mm).move(z = -100mm) }
        grip { let handle = box(10mm, 10mm, 700mm).move(z = 100mm) }
        trail {}";
    let at = |stop| scriptsaber_lang::evaluate_geometry(source, stop).unwrap();
    let mut preview = at(0);
    assert!(preview.halt.is_none());
    assert_eq!(scriptsaber_authoring::blade_length(&preview), 1.0);
    preview = at(usize::MAX);
    assert_eq!(scriptsaber_authoring::blade_length(&preview), 0.0);
    preview
        .scene
        .meshes
        .retain(|m| m.kind != scriptsaber_model::MeshKind::Blade);
    preview.displayed_stop -= 1;
    assert!(close(scriptsaber_authoring::blade_length(&preview), 0.45));
}
