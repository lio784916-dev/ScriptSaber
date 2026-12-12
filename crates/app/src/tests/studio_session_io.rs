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
