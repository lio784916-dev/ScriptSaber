use super::super::*;
use super::studio_support::{SECTION, click, hit, input, open_source, session, source_layout};
use scriptsaber_studio::test_support::{section_point, text_left};
use scriptsaber_ui::editor::TEXT_ROW;
use scriptsaber_ui::painter::Rect;
use scriptsaber_views::DisplayMode;
use scriptsaber_views::Language;
use scriptsaber_views::StudioAction;

#[test]
fn section_drag_edits_only_its_literal_axis_and_undo_restores_the_source() {
    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SECTION.into())],
    );
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    let studio = app.studio.as_ref().unwrap();
    let layout = source_layout(&app);
    let section = studio.session_for_test().scene().section.as_ref().unwrap();
    let [x, y] = section_point(
        layout.slot(SlotId::SourcePreviewContent),
        section,
        section.handles[0].position_m,
    );
    let from = [
        x / app.views[Pane::Main as usize].width,
        y / app.views[Pane::Main as usize].height,
    ];
    let to = [
        (x + 24.0) / app.views[Pane::Main as usize].width,
        (y + 24.0) / app.views[Pane::Main as usize].height,
    ];
    input(
        &mut app,
        [Input::Press(from), Input::Move(to), Input::Release(to)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert!(
        studio
            .session_for_test()
            .current()
            .contains("path2(fixed, -")
    );
    assert_eq!(
        studio
            .session_for_test()
            .scene()
            .section
            .as_ref()
            .unwrap()
            .handles[0]
            .position_m[0],
        0.0
    );
    hit(&mut app, StudioAction::Undo);
    assert_eq!(
        app.studio.as_ref().unwrap().session_for_test().current(),
        SECTION
    );
}

#[test]
fn studio_shows_an_open_rz_profile_and_drags_its_literals_at_the_lathe_step() {
    const SOURCE: &str = "blade {
        let profile = path2(5mm, -10mm).lineTo(8mm, 0mm).lineTo(3mm, 15mm)
        let body = profile.lathe(segments = 8)
    }
    grip {}
    trail {}";
    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SOURCE.into())],
    );
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    let selected = session(&app).scene().section.as_ref().unwrap();
    assert_eq!(selected.plane.axes(), ['R', 'Z']);
    assert!(!selected.closed);

    hit(&mut app, StudioAction::StepEnd);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(
        studio
            .session_for_test()
            .selected_operation()
            .unwrap()
            .operation,
        "lathe"
    );
    assert_eq!(studio.display_mode_for_test(), DisplayMode::Preview);
    assert_ne!(app.preview_scene().visible, 0);
    for (language, caption) in [(Language::En, "RZ section"), (Language::Ja, "RZ 断面")] {
        app.settings.language = language;
        assert!(
            source_layout(&app)
                .labels()
                .any(|(text, ..)| text == caption)
        );
    }
    hit(&mut app, StudioAction::PreviewMode(DisplayMode::Section));
    let scene = session(&app).render_scene();
    let section = scene.section.unwrap();
    assert_eq!(section.plane, scriptsaber_lang::SectionPlane::Rz);
    assert!(!section.closed);
    assert_eq!(section.points_m.len(), 3);
    assert_eq!(section.handles.len(), 3);
    assert_eq!(
        scene
            .section_provenance
            .iter()
            .map(|op| op.step.operation.as_str())
            .collect::<Vec<_>>(),
        ["path2", "lineTo", "lineTo"]
    );
    assert_eq!(session(&app).scene().meshes[0].creation_stop, 4);
    let [x, y] = section_point(
        source_layout(&app).slot(SlotId::SourcePreviewContent),
        section,
        section.handles[1].position_m,
    );
    let viewport = &app.views[Pane::Main as usize];
    let from = [x / viewport.width, y / viewport.height];
    let to = [(x + 12.0) / viewport.width, (y - 12.0) / viewport.height];
    input(
        &mut app,
        [Input::Press(from), Input::Move(to), Input::Release(to)],
    );

    let section = session(&app).scene().section.as_ref().unwrap();
    let [radius, z] = section.handles[1].position_m;
    assert!(radius > 0.008 && z > 0.0, "{radius}, {z}");
    assert_eq!(section.points_m[1], [radius, z]);
    assert!(
        session(&app).scene().meshes[0]
            .positions_m
            .contains(&[radius, 0.0, z])
    );
    hit(&mut app, StudioAction::Undo);
    assert_eq!(session(&app).current(), SOURCE);
}

#[test]
fn section_drag_rejects_save_and_preserves_stationary_axes_and_redo() {
    use super::studio_support::reply;
    let mut app = App::new().unwrap();
    let source = SECTION.replace("path2(fixed, 0mm)", "path2(1.2345mm, 0mm)");
    assert_eq!(reply(&mut app, "open", &source)["ok"], true);
    app.step(0.0).unwrap();
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    let section = session(&app).scene().section.as_ref().unwrap();
    let [x, y] = section_point(
        source_layout(&app).slot(SlotId::SourcePreviewContent),
        section,
        section.handles[0].position_m,
    );
    let viewport = app.views[Pane::Main as usize];
    let from = [x / viewport.width, y / viewport.height];
    let to = [from[0], (y + 20.0) / viewport.height];
    let layout = source_layout(&app);
    app.studio
        .as_mut()
        .unwrap()
        .begin_paste(42, scriptsaber_studio::Paste::Source);
    input(&mut app, [Input::Press(from), Input::Move(to)]);
    let studio = app.studio.as_mut().unwrap();
    assert!(studio.is_dragging());
    assert!(!studio.complete_paste(42, Ok("discard"), &layout, &app.atlas));
    studio.begin_paste(43, scriptsaber_studio::Paste::Source);
    assert!(studio.complete_paste(43, Ok("discard"), &layout, &app.atlas));
    assert_eq!(reply(&mut app, "ai swing play", "")["ok"], false);
    assert_eq!(reply(&mut app, "save", "")["ok"], false);
    assert!(app.next_action().is_none());
    input(&mut app, [Input::Release(to)]);
    let changed = session(&app).current().to_owned();
    assert!(changed.contains("path2(1.2345mm, -"), "{changed}");
    hit(&mut app, StudioAction::Undo);
    let revision = session(&app).revision();
    input(
        &mut app,
        [Input::Press(from), Input::Move(to), Input::Release(from)],
    );
    assert_eq!(session(&app).current(), source);
    assert_eq!(session(&app).revision(), revision);
    hit(&mut app, StudioAction::Redo);
    assert_eq!(session(&app).current(), changed);
    hit(&mut app, StudioAction::Undo);
    input(&mut app, [Input::Press(from), Input::Move(to)]);
    assert!(app.studio.as_ref().unwrap().is_dragging());
    assert_eq!(reply(&mut app, "step 0", "")["ok"], true);
    assert!(!app.studio.as_ref().unwrap().is_dragging());
    input(&mut app, [Input::Release(to)]);
    assert_eq!(session(&app).current(), source);
    assert_eq!(reply(&mut app, "save", "")["ok"], true);
}

#[test]
fn clicking_a_path_line_in_section_mode_selects_its_operation() {
    let mut app = App::new().unwrap();
    app.studio_command("open", SECTION, |_| true);
    app.step(0.0).unwrap();
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    let code = source_layout(&app).slot(SlotId::CodeEditor);
    let studio = app.studio.as_ref().unwrap();
    let (index, _) = studio
        .display_for_test()
        .rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.number == Some(3))
        .unwrap();
    let y = code.top() + TEXT_ROW * (index as f32 + 0.5) - studio.scroll_for_test();
    let rect = Rect::new(
        text_left(code) + 10.0,
        y - 1.0,
        text_left(code) + 12.0,
        y + 1.0,
    );
    click(&mut app, rect);
    assert_eq!(
        session(&app).selected_operation().unwrap().operation,
        "close"
    );
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode_for_test(),
        DisplayMode::Section
    );
    assert!(session(&app).scene().section.is_some());
}

#[test]
fn pending_paste_save_and_ai_observe_the_session_without_a_pointer() {
    use super::studio_support::reply;
    let mut app = App::new().unwrap();
    assert_eq!(reply(&mut app, "open", SECTION)["ok"], true);
    app.step(0.0).unwrap();
    let layout = source_layout(&app);
    let studio = app.studio.as_mut().unwrap();
    studio.begin_paste(42, scriptsaber_studio::Paste::Source);
    let session_mut = studio.session_for_test_mut();
    let mut key = session_mut
        .begin_range(session_mut.revision(), 0..0)
        .unwrap();
    session_mut
        .preview_range(&mut key, "// candidate\n".into())
        .unwrap();
    assert!(!studio.is_dragging());
    assert!(studio.complete_paste(42, Ok("discard"), &layout, &app.atlas));
    assert_eq!(reply(&mut app, "save", "")["ok"], false);
    assert_eq!(reply(&mut app, "ai swing play", "")["ok"], false);
    assert_eq!(session(&app).current(), SECTION);
    app.studio
        .as_mut()
        .unwrap()
        .session_for_test_mut()
        .cancel_edit(key)
        .unwrap();
    assert_eq!(reply(&mut app, "ai swing play", "")["ok"], true);
    assert_eq!(reply(&mut app, "save", "")["ok"], true);
}
