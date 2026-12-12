use super::super::*;
use super::support::{PRISM, action, click_control, complete_action, has_glyph, viewer};
use scriptsaber_authoring::builtin_examples;
use scriptsaber_model::FrameHand;
use scriptsaber_ui::theme::THEME;

#[test]
fn load_state_rejects_legacy_and_unknown_settings() {
    let mut app = App::new().unwrap();
    for json in [
        br#"{"version":1,"scale":100}"#.as_slice(),
        br#"{"version":1,"adjustments":{}}"#,
        br#"{"version":1,"parts":[]}"#,
        br#"{"version":1,"label":"legacy"}"#,
        br#"{"version":2}"#,
    ] {
        assert!(matches!(
            app.load_state(json),
            Err(AppError::InvalidArgument)
        ));
    }
}

#[test]
fn load_state_rejects_invalid_swing_bpm() {
    let mut app = App::new().unwrap();
    for state in [
        br#"{"swing_bpm":14.99}"#.as_slice(),
        br#"{"swing_bpm":1e999}"#,
        br#"{"swing_bpm":null}"#,
    ] {
        assert_eq!(app.load_state(state), Err(AppError::InvalidArgument));
    }
    for bpm in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 14.99] {
        assert!(
            !Settings {
                swing_bpm: bpm,
                ..Settings::default()
            }
            .valid()
        );
    }
}

#[test]
fn settings_are_saved_only_on_confirmed_changes() {
    let mut app = App::new().unwrap();
    let default_id = builtin_examples()[0].id();
    assert!(app.next_action().is_none());
    app.load_state(br#"{"enabled":false}"#).unwrap();
    assert_eq!(
        viewer(&app)["settings"],
        serde_json::json!({
            "enabled": false, "language": "en", "version": 1,
            "selected": default_id, "events": [true, true, true, true, true],
            "swing_bpm": 15.0,
        })
    );
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .enabled,
        0
    );
    app.set_enabled(false).unwrap();
    app.select_source(&default_id).unwrap();
    assert!(app.next_action().is_none());

    app.set_host(HostKind::VrSolo);
    click_control(&mut app, UiAction::Enabled);
    let id = action(&mut app, ActionKind::SaveState).0;
    app.complete_io(id, IoResult::Failed, b"").unwrap();
    assert_eq!(app.status, "Could not save settings");
    let bounds = app.layout(Pane::Main).slot(SlotId::Status);
    app.step(0.0).unwrap();
    assert!(has_glyph(&mut app, bounds, 'C', THEME.text.small));
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .enabled,
        1
    );

    app.set_host(HostKind::Desktop);
    click_control(&mut app, UiAction::Language);
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["language"],
        "ja"
    );
    app.sync_catalog(br#"[{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.select_source("other").unwrap();
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["selected"],
        "other"
    );
    let (id, _) = action(&mut app, ActionKind::ReadSource);
    app.complete_io(id, IoResult::Success, PRISM).unwrap();

    assert!(app.next_action().is_none());
}

#[test]
fn source_reads_only_apply_to_the_current_selection() {
    let mut app = App::new().unwrap();
    app.sync_catalog(r#"[{"id":"a","name":"日本語の剣"},{"id":"b","name":"B"}]"#.as_bytes())
        .unwrap();
    click_control(&mut app, UiAction::OpenFolder);
    action(&mut app, ActionKind::ChooseFolder);
    app.select_source("a").unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    let (old, payload) = action(&mut app, ActionKind::ReadSource);
    assert_eq!(payload, b"a");
    app.select_source("b").unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    let new = action(&mut app, ActionKind::ReadSource).0;
    assert_eq!(
        app.complete_io(new, IoResult::Success, b"broken"),
        Err(AppError::InvalidSource)
    );
    app.complete_io(old, IoResult::Success, PRISM).unwrap();
    app.step(0.0).unwrap();
    assert_eq!(app.preview_scene().mesh_count, 0);

    app.select_source("b").unwrap();
    let retry = action(&mut app, ActionKind::ReadSource).0;
    app.complete_io(retry, IoResult::Success, PRISM).unwrap();
    app.step(0.0).unwrap();
    assert!(app.preview_scene().mesh_count > 0);
}

#[test]
fn unselected_invalid_catalog_source_does_not_overwrite_global_status() {
    let mut app = App::new().unwrap();
    let valid = include_bytes!("../../../lang/tests/fixtures/blade-and-grip.scriptsaber");
    app.sync_catalog(br#"[{"id":"valid","name":"Valid"},{"id":"broken","name":"Broken"}]"#)
        .unwrap();
    app.register_catalog_source("valid", valid).unwrap();
    app.select_source("valid").unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    let (read, _) = action(&mut app, ActionKind::ReadSource);
    app.complete_io(read, IoResult::Success, valid).unwrap();
    assert!(app.status.is_empty());

    assert_eq!(
        app.register_catalog_source("broken", b"on frame {}"),
        Err(AppError::InvalidSource)
    );
    assert!(app.status.is_empty());

    app.select_source("broken").unwrap();
    assert_eq!(
        app.register_catalog_source("broken", b"on frame {}"),
        Err(AppError::InvalidSource)
    );
    assert!(!app.status.is_empty());
}
