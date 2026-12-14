use super::super::*;
use super::support::{
    WORKSPACE_SIZES, action, assert_folder_tabs, assert_resolved_ui, click, click_control,
    click_on_pane, complete_action, viewer_control,
};
use scriptsaber_ui::editor::TEXT_ROW;

#[test]
fn file_menu_dismisses_and_routes_only_its_items() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.load_state(br#"{"enabled":false}"#).unwrap();
        let file = viewer_control(&app, UiAction::FileMenu);
        assert!(
            app.layout(Pane::Main)
                .action_rect(UiAction::Enabled)
                .is_none()
        );
        click(&mut app, file);
        assert!(app.file_menu_open);
        let layout = app.layout(Pane::Main);
        assert_eq!(
            layout
                .slot(SlotId::Preview)
                .intersect(layout.slot(SlotId::FileMenu))
                .height(),
            0.0
        );
        let scene = app.preview_scene();
        assert_eq!(scene.visible, 1);
        assert_eq!(scene.clip_rect, layout.slot(SlotId::Preview).0);
        click(&mut app, file);
        assert!(!app.file_menu_open);

        click(&mut app, file);
        let events = viewer_control(&app, UiAction::Page(Page::Events));
        click(&mut app, events);
        assert!(!app.file_menu_open);
        assert_eq!(app.page, Page::Sabers);
        assert!(app.next_action().is_none());

        click_control(&mut app, UiAction::OpenFolder);
        assert!(!app.file_menu_open);
        let (id, payload) = action(&mut app, ActionKind::ChooseFolder);
        assert!(payload.is_empty());
        app.complete_io(id, IoResult::Canceled, &[]).unwrap();
        if host == HostKind::Web {
            click(&mut app, file);
            assert!(
                app.layout(Pane::Main)
                    .action_rect(UiAction::Language)
                    .is_none()
            );
            click(&mut app, file);
            let mut reply = serde_json::Value::Null;
            app.studio_command("language ja", "", |value| {
                reply = value;
                true
            });
            assert_eq!(reply["ok"], true);
            assert_eq!(reply["result"]["language"], "ja");
            let settings = complete_action(&mut app, ActionKind::SaveState);
            assert_eq!(settings["language"], "ja");
            assert_eq!(settings["enabled"], false);
            let mut nosave_reply = serde_json::Value::Null;
            app.studio_command("language en nosave", "", |value| {
                nosave_reply = value;
                true
            });
            assert_eq!(nosave_reply["ok"], true);
            assert!(app.settings.language == Language::En);
            assert!(app.next_action().is_none());
        } else {
            click_control(&mut app, UiAction::Language);
            let settings = complete_action(&mut app, ActionKind::SaveState);
            assert_eq!(settings["language"], "ja");
            assert_eq!(settings["enabled"], false);
            assert!(!app.file_menu_open);
        }
    }
}

#[test]
fn ai_modes_fit_the_workspace_and_follow_host_visibility() {
    use scriptsaber_views::AiAction;

    let mut app = App::new().unwrap();
    for (width, height) in WORKSPACE_SIZES {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
        for language in [Language::En, Language::Ja] {
            app.settings.language = language;
            app.set_host(HostKind::Desktop);
            click_control(&mut app, UiAction::Page(Page::Ai));
            click_control(&mut app, UiAction::Ai(AiAction::Chat));
            let chat = app.layout(Pane::Main);
            assert_resolved_ui(&app, &chat);
            assert_folder_tabs(&chat, &Page::ALL);
            assert!(chat.slot(SlotId::AiCommand).height() >= 3.0 * TEXT_ROW);
            assert!(chat.slot(SlotId::AiResult).height() >= 3.0 * TEXT_ROW);
            assert!(chat.slot(SlotId::AiCommand).bottom() < chat.slot(SlotId::AiResult).top());

            click_control(&mut app, UiAction::Ai(AiAction::Agent));
            let agent = app.layout(Pane::Main);
            assert_resolved_ui(&app, &agent);
            for slot in [SlotId::AiRequest, SlotId::AiPrompt, SlotId::AiActivity] {
                assert!(agent.slot(slot).height() >= TEXT_ROW);
            }
            assert!(!agent.slot(SlotId::AiCommand).has_area());

            app.set_host(HostKind::Web);
            let web = app.layout(Pane::Main);
            assert_eq!(web.page, Page::Ai);
            assert!(web.slot(SlotId::AiCommand).has_area());
            for action in [AiAction::Chat, AiAction::Agent] {
                assert!(web.action_rect(UiAction::Ai(action)).is_none());
            }
            assert_resolved_ui(&app, &web);
        }
    }
    app.set_host(HostKind::Vr);
    assert_eq!(app.page, Page::Source);
    let vr = app.layout(Pane::Right);
    assert_eq!(
        vr.hits()
            .iter()
            .filter(|hit| matches!(hit.action, UiAction::Page(_)))
            .count(),
        4
    );
    assert!(vr.action_rect(UiAction::Page(Page::Ai)).is_none());
    app.set_host(HostKind::VrSolo);
    app.set_page(Page::Ai);
    assert_eq!(app.page, Page::Sabers);
}

#[test]
fn ai_commands_reveal_studio_only_for_screen_changing_operations() {
    const SOURCE: &str = "blade { let body = box(10mm, 10mm, 1m) } grip {} trail {}";
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command, source| {
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{command}: {reply}");
            true
        });
        app.step(0.0).unwrap();
    };
    assert_eq!(app.page, Page::Sabers);
    for command in ["ai get", "ai diagnostics", "ai bounds", "ai complete 1 1"] {
        let before = app.viewer_json().unwrap();
        run(&mut app, command, "");
        assert_eq!(app.viewer_json().unwrap(), before, "{command}");
        assert_eq!(app.preview_scene().studio, 0);
    }

    for (page, command, source) in [
        (Page::Sabers, "ai write", SOURCE),
        (Page::Adjustments, "ai step 0", ""),
        (Page::Events, "ai rotate 30", ""),
        (Page::Sabers, "ai swing play 60 advance 0.25", ""),
        (Page::Adjustments, "ai event note-cut", ""),
        (Page::Events, "ai combo 5", ""),
        (Page::Sabers, "ai capture step 1 view iso", ""),
        (Page::Adjustments, "ai new Trial", ""),
        (Page::Events, "ai save Trial", ""),
    ] {
        app.set_page(page);
        run(&mut app, command, source);
        assert_eq!(app.page, Page::Ai, "{command}");
        assert_eq!(app.preview_scene().studio, 1, "{command}");
    }
    assert_eq!(
        complete_action(&mut app, ActionKind::SaveState)["swing_bpm"],
        60.0
    );
    let pending = app.next_action().unwrap();
    assert_eq!(pending.kind, ActionKind::SaveSource);
    let id = pending.id;
    app.take_action();
    app.complete_io(id, IoResult::Success, &[]).unwrap();
    assert_eq!(app.page, Page::Ai);
    assert_eq!(app.settings.selected, "Trial.scriptsaber");

    app.set_page(Page::Source);
    run(&mut app, "ai write", SOURCE);
    assert_eq!(app.page, Page::Source);
    app.set_page(Page::Ai);
    run(&mut app, "ai step last", "");
    assert_eq!(app.page, Page::Ai);
}

#[test]
fn chat_input_accepts_ime_selection_navigation_and_clipboard_paste() {
    use scriptsaber_views::AiAction;

    let mut app = App::new().unwrap();
    app.set_host(HostKind::Web);
    click_control(&mut app, UiAction::Page(Page::Ai));
    let input = viewer_control(&app, UiAction::Ai(AiAction::Command));
    assert!(click_on_pane(&mut app, Pane::Main, input).text_focused);
    for event in [
        Input::Preedit("にほん".into()),
        Input::Text("日本語\n".into()),
        Input::Text("gex".into()),
        Input::Key(Key::Left),
        Input::Key(Key::Delete),
        Input::Text("tt".into()),
        Input::Key(Key::Backspace),
        Input::Key(Key::Up),
        Input::Key(Key::Down),
        Input::Key(Key::SelectAll),
        Input::Key(Key::Copy),
    ] {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.step(0.0).unwrap();
    let copied = app.next_action().unwrap();
    assert_eq!(copied.kind, ActionKind::WriteClipboard);
    assert_eq!(copied.payload, "日本語\nget".as_bytes());
    let id = copied.id;
    app.take_action();
    app.complete_io(id, IoResult::Success, &[]).unwrap();

    app.push_input(Pane::Main, Input::Key(Key::Paste)).unwrap();
    app.step(0.0).unwrap();
    let read = app.next_action().unwrap();
    assert_eq!(read.kind, ActionKind::ReadClipboard);
    let id = read.id;
    app.take_action();
    app.complete_io(id, IoResult::Success, b"combo 17").unwrap();
    assert!(app.next_action().is_none());
    click_control(&mut app, UiAction::Ai(AiAction::Run));
    assert_eq!(
        complete_action(&mut app, ActionKind::WriteClipboard)["combo"],
        17
    );
    click_control(&mut app, UiAction::Ai(AiAction::Clear));
    click_control(&mut app, UiAction::Ai(AiAction::Run));
    assert!(complete_action(&mut app, ActionKind::WriteClipboard)["error"].is_string());
}
