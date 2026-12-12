use super::super::*;
use super::studio_support::{complete, hit, input, open_source, session, source_layout};
use crate::studio::test_support::text_left;
use scriptsaber_ui::Viewport;
use scriptsaber_ui::editor::TEXT_ROW;
use scriptsaber_views::DisplayMode;
use scriptsaber_views::Language;
use scriptsaber_views::StudioAction;

#[test]
fn geometry_steps_follow_the_displayed_scene_and_scroll_to_the_wrapped_operation() {
    let mut app = App::new().unwrap();
    let viewport = Viewport {
        width: 960.0,
        height: 600.0,

        dpi_scale: 1.0,
    };
    app.set_viewport(Pane::Main, viewport).unwrap();
    open_source(&mut app);
    let gap = "    // 日本語\n".repeat(13);
    let outline = "longOutlineName".repeat(6);
    let text = format!(
        "blade {{\n{gap}    let {outline} = path2(\n        0mm,\n        0mm\n    ).lineTo(10mm, 0mm).lineTo(0mm, 10mm).close()\n{gap}    let body = {outline}.extrude(\n        700mm\n    ).move(z = 100mm)\n    delete body\n    let visible = box(1mm, 1mm, 10mm)\n}}\ngrip {{}}\ntrail {{\n{gap}    let ribbon = plane(bottom = 0mm, top = 700mm, duration = 260ms)\n}}\n"
    );
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(text.clone())],
    );

    let assert_operation = |app: &App, name: &str, section: bool| {
        let studio = app.studio.as_ref().unwrap();
        let operation = studio.session_for_test().selected_operation().unwrap();
        assert_eq!(
            operation.operation,
            name,
            "{}",
            studio.session_for_test().status()
        );
        let mode = if section {
            DisplayMode::Section
        } else {
            DisplayMode::Preview
        };
        assert_eq!(studio.display_mode_for_test(), mode);
        let layout = source_layout(app);
        assert_eq!(
            app.preview_scene().visible,
            u32::from(!section && layout.slot(SlotId::Preview).height() > 0.0)
        );
        {
            let index = studio
                .editor_for_test()
                .display
                .rows
                .iter()
                .rposition(|row| row.start <= operation.name_span.start)
                .unwrap();
            let top = index as f32 * TEXT_ROW - studio.editor_for_test().scroll;
            assert!(top >= 0.0 && top + TEXT_ROW <= layout.slot(SlotId::CodeEditor).height());
        }
    };
    hit(&mut app, StudioAction::StepStart);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.editor_for_test().scroll, 0.0);
    assert_eq!(studio.display_mode_for_test(), DisplayMode::Preview);
    let code = source_layout(&app).slot(SlotId::CodeEditor);
    let point = [
        text_left(code) / app.views[Pane::Main as usize].width,
        (code.top() + 8.0) / app.views[Pane::Main as usize].height,
    ];
    input(
        &mut app,
        [
            Input::Press(point),
            Input::Release(point),
            Input::Select(Direction::Right),
        ],
    );
    let selected = app
        .studio
        .as_ref()
        .unwrap()
        .editor_for_test()
        .range(session(&app));

    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "path2", true);
    let studio = app.studio.as_ref().unwrap();
    let (stop, steps, _) = studio.session_for_test().selected_step();
    let operation = studio.session_for_test().selected_operation().unwrap();
    for (language, line) in [
        (Language::En, format!("line {}", operation.line)),
        (Language::Ja, format!("{} 行", operation.line)),
    ] {
        assert_eq!(
            studio.step_caption_for_test(language),
            format!("{stop}/{steps} · {line} · path2 blade.{outline}")
        );
    }
    assert_eq!(
        app.studio
            .as_ref()
            .unwrap()
            .editor_for_test()
            .range(session(&app)),
        selected
    );
    assert_eq!(
        app.studio.as_ref().unwrap().focus_for_test(),
        Some(StudioAction::Source)
    );
    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "lineTo", true);

    hit(&mut app, StudioAction::StepEnd);
    assert_operation(&app, "let", false);
    let scroll = app.studio.as_ref().unwrap().editor_for_test().scroll;
    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(
        app.studio.as_ref().unwrap().editor_for_test().scroll,
        scroll
    );
    for (name, section) in [
        ("box", false),
        ("delete", false),
        ("move", false),
        ("extrude", false),
        ("close", true),
    ] {
        hit(&mut app, StudioAction::StepBack);
        assert_operation(&app, name, section);
    }
    let invalid = format!("blade {{\n    delete missing\n}}\n{gap}");
    input(&mut app, [Input::Key(Key::SelectAll), Input::Text(invalid)]);
    assert!(session(&app).selected_step().2);
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(app.studio.as_ref().unwrap().editor_for_test().scroll, 0.0);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode_for_test(),
        DisplayMode::Preview
    );

    input(&mut app, [Input::Key(Key::SelectAll), Input::Text(text)]);
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "path2", true);
    hit(&mut app, StudioAction::StepEnd);
    hit(&mut app, StudioAction::StepSource);
    assert_operation(&app, "let", false);
}

#[test]
fn clicking_the_bottom_code_row_after_step_follow_places_the_caret_on_the_operation() {
    let mut app = App::new().unwrap();
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 1280.0,
            height: 820.0,

            dpi_scale: 1.25,
        },
    )
    .unwrap();
    open_source(&mut app);
    let gap = "    // before the section\n".repeat(20);
    let text = format!(
        "blade {{
{gap}    let shape = path2(
        0mm, 0mm
    ).lineTo(10mm, 0mm).lineTo(0mm, 10mm).close()
    let body = shape.extrude(700mm).move(z = 30mm)
    delete body
    let visible = box(1mm, 1mm, 10mm)
}}
grip {{}} trail {{}}
"
    );
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Key(Key::Paste)],
    );
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        text.as_bytes(),
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 30);

    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode_for_test(),
        DisplayMode::Section
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 30);

    let code = source_layout(&app).slot(SlotId::CodeEditor);
    let point = [
        (text_left(code) + 4.0) / app.views[Pane::Main as usize].width,
        (code.bottom() - TEXT_ROW * 0.5) / app.views[Pane::Main as usize].height,
    ];
    input(&mut app, [Input::Press(point), Input::Release(point)]);
    assert_eq!(session(&app).status()["cursor"]["line"], 22);

    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode_for_test(),
        DisplayMode::Preview
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 22);
}
