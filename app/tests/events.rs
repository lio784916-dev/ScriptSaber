use scriptsaber_app::authoring::{CommandOutput, Session};
use serde_json::{Value, json};

const SOURCE: &str = r#"
blade {
    let body = box(20mm, 20mm, 700mm).onFrame {
        let tint = match events.latest() {
            noteCut => events.noteCut.count / 4,
            wrongHand => (events.wrongDirection.elapsed / 1s).clamp(0.25, 0.5),
            fullCombo => events.combo / 4,
            _ => 0,
        }
        self.color(mix(#000000, #FFFFFF, tint))
    }
}
grip {}
trail {}
"#;

fn command(session: &mut Session, name: &str, args: &str) -> Value {
    let mut json = Value::Null;
    assert!(
        session
            .execute(name, args, |output| {
                if let CommandOutput::Json(value) = output {
                    json = value;
                }
                Ok(())
            })
            .unwrap()
    );
    json
}

fn color(frame: &Value, hand: &str, kind: &str) -> Value {
    frame["hands"][hand][kind][0][if kind == "meshes" {
        "frameColorSrgb"
    } else {
        "colorSrgb"
    }]
    .clone()
}

#[test]
fn events_are_atomic_session_inputs_and_seek_independently_of_swing() {
    let mut session = Session::new("events.scriptsaber", SOURCE).unwrap();
    session
        .step(Some(session.steps().entries().count()), |_| Ok(()))
        .unwrap();
    assert_eq!(command(&mut session, "tempo", "get"), Value::Null);
    let rows = r#"[
        {"timeS":0,"kind":"noteCut","hand":"left"},
        {"timeS":1,"kind":"wrongDirection","hand":"right"},
        {"timeS":1,"kind":"wrongHand","hand":"right"},
        {"timeS":1.5,"kind":"combo","count":3},
        {"timeS":2,"kind":"fullCombo"},
        {"timeS":2,"kind":"noteCut","hand":"left"}
    ]"#;
    assert_eq!(
        command(&mut session, "events", &format!("replace {rows}"))
            .as_array()
            .unwrap()
            .len(),
        6
    );
    let get = command(&mut session, "events", "get");
    for invalid in [
        r#"[{"timeS":-1,"kind":"fullCombo"}]"#,
        r#"[{"timeS":1,"kind":"fullCombo","hand":"left"}]"#,
        r#"[{"timeS":1,"kind":"noteCut"}]"#,
        r#"[{"timeS":1,"kind":"miss","hand":"left"}]"#,
        r#"[{"timeS":1,"kind":"combo","count":4294967296}]"#,
        r#"[{"timeS":2,"kind":"fullCombo"},{"timeS":1,"kind":"fullCombo"}]"#,
    ] {
        assert!(
            session
                .execute("events", &format!("replace {invalid}"), |_| Ok(()))
                .is_err()
        );
        assert_eq!(command(&mut session, "events", "get"), get);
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
    assert_eq!(command(&mut restored, "events", "get"), get);
    assert_eq!(restored.sample_preview(2.0), final_frame);
    assert_eq!(command(&mut restored, "events", "clear"), json!([]));
    assert_eq!(
        color(&restored.sample_preview(2.0), "left", "frameColors"),
        json!([0, 0, 0])
    );
    assert_eq!(restored.current(), SOURCE);
}

#[test]
fn part_events_replay_each_notification_at_the_same_time_and_survive_session_restore() {
    let source = r#"
blade {
    event hundred = when events.combo == 100
    let body = box(20mm, 20mm, 700mm).onFrame {
        self.color(if hundred.count == 2 { #112233 } else {
            if hundred.count == 1 { #445566 } else { #000000 }
        })
    }
}
grip {}
trail {}
"#;
    let mut session = Session::new("pulse.scriptsaber", source).unwrap();
    session.step(Some(1), |_| Ok(())).unwrap();
    command(
        &mut session,
        "events",
        concat!(
            "replace [",
            r#"{"timeS":1,"kind":"combo","count":99},"#,
            r#"{"timeS":1,"kind":"combo","count":100},"#,
            r#"{"timeS":1,"kind":"combo","count":101},"#,
            r#"{"timeS":2,"kind":"combo","count":100}]"#,
        ),
    );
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
