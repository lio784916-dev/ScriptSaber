use scriptsaber_authoring::Session;
use serde_json::{Value, json};

const SOURCE: &str = include_str!("fixtures/event-clock.scriptsaber");

fn color(frame: &Value, hand: &str, kind: &str) -> Value {
    frame["hands"][hand][kind][0][if kind == "meshes" {
        "frameColorSrgb"
    } else {
        "colorSrgb"
    }]
    .clone()
}

#[test]
fn single_shots_only_publish_restorable_notifications() {
    use scriptsaber_model::{FrameEvent, FrameHand, FrameNotification};

    let mut session = Session::new("trial.scriptsaber", SOURCE).unwrap();
    for kind in [FrameEvent::None, FrameEvent::FullCombo] {
        let invalid = FrameNotification::Cut {
            kind,
            hand: FrameHand::Right,
        };
        assert!(
            session
                .shoot_with(invalid, || panic!("published invalid event"))
                .is_err()
        );
        assert_eq!(session.events(), json!([]));
    }
    session.shoot(FrameNotification::FullCombo).unwrap();
    let restored = Session::restore(&session.snapshot().unwrap()).unwrap();
    assert_eq!(restored.events(), session.events());
}

#[test]
fn events_are_atomic_session_inputs_and_seek_independently_of_swing() {
    let mut session = Session::new("events.scriptsaber", SOURCE).unwrap();
    session
        .step(Some(session.steps().entries().count()), |_| Ok(()))
        .unwrap();
    assert_eq!(session.view_settings().swing.json(), Value::Null);
    let rows = r#"[
        {"timeS":0,"kind":"noteCut","hand":"left"},
        {"timeS":1,"kind":"wrongDirection","hand":"right"},
        {"timeS":1,"kind":"wrongHand","hand":"right"},
        {"timeS":1.5,"kind":"combo","count":3},
        {"timeS":2,"kind":"fullCombo"},
        {"timeS":2,"kind":"noteCut","hand":"left"}
    ]"#;
    session.replace_events(rows).unwrap();
    let events = session.events();
    assert_eq!(events.as_array().unwrap().len(), 6);
    for invalid in [
        r#"[{"timeS":-1,"kind":"fullCombo"}]"#,
        r#"[{"timeS":1,"kind":"fullCombo","hand":"left"}]"#,
        r#"[{"timeS":1,"kind":"noteCut"}]"#,
        r#"[{"timeS":1,"kind":"miss","hand":"left"}]"#,
        r#"[{"timeS":1,"kind":"combo","count":4294967296}]"#,
        r#"[{"timeS":2,"kind":"fullCombo"},{"timeS":1,"kind":"fullCombo"}]"#,
    ] {
        assert!(session.replace_events(invalid).is_err());
        assert_eq!(session.events(), events);
    }
    let scene = session.render_scene().to_json();
    let final_frame = session.sample_preview(2.0);
    assert_eq!(color(&scene, "left", "meshes"), json!([64, 64, 64]));
    assert_eq!(color(&scene, "right", "meshes"), json!([0, 0, 0]));
    for hand in ["left", "right"] {
        assert_eq!(
            color(&final_frame, hand, "frameColors"),
            json!([191, 191, 191])
        );
        assert_eq!(
            color(&session.sample_preview(-0.5), hand, "frameColors"),
            json!([0, 0, 0])
        );
    }
    let middle = session.sample_preview(1.5);
    assert_eq!(color(&middle, "left", "frameColors"), json!([64, 64, 64]));
    assert_eq!(
        color(&middle, "right", "frameColors"),
        json!([128, 128, 128])
    );
    assert_eq!(
        color(&session.sample_preview(1.0), "right", "frameColors"),
        json!([64, 64, 64])
    );
    let rewind = session.sample_preview(0.0);
    assert_eq!(color(&rewind, "left", "frameColors"), json!([64, 64, 64]));
    assert_eq!(color(&rewind, "right", "frameColors"), json!([0, 0, 0]));
    assert_eq!(session.sample_preview(2.0), final_frame);

    let snapshot = session.snapshot().unwrap();
    let mut restored = Session::restore(&snapshot).unwrap();
    assert_eq!(restored.events(), events);
    assert_eq!(restored.sample_preview(2.0), final_frame);
    restored.clear_events();
    assert_eq!(restored.events(), json!([]));
    assert_eq!(
        color(&restored.sample_preview(2.0), "left", "frameColors"),
        json!([0, 0, 0])
    );
    assert_eq!(restored.current(), SOURCE);
}

#[test]
fn part_events_replay_each_notification_at_the_same_time_and_survive_session_restore() {
    let source = include_str!("fixtures/part-events.scriptsaber");
    let mut session = Session::new("pulse.scriptsaber", source).unwrap();
    session.step(Some(1), |_| Ok(())).unwrap();
    session
        .replace_events(
            r#"[
            {"timeS":1,"kind":"combo","count":99},
            {"timeS":1,"kind":"combo","count":100},
            {"timeS":1,"kind":"combo","count":101},
            {"timeS":2,"kind":"combo","count":100}
        ]"#,
        )
        .unwrap();
    let restored = Session::restore(&session.snapshot().unwrap()).unwrap();
    for (time, expected) in [
        (0.5, json!([0, 0, 0])),
        (1.0, json!([0x44, 0x55, 0x66])),
        (2.0, json!([0x11, 0x22, 0x33])),
        (0.5, json!([0, 0, 0])),
    ] {
        assert_eq!(
            color(&restored.sample_preview(time), "right", "frameColors"),
            expected
        );
    }
}
