use super::super::*;
use super::support::{PRISM, action, click_control, complete_action, has_glyph, viewer};
use scriptsaber_authoring::builtin_examples;
use scriptsaber_model::FrameHand;
use scriptsaber_ui::theme::THEME;

#[test]
fn direct_source_save_has_no_edit_origin() {
    for host in [
        HostKind::Web,
        HostKind::Desktop,
        HostKind::Vr,
        HostKind::VrSolo,
    ] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        let id = "custom.scriptsaber";
        app.save_source(id, b"draft").unwrap();
        let request = complete_action(&mut app, ActionKind::SaveSource);
        let mut expected = serde_json::json!({ "id": id, "source": "draft" });
        if host == HostKind::Web {
            expected["intent"] = "create".into();
        }
        assert_eq!(request, expected);
    }
}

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
        app.complete_io(new, IoResult::Success, &vec![0; IO_LIMIT + 1]),
        Err(AppError::InvalidArgument)
    );
    assert_eq!(
        app.complete_io(new, IoResult::Success, b"broken"),
        Err(AppError::InvalidSource)
    );
    assert_eq!(
        app.complete_io(new, IoResult::Success, PRISM),
        Err(AppError::NotFound)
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
fn loading_a_source_does_not_hide_a_failed_settings_write() {
    let mut app = App::new().unwrap();
    app.sync_catalog(br#"[{"id":"a","name":"A"}]"#).unwrap();
    app.select_source("a").unwrap();
    let id = action(&mut app, ActionKind::SaveState).0;
    app.complete_io(id, IoResult::Failed, b"Disk full").unwrap();
    let id = action(&mut app, ActionKind::ReadSource).0;
    app.complete_io(id, IoResult::Success, PRISM).unwrap();
    assert_eq!(app.status, "Disk full");
    app.set_enabled(false).unwrap();
    complete_action(&mut app, ActionKind::SaveState);
    assert_eq!(app.status, "Settings saved");
}

#[test]
fn language_reply_requires_a_free_save_slot_only_for_a_persisted_change() {
    use super::studio_support::reply;
    let mut app = App::new().unwrap();
    for _ in 0..127 {
        app.actions
            .request(ActionKind::ReadClipboard, Vec::new())
            .unwrap();
    }
    app.studio_command("language ja", "", |_| false);
    assert_eq!(app.actions.len(), 127);
    assert_eq!(reply(&mut app, "language ja", "")["ok"], true);
    assert_eq!(app.actions.len(), 128);
    assert_eq!(reply(&mut app, "language en", "")["ok"], false);
    assert_eq!(viewer(&app)["settings"]["language"], "ja");
    assert_eq!(reply(&mut app, "language ja", "")["ok"], true);
    assert_eq!(reply(&mut app, "language en nosave", "")["ok"], true);
    assert_eq!(viewer(&app)["settings"]["language"], "en");
}

#[test]
fn shrinking_catalog_invalidates_row_input_even_when_read_queue_is_full() {
    for (pending, in_flight) in [(127, 0), (128, 0), (65, 63), (0, 128)] {
        let mut app = App::new().unwrap();
        app.set_viewport(
            Pane::Main,
            Viewport {
                width: 1600.0,
                height: 1300.0,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
        app.sync_catalog(br#"[{"id":"a","name":"A"},{"id":"b","name":"B"}]"#)
            .unwrap();
        let row = app.catalog.index("b").unwrap();
        click_control(&mut app, UiAction::Catalog(row));
        assert_eq!(app.catalog_focus, Some(row));
        complete_action(&mut app, ActionKind::SaveState);
        let (read, _) = action(&mut app, ActionKind::ReadSource);
        app.complete_io(read, IoResult::Failed, b"failed").unwrap();

        let saves: Vec<_> = (0..pending + in_flight)
            .map(|_| app.save_source("trial", b"").unwrap())
            .collect();
        for _ in 0..in_flight {
            app.take_action();
        }
        let smaller = br#"[{"id":"b","name":"B"}]"#;
        let full = saves.len() == scriptsaber_abi::MAX_PENDING_ACTIONS;
        let result = app.sync_catalog(smaller);
        if full {
            assert_eq!(result, Err(AppError::InvalidState));
        } else {
            result.unwrap();
        }
        assert_eq!(app.catalog.entries.len(), row);
        app.push_input(Pane::Main, Input::Key(Key::Enter)).unwrap();
        app.step(0.0).unwrap();
        assert_eq!(app.settings.selected, "b");
        assert_eq!(app.catalog_focus, None);
        assert_eq!(app.pointers[Pane::Main as usize].hover, None);
        app.push_input(Pane::Main, Input::Key(Key::Down)).unwrap();
        app.step(0.0).unwrap();
        assert_eq!(app.catalog_focus, Some(0));

        for (index, id) in saves.into_iter().enumerate() {
            if index >= in_flight {
                assert_eq!(action(&mut app, ActionKind::SaveSource).0, id);
            }
            app.complete_io(id, IoResult::Success, b"").unwrap();
        }
        if full {
            app.sync_catalog(smaller).unwrap();
        }
        let (read, id) = action(&mut app, ActionKind::ReadSource);
        assert_eq!(id, b"b");
        app.complete_io(read, IoResult::Success, PRISM).unwrap();
        app.step(0.0).unwrap();
        assert!(app.preview_scene().mesh_count > 0);
        assert!(app.next_action().is_none());
    }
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
