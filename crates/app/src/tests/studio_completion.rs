use super::super::*;
use super::studio_support::{complete, hit, input, open_source, session, source_layout};
use crate::studio::test_support::text_left;
use scriptsaber_abi::HostKind;
use scriptsaber_ui::Viewport;
use scriptsaber_ui::editor::{FONT_SIZE, TEXT_ROW};
use scriptsaber_views::Language;
use scriptsaber_views::StudioAction;

#[test]
fn automatic_completion_selects_candidates_only_after_typing_on_wrapped_rows() {
    let mut app = App::new().unwrap();
    let viewport = Viewport {
        width: 960.0,
        height: 600.0,

        dpi_scale: 1.0,
    };
    app.set_viewport(Pane::Main, viewport).unwrap();
    open_source(&mut app);
    let layout = source_layout(&app);
    let text = "\u{feff}// 日本語\nblade {\n    let shape = path2(0mm, 0mm).lineTo(10mm, 0mm).czzz\n}\ngrip {}\ntrail {}\n";
    let caret = text.find("czzz").unwrap();
    let x = text_left(layout.slot(SlotId::CodeEditor));
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(text.into())],
    );
    let set_caret = |app: &mut App| {
        let studio = app.studio.as_ref().unwrap();
        let (index, row) = studio
            .editor_for_test()
            .display
            .rows
            .iter()
            .enumerate()
            .rfind(|(_, row)| row.start <= caret)
            .unwrap();
        assert!(row.number.is_none());
        let offset = app.atlas.measure(&text[row.start..caret], FONT_SIZE);
        let position = [
            x / viewport.width,
            (layout.slot(SlotId::CodeEditor).top() + 8.0) / viewport.height,
        ];
        let delta_y = (index as f32 - 1.0) * TEXT_ROW - studio.editor_for_test().scroll;
        input(app, [Input::Scroll { position, delta_y }]);
        let studio = app.studio.as_ref().unwrap();
        let point = [
            (x + offset) / viewport.width,
            (layout.slot(SlotId::CodeEditor).top() + (index as f32 + 0.5) * TEXT_ROW
                - studio.editor_for_test().scroll)
                / viewport.height,
        ];
        input(app, [Input::Press(point), Input::Release(point)]);
        assert_eq!(session(app).cursor_byte(), caret);
    };
    let completion_state = |app: &App| {
        let source = app.studio.as_ref().unwrap().editor_for_test();
        let count = source
            .completion
            .as_ref()
            .map_or(0, |completion| completion.candidates.len());
        (
            count,
            source.keyboard_completion.then_some(source.candidate),
        )
    };
    let hints = |app: &App, language, host| {
        app.studio
            .as_ref()
            .unwrap()
            .shortcut_hints_for_test(language, host)
            .collect::<Vec<_>>()
    };
    set_caret(&mut app);
    assert_eq!(completion_state(&app), (4, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Web),
        ["Ctrl+Space Select a suggestion", "Esc Close"]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Desktop),
        ["Ctrl+Space 候補を選ぶ", "Esc 閉じる"]
    );
    input(&mut app, [Input::Key(Key::Escape)]);
    set_caret(&mut app);
    assert_eq!(completion_state(&app), (0, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Web),
        [
            "Ctrl+Space Complete",
            "Ctrl/Cmd+Z/Y Undo/Redo",
            "Ctrl/Cmd+A Select all"
        ]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Vr),
        [
            "Ctrl+Space 補完",
            "Ctrl+Z/Y 取り消し/やり直し",
            "Ctrl+A 全選択"
        ]
    );
    input(&mut app, [Input::Key(Key::Right)]);
    assert_eq!(completion_state(&app), (2, None));
    input(&mut app, [Input::Select(Direction::Right)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Left)]);
    assert_eq!(completion_state(&app), (2, None));
    input(
        &mut app,
        [Input::Preedit("仮".into()), Input::Key(Key::Enter)],
    );
    assert_eq!(completion_state(&app), (0, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop),
        ["Esc Cancel composition"]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Web),
        ["Esc 変換取り消し"]
    );
    assert_eq!(session(&app).current(), text);
    input(&mut app, [Input::Preedit(String::new())]);
    assert_eq!(completion_state(&app), (2, None));

    set_caret(&mut app);
    input(
        &mut app,
        [Input::Key(Key::Backspace), Input::Key(Key::Paste)],
    );
    complete(&mut app, ActionKind::ReadClipboard, IoResult::Success, b".");
    assert_eq!(session(&app).current(), text);
    assert_eq!(completion_state(&app), (4, None));
    input(&mut app, [Input::Key(Key::Undo)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Undo)]);
    assert_eq!(completion_state(&app), (4, None));
    input(&mut app, [Input::Key(Key::Redo)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Redo)]);
    assert_eq!(completion_state(&app), (4, None));

    set_caret(&mut app);
    input(
        &mut app,
        [Input::Key(Key::Backspace), Input::Text(".".into())],
    );
    assert_eq!(completion_state(&app), (4, Some(0)));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop),
        ["↑↓ Select", "Enter/Tab Accept", "Esc Back to text"]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Vr),
        ["↑↓ 選択", "Enter/Tab 確定", "Esc 本文へ"]
    );
    assert_eq!(
        app.studio.as_ref().unwrap().editor_for_test().detail_scroll,
        0.0
    );
    input(
        &mut app,
        [
            Input::Key(Key::Down),
            Input::Key(Key::Down),
            Input::Key(Key::Down),
        ],
    );
    assert_eq!(completion_state(&app), (4, Some(3)));
    assert!(app.studio.as_ref().unwrap().editor_for_test().detail_scroll > 0.0);
    input(&mut app, [Input::Key(Key::Up)]);
    assert_eq!(completion_state(&app), (4, Some(2)));
    assert_eq!(session(&app).cursor_byte(), caret);
    input(&mut app, [Input::Key(Key::Down), Input::Key(Key::Enter)]);
    assert_eq!(session(&app).current(), text.replace("czzz", "lineTo"));
    input(&mut app, [Input::Key(Key::Undo)]);

    set_caret(&mut app);
    input(&mut app, [Input::Text("c".into()), Input::Key(Key::Escape)]);
    assert_eq!(completion_state(&app), (2, None));
    input(&mut app, [Input::Text("l".into())]);
    assert_eq!(completion_state(&app), (1, Some(0)));
    input(&mut app, [Input::Key(Key::Tab)]);
    let closed = text.replace("czzz", "close");
    assert_eq!(session(&app).current(), closed);
    assert_eq!(completion_state(&app), (1, None));
    input(&mut app, [Input::Key(Key::Complete)]);
    assert_eq!(completion_state(&app), (1, Some(0)));
    input(&mut app, [Input::Key(Key::Escape)]);
    assert_eq!(completion_state(&app), (1, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop).last(),
        Some(&"Esc Close")
    );
    input(&mut app, [Input::Key(Key::Escape), Input::Move([-1.0; 2])]);
    assert_eq!(completion_state(&app), (0, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop).first(),
        Some(&"Ctrl+Space Complete")
    );
    input(
        &mut app,
        [Input::Key(Key::Complete), Input::Key(Key::Enter)],
    );
    assert_eq!(session(&app).current(), closed);
    assert_eq!(completion_state(&app), (1, None));
    input(&mut app, [Input::Key(Key::Enter)]);
    assert_eq!(
        session(&app).current(),
        closed.replace("close", "close\n    ")
    );
    for _ in 0..4 {
        input(&mut app, [Input::Key(Key::Undo)]);
    }

    for key in [Key::Up, Key::Down, Key::Enter, Key::Tab] {
        set_caret(&mut app);
        input(&mut app, [Input::Text("c".into()), Input::Key(Key::Escape)]);
        assert_eq!(completion_state(&app), (2, None));
        input(&mut app, [Input::Key(key)]);
        let inserted = match key {
            Key::Enter => "c\n    ",
            Key::Tab => "c    ",
            _ => {
                assert_ne!(session(&app).cursor_byte(), caret + 1);
                "c"
            }
        };
        assert_eq!(
            session(&app).current(),
            format!("{}{inserted}{}", &text[..caret], &text[caret..])
        );
        if matches!(key, Key::Enter | Key::Tab) {
            input(&mut app, [Input::Key(Key::Undo)]);
        }
        input(&mut app, [Input::Key(Key::Undo)]);
    }

    set_caret(&mut app);
    input(&mut app, [Input::Key(Key::Complete)]);
    assert_eq!(completion_state(&app), (4, Some(0)));
    hit(&mut app, StudioAction::Candidate(0));
    assert_eq!(session(&app).current(), closed);
    assert_eq!(completion_state(&app), (1, None));

    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text("blade {".into()),
            Input::Key(Key::Escape),
            Input::Key(Key::Enter),
        ],
    );
    assert_eq!(session(&app).current(), "\u{feff}blade {\n");
    assert_eq!(completion_state(&app), (1, None));
}

#[test]
fn argument_hints_follow_the_caret_without_candidates() {
    let mut app = App::new().unwrap();
    open_source(&mut app);
    let signature = |app: &App| {
        let source = app.studio.as_ref().unwrap().editor_for_test();
        source
            .signature
            .as_ref()
            .map(|signature| (signature.operation, signature.active_parameter))
    };
    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text("blade {\n    let body = box(10mm, 20mm, z = ".into()),
        ],
    );
    let studio = app.studio.as_ref().unwrap();
    assert!(studio.editor_for_test().completion.is_none());
    assert_eq!(signature(&app), Some(("box", Some(2))));
    let first = session(&app).current().find("10mm").unwrap();
    for _ in 0.."10mm, 20mm, z = ".len() {
        input(&mut app, [Input::Key(Key::Left)]);
    }
    assert_eq!(session(&app).cursor_byte(), first);
    assert_eq!(signature(&app), Some(("box", Some(0))));
    input(&mut app, [Input::Key(Key::Escape)]);
    assert_eq!(signature(&app), None);
    input(&mut app, [Input::Key(Key::End), Input::Text(")\n".into())]);
    assert_eq!(signature(&app), None);
}
