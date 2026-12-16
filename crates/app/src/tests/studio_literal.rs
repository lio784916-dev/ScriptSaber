use super::super::*;
use super::studio_support::{hit, input, reply, session, source_layout};
use scriptsaber_studio::test_support::text_left;
use scriptsaber_ui::{
    Modifiers,
    editor::{Editor, TEXT_ROW},
};
use scriptsaber_views::StudioAction;

const SOURCE: &str = "let size = 2mm + 3mm\nblade { let body = box(size, 4mm, 5mm) }\ngrip {} trail {}\nadjust { showTrail = false }";

fn setup() -> App {
    let mut app = App::new().unwrap();
    assert_eq!(reply(&mut app, "open", SOURCE)["ok"], true);
    app.step(0.).unwrap();
    app
}

fn at(app: &App, target: &str) -> [f32; 2] {
    let code = source_layout(app).slot(SlotId::CodeEditor);
    let studio = app.studio.as_ref().unwrap();
    let source = session(app).editor_source();
    let pos = source.find(target).unwrap();
    let display = studio.display_for_test();
    let row = display.row_at(pos, false);
    let x =
        text_left(code) + Editor::measure(&source[display.rows[row].start..pos], &app.atlas) + 2.;
    let y = code.top() + TEXT_ROW * (row as f32 + 0.5) - studio.scroll_for_test();
    let view = app.views[Pane::Main as usize];
    [x / view.width, y / view.height]
}

#[test]
fn particles_follow_literal_drafts_through_commit_and_cancel() {
    use super::preview_contract::draw;
    use scriptsaber_model::FrameHand::Right;

    let source = "let size = 2mm
blade { let body = box(size, 2mm, 1m) }
grip {} trail {}
particles {
    let dust = point(rate=0, lifetime=0.5s).onFrame {
        self.rate(4)
        self.color(#00FF00)
    }
}";
    for (finish, expected) in [(Key::Enter, "8mm"), (Key::Escape, "2mm")] {
        let mut app = App::new().unwrap();
        assert_eq!(reply(&mut app, "open", source)["ok"], true);
        app.step(0.).unwrap();
        let particles = |app: &mut App, phase| {
            draw(app, ContentKind::Preview, Right, 0.);
            app.step(0.5).unwrap();
            assert!(draw(app, ContentKind::Preview, Right, 0.) > 0, "{phase}");
        };
        particles(&mut app, "before editing");
        let before = app.preview_mesh(0).unwrap().vertices[0].position;
        let p = at(&app, "2mm");
        input(
            &mut app,
            [
                Input::Press(p),
                Input::Release(p),
                Input::Key(Key::EditValue),
            ],
        );
        assert!(session(&app).is_editing());
        particles(&mut app, "after starting the edit");
        input(&mut app, [Input::Text("8".into())]);
        assert_eq!(session(&app).current(), source);
        assert_ne!(app.preview_mesh(0).unwrap().vertices[0].position, before);
        particles(&mut app, "while displaying the changed value");
        input(&mut app, [Input::Key(finish)]);
        assert_eq!(session(&app).current(), source.replacen("2mm", expected, 1));
        particles(&mut app, "after finishing the edit");
    }
}

#[test]
fn f2_previews_are_one_transaction_and_invalid_input_does_not_commit() {
    let mut app = setup();
    let p = at(&app, "2mm");
    input(
        &mut app,
        [
            Input::Press(p),
            Input::Release(p),
            Input::Key(Key::EditValue),
            Input::Text("7".into()),
            Input::Text("8".into()),
        ],
    );
    let accepted = SOURCE.replace("2mm", "78mm");
    assert_eq!(session(&app).editor_source(), accepted);
    assert_eq!(session(&app).current(), SOURCE);
    assert_eq!(reply(&mut app, "save", "")["ok"], false);
    assert_eq!(reply(&mut app, "ai swing play", "")["ok"], false);
    let layout = source_layout(&app);
    let studio = app.studio.as_mut().unwrap();
    studio.begin_paste(42, scriptsaber_studio::Paste::Source);
    assert!(studio.complete_paste(42, Ok("discard"), &layout, &app.atlas));
    let next = at(&app, "3mm");
    input(
        &mut app,
        [
            Input::Text("x".into()),
            Input::Key(Key::Enter),
            Input::Press(next),
            Input::Release(next),
        ],
    );
    assert_eq!(session(&app).current(), SOURCE);
    assert_eq!(session(&app).editor_source(), accepted);
    input(
        &mut app,
        [
            Input::Key(Key::Backspace),
            Input::Press(next),
            Input::Release(next),
            Input::Text("9".into()),
        ],
    );
    assert_eq!(session(&app).current(), accepted);
    assert_eq!(
        session(&app).editor_source(),
        accepted.replace("3mm", "9mm")
    );
    input(&mut app, [Input::Key(Key::Escape), Input::Key(Key::Undo)]);
    assert_eq!(session(&app).current(), SOURCE);
    assert_eq!(session(&app).status()["canUndo"], false);
    for key in [Key::Escape, Key::Enter] {
        app.push_modified_input(
            Pane::Main,
            Input::Press(p),
            Modifiers {
                ctrl: true,
                shift: false,
            },
        )
        .unwrap();
        input(
            &mut app,
            [
                Input::Release(p),
                Input::Text("4".into()),
                Input::Key(Key::SelectAll),
                Input::Text("2".into()),
                Input::Key(key),
            ],
        );
        assert_eq!(session(&app).editor_source(), SOURCE);
        assert_eq!(session(&app).status()["canRedo"], true);
    }
    input(&mut app, [Input::Key(Key::Redo)]);
    assert_eq!(session(&app).current(), accepted);
    assert_eq!(reply(&mut app, "ai swing play", "")["ok"], true);
    assert_eq!(reply(&mut app, "save", "")["ok"], true);
}

#[test]
fn value_mode_locks_text_and_distinguishes_click_drag_and_boolean() {
    let mut app = setup();
    hit(&mut app, StudioAction::ValueMode);
    let p = at(&app, "2mm");
    input(
        &mut app,
        [
            Input::Text("discard".into()),
            Input::Press(p),
            Input::Release(p),
        ],
    );
    assert!(session(&app).is_editing());
    input(&mut app, [Input::Key(Key::Escape), Input::Press(p)]);
    let to = [p[0] + 80. / app.views[0].width, p[1]];
    for event in [Input::Move(to), Input::Release(to)] {
        app.push_modified_input(
            Pane::Main,
            event,
            Modifiers {
                ctrl: false,
                shift: true,
            },
        )
        .unwrap();
    }
    app.step(0.).unwrap();
    assert_eq!(session(&app).current(), SOURCE.replace("2mm", "2.1mm"));
    input(
        &mut app,
        [
            Input::Key(Key::Undo),
            Input::Press(p),
            Input::Move(to),
            Input::Key(Key::Escape),
            Input::Release(to),
        ],
    );
    assert_eq!(session(&app).current(), SOURCE);
    let flag = at(&app, "false");
    input(&mut app, [Input::Press(flag), Input::Release(flag)]);
    assert_eq!(
        session(&app).editor_source(),
        SOURCE.replace("false", "true")
    );
    input(
        &mut app,
        [Input::Key(Key::Enter), Input::Text("discard".into())],
    );
    assert_eq!(session(&app).current(), SOURCE.replace("false", "true"));
}

#[test]
fn split_editor_updates_main_preview_and_keeps_the_popover_on_rotation() {
    use super::support::{click_on_pane, pane_control, vr_app};
    let mut app = vr_app();
    let editor = Pane::Right;
    let tab = pane_control(&app, editor, UiAction::Page(Page::Source));
    click_on_pane(&mut app, editor, tab);
    for event in [
        Input::Key(Key::SelectAll),
        Input::Text(SOURCE.into()),
        Input::Key(Key::SelectAll),
        Input::Key(Key::Left),
    ] {
        app.push_input(editor, event).unwrap();
    }
    for _ in 0..SOURCE.find("2mm").unwrap() {
        app.push_input(editor, Input::Key(Key::Right)).unwrap();
    }
    app.push_input(editor, Input::Key(Key::EditValue)).unwrap();
    app.step(0.).unwrap();
    app.push_input(editor, Input::Text("12".into())).unwrap();
    let step = app.step(0.).unwrap();
    assert_ne!(step.flags & Pane::Main.flag(), 0);
    assert_ne!(step.flags & editor.flag(), 0);
    input(
        &mut app,
        [
            Input::Press([0.4, 0.55]),
            Input::Move([0.7, 0.55]),
            Input::Release([0.7, 0.55]),
            Input::Scroll {
                position: [0.5, 0.5],
                delta_y: 10.,
            },
        ],
    );
    assert_eq!(session(&app).editor_source(), SOURCE.replace("2mm", "12mm"));
    assert!(session(&app).is_editing());
    app.push_input(editor, Input::Key(Key::Escape)).unwrap();
    app.step(0.).unwrap();
    assert_eq!(session(&app).editor_source(), SOURCE);
}
