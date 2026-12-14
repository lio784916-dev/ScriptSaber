use super::super::*;
use super::studio_support::{SECTION, input, open_source, session, source_layout, workspace_hit};
use crate::tests::support::tip_bounds;
use scriptsaber_abi::UI_SOLID;
use scriptsaber_studio::test_support::{GUTTER, text_left};
use scriptsaber_ui::Viewport;
use scriptsaber_ui::editor::{FONT_SIZE, TEXT_ROW};
use scriptsaber_ui::painter::{Rect, rgba};
use scriptsaber_views::{Page as WorkspacePage, UiAction as WorkspaceAction};

#[test]
fn filename_composition_keeps_committed_text_and_insertion_point() {
    let mut app = App::new().unwrap();
    open_source(&mut app);
    super::studio_support::hit(&mut app, scriptsaber_views::StudioAction::File);
    let original = app.studio.as_ref().unwrap().filename().to_owned();
    input(&mut app, [Input::Key(Key::Home), Input::Text("日".into())]);
    input(
        &mut app,
        [Input::Key(Key::Paste), Input::Preedit("ほん".into())],
    );
    super::studio_support::complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        b"late",
    );
    for key in [
        Key::Backspace,
        Key::Delete,
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::Paste,
        Key::Enter,
    ] {
        input(&mut app, [Input::Key(key)]);
        assert_eq!(
            app.studio.as_ref().unwrap().filename(),
            format!("日{original}")
        );
        assert!(app.next_action().is_none());
    }
    input(&mut app, [Input::Text("本".into())]);
    assert_eq!(
        app.studio.as_ref().unwrap().filename(),
        format!("日本{original}")
    );
    input(
        &mut app,
        [
            Input::Key(Key::Backspace),
            Input::Preedit("かり".into()),
            Input::Key(Key::Escape),
            Input::Key(Key::Left),
            Input::Key(Key::Delete),
        ],
    );
    assert_eq!(app.studio.as_ref().unwrap().filename(), original);
}

#[test]
fn source_and_diagnostics_share_painted_positions_with_pointer_input() {
    use scriptsaber_analysis::AnalysisDiagnostic;
    let mut app = App::new().unwrap();
    for (width, height) in [(960.0, 600.0), (1280.0, 720.0)] {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.25,
            },
        )
        .unwrap();
        for language in [
            scriptsaber_views::Language::En,
            scriptsaber_views::Language::Ja,
        ] {
            app.settings.language = language;
            open_source(&mut app);
            let layout = source_layout(&app);
            let point = |x, y| [x / width, y / height];
            let row_y = layout.slot(SlotId::CodeEditor).top() + TEXT_ROW * 0.5;
            let line = "// 日A本\n";
            let source = format!("{line}{SECTION}");
            input(
                &mut app,
                [
                    Input::Key(Key::SelectAll),
                    Input::Text(source.clone()),
                    Input::Scroll {
                        position: point(layout.slot(SlotId::CodeEditor).left() + 10.0, row_y),
                        delta_y: -4096.0,
                    },
                ],
            );
            let text_x = layout.slot(SlotId::CodeEditor).left() + GUTTER;
            let first = "// 日";
            let caret_x = text_x + app.atlas.measure(first, FONT_SIZE);
            let caret = point(caret_x, row_y);
            input(&mut app, [Input::Press(caret), Input::Release(caret)]);
            assert_eq!(session(&app).cursor_byte(), first.len());
            input(&mut app, [Input::Preedit("あい".into())]);
            let ime_width = app.atlas.measure("あい", FONT_SIZE);
            let baseline = app.atlas.baseline(
                Rect::new(
                    text_x,
                    layout.slot(SlotId::CodeEditor).top(),
                    layout.slot(SlotId::CodeEditor).right(),
                    layout.slot(SlotId::CodeEditor).top() + TEXT_ROW,
                ),
                FONT_SIZE,
            );
            assert!(
                app.ui_mesh(Pane::Main)
                    .unwrap()
                    .vertices
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|quad| {
                        quad[0].kind == UI_SOLID
                            && quad[0].color == rgba(0x8dd2fa)
                            && quad[0].pos == [caret_x, baseline + 4.0]
                            && quad[2].pos == [caret_x + ime_width, baseline + 6.0]
                    })
            );
            let after_composition = point(
                caret_x + ime_width + app.atlas.measure("A", FONT_SIZE),
                row_y,
            );
            input(
                &mut app,
                [
                    Input::Press(after_composition),
                    Input::Release(after_composition),
                ],
            );
            assert_eq!(session(&app).cursor_byte(), "// 日A".len());
            let end = point(caret_x + app.atlas.measure("A本", FONT_SIZE), row_y);
            input(
                &mut app,
                [Input::Press(caret), Input::Move(end), Input::Release(end)],
            );
            assert_eq!(
                app.studio.as_ref().unwrap().range_for_test(session(&app)),
                first.len().."// 日A本".len(),
            );
            assert_eq!(session(&app).current(), source);

            let message = "An explanation of the diagnostic・詳しい診断内容".repeat(12);
            let diagnostic = AnalysisDiagnostic {
                range: 0..first.len(),
                line: 1,
                column: 1,
                message,
            };
            app.studio
                .as_mut()
                .unwrap()
                .set_diagnostics_for_test(vec![diagnostic; 12]);
            let list = app.layout(Pane::Main).list(SlotId::DetailList);
            let pos = point(list.rect.left() + 8.0, list.rect.top() + 8.0);
            input(&mut app, [Input::Move(pos)]);
            let popup = tip_bounds(&app).unwrap();
            assert_eq!(popup.intersect(layout.slot(SlotId::SourcePanel)), popup);
            let overlap = popup.intersect(layout.slot(SlotId::Preview));
            assert_eq!(overlap.width() * overlap.height(), 0.0);
            input(
                &mut app,
                [
                    Input::Press(pos),
                    Input::Release(pos),
                    Input::Move([-1.0; 2]),
                ],
            );
            assert_eq!(session(&app).cursor_byte(), first.len());
            assert_eq!(tip_bounds(&app), Some(popup));
            input(&mut app, [Input::Key(Key::Escape)]);
            assert!(tip_bounds(&app).is_none());
            input(
                &mut app,
                [Input::Scroll {
                    position: pos,
                    delta_y: 4096.0,
                }],
            );
            assert_eq!(
                app.studio.as_ref().unwrap().detail_scroll_for_test(),
                list.max_scroll()
            );
            workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
        }
    }
}

#[test]
fn shortcut_strip_leaves_source_hit_testing_and_reveal_in_the_code_rect() {
    let mut app = App::new().unwrap();
    for (width, height, min_rows) in [(960.0, 600.0, 8.0), (1280.0, 720.0, 10.0)] {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
        open_source(&mut app);
        let layout = source_layout(&app);
        assert!(layout.slot(SlotId::CodeEditor).height() >= min_rows * TEXT_ROW);
        assert_eq!(
            layout.slot(SlotId::Shortcuts).top(),
            layout.slot(SlotId::CodeEditor).bottom()
        );
        assert_eq!(
            layout.slot(SlotId::DetailsPanel).top(),
            layout.slot(SlotId::Shortcuts).bottom() + 4.0
        );
        assert!(
            layout.slot(SlotId::Shortcuts).height() > 0.0
                && layout.slot(SlotId::Shortcuts).height() < 2.0 * TEXT_ROW
        );

        let x = (text_left(layout.slot(SlotId::CodeEditor)) + 1.0) / width;
        let code = [
            x,
            (layout.slot(SlotId::CodeEditor).top() + TEXT_ROW * 0.5) / height,
        ];
        let band = [
            x,
            (layout.slot(SlotId::Shortcuts).top() + layout.slot(SlotId::Shortcuts).height() * 0.5)
                / height,
        ];
        input(
            &mut app,
            [
                Input::Key(Key::SelectAll),
                Input::Text("// row\n".repeat(40)),
            ],
        );
        let studio = app.studio.as_ref().unwrap();
        let last_row_bottom =
            (studio.caret_row_for_test(studio.session_for_test()) + 1) as f32 * TEXT_ROW;
        assert_eq!(
            studio.scroll_for_test(),
            last_row_bottom - layout.slot(SlotId::CodeEditor).height()
        );
        let cursor = studio.session_for_test().cursor_byte();
        let scroll = studio.scroll_for_test();
        input(
            &mut app,
            [
                Input::Press(band),
                Input::Release(band),
                Input::Scroll {
                    position: band,
                    delta_y: -TEXT_ROW,
                },
            ],
        );
        let studio = app.studio.as_ref().unwrap();
        assert_eq!(studio.session_for_test().cursor_byte(), cursor);
        assert_eq!(studio.scroll_for_test(), scroll);
        assert!(studio.range_for_test(studio.session_for_test()).is_empty());
        input(&mut app, [Input::Press(code)]);
        let cursor = session(&app).cursor_byte();
        input(&mut app, [Input::Move(band), Input::Release(band)]);
        let studio = app.studio.as_ref().unwrap();
        assert_eq!(studio.session_for_test().cursor_byte(), cursor);
        assert!(studio.range_for_test(studio.session_for_test()).is_empty());
        workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    }
}

#[test]
fn wrapped_rows_preserve_utf8_positions_for_navigation_selection_and_ime() {
    let mut app = App::new().unwrap();
    let viewport = Viewport {
        width: 960.0,
        height: 700.0,

        dpi_scale: 1.0,
    };
    app.set_viewport(Pane::Main, viewport).unwrap();
    open_source(&mut app);
    let layout = source_layout(&app);
    let line = format!("    // 日本語 ABC {}", "長い名前Abc".repeat(15));
    let source = format!("\u{feff}{line}\r\n\r\n// 末尾\r\n");
    let x = text_left(layout.slot(SlotId::CodeEditor));
    let point = |row: usize, offset: f32| {
        [
            (x + offset) / viewport.width,
            (layout.slot(SlotId::CodeEditor).top() + (row as f32 + 0.5) * TEXT_ROW)
                / viewport.height,
        ]
    };
    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text(source.clone()),
            Input::Scroll {
                position: point(0, 0.0),
                delta_y: -10_000.0,
            },
        ],
    );
    let display = app.studio.as_ref().unwrap().display_for_test();
    let first = display.rows[0].end;
    let second = display.rows[1].end;
    let reconstructed: String = display
        .rows
        .iter()
        .take_while(|row| row.start < line.len() + 3)
        .map(|row| &source[row.start..row.end])
        .collect();
    assert_eq!(reconstructed, line);
    assert_eq!(display.rows[0].start, 3);
    assert_eq!(display.rows[0].number, Some(1));
    assert_eq!(display.rows[1].number, None);
    assert_eq!(display.rows.last().unwrap().number, Some(4));

    let near_end = point(0, layout.slot(SlotId::CodeEditor).right() - x - 1.0);
    input(&mut app, [Input::Press(near_end), Input::Release(near_end)]);
    assert_eq!(session(&app).cursor_byte(), first);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.caret_row_for_test(studio.session_for_test()), 0);
    input(&mut app, [Input::Key(Key::Down)]);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.caret_row_for_test(studio.session_for_test()), 1);
    input(
        &mut app,
        [Input::Key(Key::Home), Input::Select(Direction::End)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(
        studio.range_for_test(studio.session_for_test()),
        first..second
    );
    let start = point(0, 0.0);
    let end = point(1, app.atlas.measure(&source[first..second], FONT_SIZE));
    input(
        &mut app,
        [Input::Press(start), Input::Move(end), Input::Release(end)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.range_for_test(studio.session_for_test()), 3..second);

    input(
        &mut app,
        [Input::Key(Key::Right), Input::Preedit("仮".repeat(26))],
    );
    let studio = app.studio.as_ref().unwrap();
    let composition = studio.display_for_test().composition_range();
    assert!(
        studio
            .display_for_test()
            .rows
            .iter()
            .filter(|row| row.start < composition.end && row.end > composition.start)
            .count()
            > 1
    );
    assert_eq!(studio.session_for_test().current(), source);
    input(
        &mut app,
        [Input::Text("確定".into()), Input::Key(Key::Enter)],
    );
    let expected = format!("{}確定\n    {}", &source[..second], &source[second..]);
    assert_eq!(session(&app).current(), expected);
    input(&mut app, [Input::Key(Key::Undo), Input::Key(Key::Undo)]);
    assert_eq!(session(&app).current(), source);

    let narrow_rows = app.studio.as_ref().unwrap().display_for_test().rows.len();
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 1280.0,

            ..viewport
        },
    )
    .unwrap();
    let layout = source_layout(&app);
    let position = [
        layout.slot(SlotId::CodeEditor).left() / app.views[Pane::Main as usize].width + 0.01,
        layout.slot(SlotId::CodeEditor).top() / app.views[Pane::Main as usize].height + 0.01,
    ];
    input(
        &mut app,
        [Input::Scroll {
            position,
            delta_y: 10_000.0,
        }],
    );
    let studio = app.studio.as_ref().unwrap();
    let rows = &studio.display_for_test().rows;
    assert!(rows.len() < narrow_rows);
    assert_eq!(rows.last().unwrap().start, source.len());
    assert_eq!(
        studio.scroll_for_test(),
        (rows.len() as f32 * TEXT_ROW - layout.slot(SlotId::CodeEditor).height()).max(0.0)
    );
}

#[test]
fn clipboard_replies_require_the_same_selection_filename_and_caret() {
    use super::studio_support::{complete, hit};
    use scriptsaber_views::StudioAction;
    let mut app = App::new().unwrap();
    open_source(&mut app);
    let original = session(&app).current().to_owned();
    input(
        &mut app,
        [Input::Key(Key::Paste), Input::Key(Key::SelectAll)],
    );
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        b"late",
    );
    assert_eq!(session(&app).current(), original);
    input(&mut app, [Input::Key(Key::Paste)]);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        SECTION.as_bytes(),
    );
    assert_eq!(session(&app).current(), SECTION);
    hit(&mut app, StudioAction::File);
    input(
        &mut app,
        [
            Input::Key(Key::Home),
            Input::Key(Key::Paste),
            Input::Text("A".into()),
            Input::Key(Key::Home),
        ],
    );
    let name = app.studio.as_ref().unwrap().filename().to_owned();
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        b"late",
    );
    assert_eq!(app.studio.as_ref().unwrap().filename(), name);
    input(&mut app, [Input::Key(Key::Paste), Input::Key(Key::End)]);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        b"late",
    );
    assert_eq!(app.studio.as_ref().unwrap().filename(), name);
    input(&mut app, [Input::Key(Key::Home), Input::Key(Key::Paste)]);
    complete(&mut app, ActionKind::ReadClipboard, IoResult::Success, b"B");
    assert_eq!(app.studio.as_ref().unwrap().filename(), format!("B{name}"));
}

#[test]
fn paste_and_run_cannot_cross_a_workspace_or_source_revision() {
    use super::studio_support::{complete, reply};
    use scriptsaber_views::AiAction;
    let mut app = App::new().unwrap();
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Ai));
    for (command, source) in [("ai write", SECTION), ("ai new Other", "")] {
        workspace_hit(&mut app, WorkspaceAction::Ai(AiAction::PasteRun));
        assert_eq!(reply(&mut app, command, source)["ok"], true);
        complete(
            &mut app,
            ActionKind::ReadClipboard,
            IoResult::Success,
            b"save Wrong",
        );
        assert!(app.next_action().is_none());
        assert!(!app.studio.as_ref().unwrap().is_saving());
    }
}
