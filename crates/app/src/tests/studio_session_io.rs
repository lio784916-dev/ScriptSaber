use super::super::*;
use super::studio_support::{
    SECTION, click, complete, hit, input, open_source, right_pose, session, workspace_hit,
};
use scriptsaber_authoring::NEW_SOURCE_TEMPLATE;
use scriptsaber_authoring::Session;
use scriptsaber_model::{FrameEvent, FrameNotification};
use scriptsaber_ui::Viewport;
use scriptsaber_views::StudioAction;
use scriptsaber_views::{Page as WorkspacePage, UiAction as WorkspaceAction};
use serde_json::Value;

fn file_menu(app: &mut App, action: UiAction) {
    workspace_hit(app, UiAction::FileMenu);
    workspace_hit(app, action);
}

#[test]
fn importing_a_playing_session_saves_its_tempo() {
    use scriptsaber_views::TempoChange::{Faster, Slower};
    let mut app = App::new().unwrap();
    open_source(&mut app);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    file_menu(&mut app, UiAction::ExportSession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &snapshot,
    );
    assert_eq!(app.swing.bpm(), Some(30.0));
    let saved = complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["swing_bpm"],
        30.0
    );
}

#[test]
fn importing_a_session_restores_its_trial_event_clock() {
    use scriptsaber_views::TempoChange::{Faster, Slower};
    const SOURCE: &str = r#"blade {
    event pulse = when events.noteCut.elapsed == 0ms
    let body = box(10mm, 10mm, 1000mm).move(z = 500mm).onFrame {
        self.color(if pulse.count > 1 { #FF0000 } else {
            if pulse.elapsed < 300ms { #FFFFFF } else { #112233 }
        })
    }
}
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 1m, duration = 100ms) }
"#;

    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SOURCE.into())],
    );
    hit(&mut app, StudioAction::StepEnd);
    let color = |app: &App| app.preview_mesh(1).unwrap().info.color;
    let base = scriptsaber_preview::rgb([0x11, 0x22, 0x33]);
    let glow = scriptsaber_preview::rgb([0xFF; 3]);
    assert_eq!(right_pose(&app), (0.0, 0.0));
    assert_eq!(color(&app), base);
    let studio = app.studio.as_mut().unwrap();
    studio
        .session_for_test_mut()
        .shoot(FrameNotification::Combo(1))
        .unwrap();
    studio
        .session_for_test_mut()
        .shoot(FrameNotification::Cut {
            hand: FrameHand::Right,
            kind: FrameEvent::NoteCut,
        })
        .unwrap();
    studio.invalidate_preview();
    app.step(0.0).unwrap();
    assert_eq!(color(&app), glow);
    app.step(0.15).unwrap();
    assert_eq!(right_pose(&app), (0.0, 0.0));
    assert_eq!(color(&app), glow);

    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    assert_eq!(session(&app).combo(), 1);
    assert_eq!(color(&app), glow);
    let pose = right_pose(&app);
    assert_eq!(app.preview_scene().trail_count, 0);
    file_menu(&mut app, UiAction::ExportSession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    app.step(0.5).unwrap();
    assert_eq!(color(&app), base);
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &snapshot,
    );
    assert_eq!(right_pose(&app), pose);
    assert_eq!(session(&app).combo(), 1);
    assert_eq!(color(&app), glow);
    app.step(0.149).unwrap();
    assert_eq!(color(&app), glow);
    assert!(app.step(0.002).unwrap().flags & 2 != 0);
    assert_eq!(color(&app), base);
    assert_eq!(right_pose(&app), pose);
    assert_eq!(app.preview_scene().trail_count, 0);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    app.step(0.5).unwrap();
    assert_eq!(color(&app), base);
    assert_eq!(session(&app).combo(), 1);
}

#[test]
fn compact_studio_shares_validated_state_and_applies_a_saved_builtin_copy_on_success() {
    let mut app = App::new().unwrap();
    let original_mesh_count = app
        .saber(crate::ContentKind::Active, FrameHand::Right)
        .mesh_count;
    app.set_viewport(
        Pane::Main,
        Viewport {
            ..app.views[Pane::Main as usize]
        },
    )
    .unwrap();
    open_source(&mut app);
    let source = format!("// {}\n{SECTION}", "日本語".repeat(300));
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(source.clone())],
    );
    file_menu(&mut app, UiAction::ExportSession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        b"invalid TOML",
    );
    assert_eq!(
        app.studio.as_ref().unwrap().session_for_test().current(),
        source
    );
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SECTION.into())],
    );
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Ai));
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &snapshot,
    );
    assert_eq!(
        app.studio.as_ref().unwrap().session_for_test().current(),
        source
    );
    hit(&mut app, StudioAction::Save);
    let saving = app.layout(Pane::Main);
    assert!(saving.action_rect(UiAction::NewSource).is_none());
    for mode in scriptsaber_views::DisplayMode::ALL {
        assert!(
            saving
                .action_rect(UiAction::Studio(StudioAction::PreviewMode(mode)))
                .is_none()
        );
    }
    for action in [
        StudioAction::StepStart,
        StudioAction::StepNext,
        StudioAction::StepBack,
        StudioAction::StepEnd,
        StudioAction::StepSource,
    ] {
        assert!(saving.action_rect(UiAction::Studio(action)).is_none());
    }
    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text("queued after save".into()),
        ],
    );
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count,
        original_mesh_count
    );
    complete(
        &mut app,
        ActionKind::SaveSource,
        IoResult::Failed,
        b"write failed",
    );
    assert_eq!(
        app.studio.as_ref().unwrap().session_for_test().current(),
        source
    );
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count,
        original_mesh_count
    );
    hit(&mut app, StudioAction::Save);
    let payload = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
    let saved: Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(saved["source"], source);
    assert_eq!(app.page, WorkspacePage::Source);
    assert!(!app.studio.as_ref().unwrap().dirty());
    assert_eq!(app.settings.selected, saved["id"].as_str().unwrap());
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count,
        1
    );
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
}

#[test]
fn late_copy_does_not_report_to_a_replacement_studio() {
    let mut app = App::new().unwrap();
    open_source(&mut app);
    app.export_session();
    let id = app.next_action().unwrap().id;
    app.take_action();
    assert_eq!(
        super::studio_support::reply(&mut app, "open", SECTION)["ok"],
        true
    );
    let status = |app: &App| {
        app.studio
            .as_ref()
            .unwrap()
            .view_model(app.settings.language, app.host, true)
            .status
    };
    let original = status(&app);
    app.complete_io(id, IoResult::Failed, b"old copy failed")
        .unwrap();
    assert_eq!(status(&app), original);
    app.export_session();
    complete(
        &mut app,
        ActionKind::WriteClipboard,
        IoResult::Failed,
        b"new copy failed",
    );
    assert!(status(&app).contains("new copy failed"));
}

#[test]
fn web_draft_keeps_its_update_base_across_catalog_refresh_until_revert() {
    check_web_draft_base(false);
}

#[test]
fn web_adjusted_draft_compares_with_parent_until_revert() {
    check_web_draft_base(true);
}

fn check_web_draft_base(adjusted: bool) {
    let mut app = App::new().unwrap();
    app.set_host(HostKind::Web);
    let other = app.settings.selected.clone();
    let id = "X.scriptsaber";
    let latest = format!("// v2\n{SECTION}");
    app.sync_catalog(br#"[{"id":"X.scriptsaber","name":"X"}]"#)
        .unwrap();
    let select = |app: &mut App, source: &str| {
        app.register_catalog_source(id, source.as_bytes()).unwrap();
        app.select_source(id).unwrap();
        complete(app, ActionKind::SaveState, IoResult::Success, &[]);
        complete(
            app,
            ActionKind::ReadSource,
            IoResult::Success,
            source.as_bytes(),
        );
        open_source(app);
    };
    let edit = |app: &mut App| {
        input(
            app,
            [
                Input::Key(Key::SelectAll),
                Input::Text(format!("// draft\n{SECTION}")),
            ],
        );
    };
    let save = |app: &mut App, base: &str, result| {
        hit(app, StudioAction::Save);
        let bytes = complete(app, ActionKind::SaveSource, result, &[]);
        let request: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(request["intent"], "update");
        assert_eq!(request["base"], base);
    };
    let derived = adjusted.then(|| {
        app.register_catalog_source(id, SECTION.as_bytes()).unwrap();
        let parent = app.known_work(id).unwrap();
        let cid = &parent.content_id;
        let source = format!("meta {{\"adjustedFrom\":\"{cid}\"}}\n{SECTION}");
        app.register_adjusted_source(cid, source.as_bytes())
            .unwrap();
        source
    });
    select(&mut app, SECTION);
    assert_eq!(
        session(&app).current(),
        derived.as_deref().unwrap_or(SECTION)
    );
    edit(&mut app);
    if let Some(derived_source) = derived.as_deref() {
        file_menu(&mut app, UiAction::ExportSession);
        let initial_snapshot =
            complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
        // Another tab promotes the adjusted derivative text to become the parent file.
        let mut reloaded = App::new().unwrap();
        reloaded.set_host(HostKind::Web);
        reloaded
            .sync_catalog(br#"[{"id":"X.scriptsaber","name":"X"}]"#)
            .unwrap();
        select(&mut reloaded, derived_source);
        file_menu(&mut reloaded, UiAction::ImportSession);
        complete(
            &mut reloaded,
            ActionKind::ReadClipboard,
            IoResult::Success,
            &initial_snapshot,
        );
        assert!(reloaded.studio.as_ref().unwrap().origin().is_empty());
        hit(&mut reloaded, StudioAction::Save);
        assert!(reloaded.next_action().is_none());
        assert!(
            reloaded
                .studio
                .as_ref()
                .unwrap()
                .view_model(reloaded.settings.language, reloaded.host, true)
                .status
                .contains("already exists")
        );
        // Restoring into a fresh session without a prior Studio still reverts to the derived text.
        let mut fresh_adjusted = App::new().unwrap();
        fresh_adjusted.set_host(HostKind::Web);
        file_menu(&mut fresh_adjusted, UiAction::ImportSession);
        complete(
            &mut fresh_adjusted,
            ActionKind::ReadClipboard,
            IoResult::Success,
            &initial_snapshot,
        );
        assert!(fresh_adjusted.studio.as_ref().unwrap().dirty());
        hit(&mut fresh_adjusted, StudioAction::Revert);
        assert_eq!(session(&fresh_adjusted).current(), derived_source);
    }
    save(&mut app, SECTION, IoResult::Failed);
    app.select_source(&other).unwrap();
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    select(&mut app, &latest);
    assert!(session(&app).current().starts_with("// draft"));
    save(&mut app, SECTION, IoResult::Failed);
    // Editing the draft back to the original base text A over newer catalog B must remain dirty
    // across a session TOML round-trip and survive switching away and back.
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SECTION.into())],
    );
    assert!(app.studio.as_ref().unwrap().dirty());
    file_menu(&mut app, UiAction::ExportSession);
    let base_text_snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    // Restoring into a fresh App (no previous Studio) preserves dirty state and reverts to B.
    let mut fresh = App::new().unwrap();
    fresh.set_host(HostKind::Web);
    file_menu(&mut fresh, UiAction::ImportSession);
    complete(
        &mut fresh,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &base_text_snapshot,
    );
    assert_eq!(session(&fresh).current(), SECTION);
    assert!(fresh.studio.as_ref().unwrap().dirty());
    assert!(fresh.source_replacement_error().is_some());
    hit(&mut fresh, StudioAction::Revert);
    assert_eq!(session(&fresh).current(), latest);
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &base_text_snapshot,
    );
    assert_eq!(session(&app).current(), SECTION);
    assert!(app.studio.as_ref().unwrap().dirty());
    app.select_source(&other).unwrap();
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    select(&mut app, &latest);
    assert_eq!(session(&app).current(), SECTION);
    assert!(app.studio.as_ref().unwrap().dirty());
    edit(&mut app);
    file_menu(&mut app, UiAction::ExportSession);
    let stale_snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    hit(&mut app, StudioAction::Revert);
    assert_eq!(session(&app).current(), latest);
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &stale_snapshot,
    );
    assert!(session(&app).current().starts_with("// draft"));
    assert!(app.studio.as_ref().unwrap().origin().is_empty());
    hit(&mut app, StudioAction::Save);
    assert!(app.next_action().is_none());
    assert!(
        app.studio
            .as_ref()
            .unwrap()
            .view_model(app.settings.language, app.host, true)
            .status
            .contains("already exists")
    );
    hit(&mut app, StudioAction::Revert);
    app.select_source(&other).unwrap();
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    select(&mut app, &latest);
    assert_eq!(session(&app).current(), latest);
    edit(&mut app);
    save(&mut app, &latest, IoResult::Success);
}

#[test]
fn unsaved_source_drafts_survive_switches_and_revert_to_saved_text() {
    let mut app = App::new().unwrap();
    let first = app.settings.selected.clone();
    open_source(&mut app);
    let broken = "blade { // 下書き";
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(broken.into())],
    );
    let source_status = |app: &App| {
        let state: Value = serde_json::from_slice(&app.viewer_json().unwrap()).unwrap();
        state["source"].clone()
    };
    assert_eq!(source_status(&app)["dirty"], true);
    assert!(source_status(&app)["diagnostics"].as_u64().unwrap() > 0);
    assert!(app.next_action().is_none());
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    open_source(&mut app);
    assert_eq!(session(&app).current(), broken);
    app.sync_catalog(br#"[{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.register_catalog_source("other", SECTION.as_bytes())
        .unwrap();
    app.select_source("other").unwrap();
    open_source(&mut app);
    assert_eq!(source_status(&app)["dirty"], false);
    app.select_source(&first).unwrap();
    open_source(&mut app);
    assert_eq!(session(&app).current(), broken);
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Adjustments));
    let row = app
        .layout(Pane::Main)
        .action_rect(UiAction::Edit(1))
        .unwrap();
    click(&mut app, row);
    let saved = app.assembly.work.as_ref().unwrap().source.clone();
    assert!(std::str::from_utf8(&saved).unwrap().contains("adjust {"));
    open_source(&mut app);
    assert_eq!(session(&app).current(), broken);
    hit(&mut app, StudioAction::Revert);
    assert_eq!(session(&app).current().as_bytes(), saved.as_ref());
    assert_eq!(source_status(&app)["dirty"], false);
    assert!(!app.drafts.contains_key(&first));
}

#[test]
fn new_source_uses_a_separate_workspace_and_keeps_the_work_draft() {
    let mut app = App::new().unwrap();
    let original_id = app.settings.selected.clone();
    open_source(&mut app);
    let original = session(&app).current_source();
    let edited = format!("// unsaved work draft\n{original}");
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(edited.clone())],
    );
    workspace_hit(&mut app, WorkspaceAction::NewSource);
    assert_eq!(session(&app).current(), NEW_SOURCE_TEMPLATE);
    assert_ne!(session(&app).current(), edited);
    assert!(app.studio.as_ref().unwrap().origin().is_empty());
    assert!(app.next_action().is_none());

    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    let layout = app.layout(Pane::Main);
    let index = app.catalog.index(&original_id).unwrap();
    click(
        &mut app,
        layout.action_rect(UiAction::Catalog(index)).unwrap(),
    );
    open_source(&mut app);
    assert_eq!(session(&app).current(), edited);
    assert!(app.next_action().is_none());
}

#[test]
fn new_source_keeps_edits_and_undo_until_explicit_revert() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        let original = app.settings.selected.clone();
        let row = app.catalog.index(&original).unwrap();
        let other = usize::from(row == 0);
        open_source(&mut app);
        let existing = format!("// existing\n{}", session(&app).current());
        input(
            &mut app,
            [Input::Key(Key::SelectAll), Input::Text(existing.clone())],
        );
        workspace_hit(&mut app, UiAction::Page(Page::Sabers));
        workspace_hit(&mut app, UiAction::Catalog(row));
        open_source(&mut app);
        assert_eq!(session(&app).current(), existing);
        workspace_hit(&mut app, UiAction::NewSource);
        let edited = format!("// new\n{NEW_SOURCE_TEMPLATE}");
        input(
            &mut app,
            [Input::Key(Key::SelectAll), Input::Text(edited.clone())],
        );
        workspace_hit(&mut app, UiAction::NewSource);
        for target in [None, Some(row), Some(other)] {
            workspace_hit(&mut app, UiAction::Page(Page::Sabers));
            if let Some(index) = target {
                workspace_hit(&mut app, UiAction::Catalog(index));
            }
            open_source(&mut app);
            assert_eq!(session(&app).current(), edited, "{host:?} {target:?}");
            assert!(app.studio.as_ref().unwrap().dirty());
            assert_eq!(app.settings.selected, original);
            assert_eq!(app.drafts.len(), 1);
            assert!(app.drafts.contains_key(&original));
            assert!(app.next_action().is_none());
        }
        input(&mut app, [Input::Key(Key::Undo)]);
        assert_eq!(session(&app).current(), NEW_SOURCE_TEMPLATE);
        input(&mut app, [Input::Key(Key::Redo)]);
        assert_eq!(session(&app).current(), edited);
        hit(&mut app, StudioAction::Revert);
        app.select_source(&original).unwrap();
        open_source(&mut app);
        assert_eq!(session(&app).current(), existing);
    }
}

#[test]
fn new_source_unlocks_selection_only_after_save_success() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        let original = app.settings.selected.clone();
        let row = app.catalog.index(&original).unwrap();
        open_source(&mut app);
        workspace_hit(&mut app, UiAction::NewSource);
        let edited = format!("// new\n{NEW_SOURCE_TEMPLATE}");
        input(
            &mut app,
            [Input::Key(Key::SelectAll), Input::Text(edited.clone())],
        );
        let name = app.studio.as_ref().unwrap().filename().to_owned();
        for result in [IoResult::Failed, IoResult::Canceled, IoResult::Success] {
            hit(&mut app, StudioAction::Save);
            workspace_hit(&mut app, UiAction::Page(Page::Sabers));
            workspace_hit(&mut app, UiAction::Catalog(row));
            assert_eq!(app.status, "Wait for the source save to complete");
            let bytes = complete(&mut app, ActionKind::SaveSource, result, &[]);
            let payload: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(payload["id"], name);
            assert_eq!(payload["source"], edited);
            if host == HostKind::Web {
                assert_eq!(payload["intent"], "create");
            } else {
                assert!(payload.get("intent").is_none());
            }
            if result != IoResult::Success {
                workspace_hit(&mut app, UiAction::Catalog(row));
                assert_eq!(app.status, "Save or revert the current new source first");
                assert_eq!(app.settings.selected, original);
                assert!(app.next_action().is_none());
            }
            open_source(&mut app);
            assert_eq!(session(&app).current(), edited);
            assert_eq!(
                app.studio.as_ref().unwrap().dirty(),
                result != IoResult::Success
            );
            assert!(app.drafts.is_empty());
        }
        assert_eq!(app.settings.selected, name);
        complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
        app.select_source(&original).unwrap();
        assert_eq!(app.settings.selected, original);
        for _ in 1..scriptsaber_abi::MAX_PENDING_ACTIONS {
            app.save_source("trial", b"").unwrap();
        }
        workspace_hit(&mut app, UiAction::Page(Page::Sabers));
        workspace_hit(&mut app, UiAction::Catalog(usize::from(row == 0)));
        assert_eq!(app.status, "Too many pending requests");
    }
}

#[test]
fn file_menu_exports_the_current_saber_before_a_studio_tab_is_open() {
    let mut app = App::new().unwrap();
    assert!(app.studio.is_none());
    file_menu(&mut app, UiAction::ExportSession);
    let bytes = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    let exported = Session::restore(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(app.page, Page::Sabers);
    assert_eq!(exported.current(), session(&app).current());
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &bytes,
    );
    assert_eq!(app.page, Page::Source);
    assert_eq!(exported.selected_step(), session(&app).selected_step());
    assert_eq!(exported.current(), session(&app).current());
}
