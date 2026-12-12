use super::super::*;
use super::studio_support::{
    SECTION, complete, open_source, session, source_layout, workspace_hit,
};
use crate::studio::test_support::text_left;
use crate::tests::support::{assert_resolved_ui, click_on_pane, pane_control, vr_app};
use scriptsaber_abi::HostKind;
use scriptsaber_ui::Viewport;
use scriptsaber_ui::editor::{FONT_SIZE, TEXT_ROW};
use scriptsaber_views::DisplayMode;
use scriptsaber_views::Language;
use scriptsaber_views::StudioAction;
use scriptsaber_views::{Page as WorkspacePage, UiAction as WorkspaceAction};
use serde_json::Value;

#[test]
fn source_editor_and_filename_fit_at_supported_sizes() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        let mesh_count = app
            .saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count;
        for (width, height) in [(960.0, 600.0), (1280.0, 720.0)] {
            app.set_viewport(
                Pane::Main,
                Viewport {
                    width,
                    height,
                    ..Viewport::default()
                },
            )
            .unwrap();
            for language in [Language::En, Language::Ja] {
                app.settings.language = language;
                open_source(&mut app);
                let layout = source_layout(&app);
                assert_resolved_ui(&app, &layout);
                assert!(layout.slot(SlotId::FileInput).width() >= 120.0);
                assert!(layout.slot(SlotId::CodeEditor).height() >= TEXT_ROW * 8.0);
                let controls = layout.slot(SlotId::SourcePreviewControls);
                assert!(controls.has_area());
                for action in [
                    StudioAction::StepStart,
                    StudioAction::StepBack,
                    StudioAction::StepNext,
                    StudioAction::StepEnd,
                ] {
                    let rect = layout.action_rect(UiAction::Studio(action)).unwrap();
                    assert_eq!(rect.intersect(controls), rect);
                }
                assert_eq!(
                    app.preview_scene().clip_rect,
                    layout.slot(SlotId::SourcePreviewContent).0
                );
                assert_eq!(app.preview_scene().mesh_count, mesh_count * 2);
                workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
            }
        }
    }
}

#[test]
fn vr_source_controls_fit_and_use_pane_local_input() {
    let mut app = vr_app();
    let tab = |app: &mut App, page| {
        let rect = pane_control(app, Pane::Right, WorkspaceAction::Page(page));
        click_on_pane(app, Pane::Right, rect)
    };
    let studio_layout = |app: &App, pane| app.layout(pane);
    let studio_click = |app: &mut App, pane, control| {
        let rect = app
            .layout(pane)
            .action_rect(UiAction::Studio(control))
            .unwrap();
        click_on_pane(app, pane, rect)
    };
    let right_input = |app: &mut App, events: Vec<Input>| {
        for event in events {
            app.push_input(Pane::Right, event).unwrap();
        }
        app.step(0.0).unwrap()
    };

    let full_preview = app.layout(Pane::Main).slot(SlotId::Preview);
    tab(&mut app, WorkspacePage::Source);
    assert!(app.layout(Pane::Main).slot(SlotId::Preview).height() < full_preview.height());
    let mut right = app.views[Pane::Right as usize];
    right.width += 8.0;
    app.set_viewport(Pane::Right, right).unwrap();
    assert_eq!(app.step(0.0).unwrap().flags, Pane::Right.flag());
    right.width -= 8.0;
    app.set_viewport(Pane::Right, right).unwrap();
    for language in [Language::En, Language::Ja] {
        app.settings.language = language;
        for pane in [Pane::Main, Pane::Right] {
            let layout = studio_layout(&app, pane);
            assert_resolved_ui(&app, &layout);
            let mut studio_controls = 0;
            for region in layout.hits() {
                let UiAction::Studio(action) = region.action else {
                    continue;
                };
                studio_controls += 1;
                assert_eq!(
                    matches!(
                        action,
                        StudioAction::StepStart
                            | StudioAction::StepBack
                            | StudioAction::StepNext
                            | StudioAction::StepEnd
                            | StudioAction::StepSource
                            | StudioAction::IsolateStep
                            | StudioAction::PreviewMode(_)
                    ),
                    pane == Pane::Main
                );
            }
            if pane == Pane::Main {
                assert_eq!(studio_controls, 7);
                assert_eq!(
                    app.preview_scene().clip_rect,
                    layout.slot(SlotId::SourcePreviewContent).0
                );
            } else {
                assert!(layout.slot(SlotId::FileInput).width() >= 120.0);
                assert!(layout.slot(SlotId::CodeEditor).height() >= 6.0 * TEXT_ROW);
            }
        }
    }

    let (_, steps, _) = session(&app).selected_step();
    for (control, expected) in [
        (StudioAction::StepStart, 0),
        (StudioAction::StepNext, 1),
        (StudioAction::StepBack, 0),
        (StudioAction::StepEnd, steps),
    ] {
        studio_click(&mut app, Pane::Main, control);
        assert_eq!(session(&app).selected_step().0, expected);
    }
    let before = app.preview_mesh(0).unwrap().vertices.clone();
    for event in [
        Input::Press([0.3, 0.5]),
        Input::Move([0.5, 0.5]),
        Input::Release([0.5, 0.5]),
    ] {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.step(0.0).unwrap();
    assert!(
        app.preview_mesh(0)
            .unwrap()
            .vertices
            .iter()
            .zip(before)
            .any(|(after, before)| after.position != before.position)
    );

    tab(&mut app, WorkspacePage::Adjustments);
    assert!(
        studio_layout(&app, Pane::Main)
            .hits()
            .iter()
            .all(|region| !matches!(region.action, UiAction::Studio(_)))
    );
    assert_eq!(app.layout(Pane::Main).slot(SlotId::Preview), full_preview);
    assert_eq!(app.preview_scene().studio, 0);
    tab(&mut app, WorkspacePage::Source);

    let original = session(&app).current().to_owned();
    let broken = "blade {\n    let shape = path2(0mm, 0mm).czzz\n}\ngrip {}\ntrail {}\n";
    right_input(
        &mut app,
        vec![
            Input::Key(Key::SelectAll),
            Input::Text(broken.into()),
            Input::FocusLost,
        ],
    );
    let layout = studio_layout(&app, Pane::Right);
    let studio = app.studio.as_ref().unwrap();
    assert!(!studio.editor_for_test().diagnostics.is_empty());
    studio_click(&mut app, Pane::Right, StudioAction::Diagnostic(0));
    let caret = broken.find("czzz").unwrap();
    let studio = app.studio.as_ref().unwrap();
    let (index, row) = studio
        .editor_for_test()
        .display
        .rows
        .iter()
        .enumerate()
        .rfind(|(_, row)| row.start <= caret)
        .unwrap();
    let x = text_left(layout.slot(SlotId::CodeEditor))
        + app.atlas.measure(&broken[row.start..caret], FONT_SIZE);
    let y = layout.slot(SlotId::CodeEditor).top() + (index as f32 + 0.5) * TEXT_ROW
        - studio.editor_for_test().scroll;
    let view = app.views[Pane::Right as usize];
    let pointer = [x / view.width, y / view.height];
    right_input(
        &mut app,
        vec![Input::Press(pointer), Input::Release(pointer)],
    );
    assert_eq!(session(&app).cursor_byte(), caret);
    let studio = app.studio.as_ref().unwrap();
    assert!(studio.editor_for_test().completion.is_some());
    studio_click(&mut app, Pane::Right, StudioAction::Candidate(0));
    assert_ne!(session(&app).current(), broken);

    right_input(&mut app, vec![Input::Preedit("編集中".into())]);
    for event in [
        Input::FocusLost,
        Input::Key(Key::Escape),
        Input::Text("wrong pane".into()),
    ] {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.push_input(Pane::Left, Input::FocusLost).unwrap();
    assert!(app.step(0.0).unwrap().text_focused);
    assert_eq!(
        app.studio.as_ref().unwrap().editor_for_test().composing,
        "編集中"
    );
    let edited = format!("{SECTION}// 右ペインで編集\n");
    right_input(
        &mut app,
        vec![
            Input::Preedit(String::new()),
            Input::Key(Key::SelectAll),
            Input::Text(edited.clone()),
        ],
    );
    assert_eq!(session(&app).current(), edited);
    studio_click(&mut app, Pane::Main, StudioAction::StepEnd);
    studio_click(&mut app, Pane::Main, StudioAction::StepBack);
    let stop = session(&app).selected_step().0;
    assert_eq!(app.preview_scene().visible, 0);
    studio_click(
        &mut app,
        Pane::Main,
        StudioAction::PreviewMode(DisplayMode::Preview),
    );
    assert_eq!(app.preview_scene().visible, 1);
    studio_click(
        &mut app,
        Pane::Main,
        StudioAction::PreviewMode(DisplayMode::Section),
    );
    assert_eq!(app.preview_scene().visible, 0);
    assert_eq!(session(&app).selected_step().0, stop);
    studio_click(&mut app, Pane::Right, StudioAction::Revert);
    assert_eq!(session(&app).current(), original);
    assert!(!app.studio.as_ref().unwrap().dirty());

    studio_click(&mut app, Pane::Right, StudioAction::File);
    let filename = format!("vr-{}", app.studio.as_ref().unwrap().filename());
    right_input(
        &mut app,
        vec![Input::Key(Key::Home), Input::Text("vr-".into())],
    );
    let editor = app.layout(Pane::Right).slot(SlotId::CodeEditor);
    click_on_pane(&mut app, Pane::Right, editor);
    right_input(
        &mut app,
        vec![Input::Key(Key::SelectAll), Input::Text(edited.clone())],
    );
    // A pointer event on Main between press and release must keep Right's Save capture.
    let layout = studio_layout(&app, Pane::Right);
    let save = layout
        .action_rect(UiAction::Studio(StudioAction::Save))
        .unwrap();
    let save = [
        (save.left() + save.right()) / (2.0 * view.width),
        (save.top() + save.bottom()) / (2.0 * view.height),
    ];
    app.push_input(Pane::Right, Input::Press(save)).unwrap();
    app.push_input(Pane::Main, Input::Move([0.5, 0.5])).unwrap();
    app.push_input(Pane::Right, Input::Release(save)).unwrap();
    app.step(0.0).unwrap();
    complete(
        &mut app,
        ActionKind::SaveSource,
        IoResult::Failed,
        b"Write failed",
    );
    assert_eq!(app.studio.as_ref().unwrap().status_text(), "Write failed");
    studio_click(&mut app, Pane::Right, StudioAction::Save);
    let saved = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["source"], edited);
    assert_eq!(saved["id"], filename);
    assert!(!app.studio.as_ref().unwrap().dirty());
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);

    let new = pane_control(&app, Pane::Right, WorkspaceAction::NewSource);
    click_on_pane(&mut app, Pane::Right, new);
    assert!(app.studio.as_ref().unwrap().standalone_name().is_some());
}
