use super::super::*;
use super::support::{SECTION, input, open_source, session, source_layout, workspace_hit};
use crate::tests::support::tip_bounds;
use scriptsaber_abi::UI_SOLID;
use scriptsaber_ui::Viewport;
use scriptsaber_ui::editor::{FONT_SIZE, TEXT_ROW};
use scriptsaber_ui::painter::{Rect, rgba};
use scriptsaber_views::{Page as WorkspacePage, UiAction as WorkspaceAction};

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
            let text_x = layout.slot(SlotId::CodeEditor).left() + source::GUTTER;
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
                app.studio.as_ref().unwrap().source.range(session(&app)),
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
            app.studio.as_mut().unwrap().source.diagnostics = vec![diagnostic; 12];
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
                app.studio.as_ref().unwrap().source.detail_scroll,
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

        let x = (source::text_left(layout.slot(SlotId::CodeEditor)) + 1.0) / width;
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
        let last_row_bottom = (studio.source.caret_row(&studio.session) + 1) as f32 * TEXT_ROW;
        assert_eq!(
            studio.source.scroll,
            last_row_bottom - layout.slot(SlotId::CodeEditor).height()
        );
        let cursor = studio.session.cursor_byte();
        let scroll = studio.source.scroll;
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
        assert_eq!(studio.session.cursor_byte(), cursor);
        assert_eq!(studio.source.scroll, scroll);
        assert!(studio.source.range(&studio.session).is_empty());
        input(&mut app, [Input::Press(code)]);
        let cursor = session(&app).cursor_byte();
        input(&mut app, [Input::Move(band), Input::Release(band)]);
        let studio = app.studio.as_ref().unwrap();
        assert_eq!(studio.session.cursor_byte(), cursor);
        assert!(studio.source.range(&studio.session).is_empty());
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
    let x = source::text_left(layout.slot(SlotId::CodeEditor));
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
    let display = &app.studio.as_ref().unwrap().source.display;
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
    assert_eq!(studio.source.caret_row(&studio.session), 0);
    input(&mut app, [Input::Key(Key::Down)]);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.caret_row(&studio.session), 1);
    input(
        &mut app,
        [Input::Key(Key::Home), Input::Select(Direction::End)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.range(&studio.session), first..second);
    let start = point(0, 0.0);
    let end = point(1, app.atlas.measure(&source[first..second], FONT_SIZE));
    input(
        &mut app,
        [Input::Press(start), Input::Move(end), Input::Release(end)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.range(&studio.session), 3..second);

    input(
        &mut app,
        [Input::Key(Key::Right), Input::Preedit("仮".repeat(26))],
    );
    let studio = app.studio.as_ref().unwrap();
    let composition = studio.source.display.composition_range();
    assert!(
        studio
            .source
            .display
            .rows
            .iter()
            .filter(|row| row.start < composition.end && row.end > composition.start)
            .count()
            > 1
    );
    assert_eq!(studio.session.current(), source);
    input(
        &mut app,
        [Input::Text("確定".into()), Input::Key(Key::Enter)],
    );
    let expected = format!("{}確定\n    {}", &source[..second], &source[second..]);
    assert_eq!(session(&app).current(), expected);
    input(&mut app, [Input::Key(Key::Undo), Input::Key(Key::Undo)]);
    assert_eq!(session(&app).current(), source);

    let narrow_rows = app.studio.as_ref().unwrap().source.display.rows.len();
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
    let rows = &studio.source.display.rows;
    assert!(rows.len() < narrow_rows);
    assert_eq!(rows.last().unwrap().start, source.len());
    assert_eq!(
        studio.source.scroll,
        (rows.len() as f32 * TEXT_ROW - layout.slot(SlotId::CodeEditor).height()).max(0.0)
    );
}

#[test]
fn source_highlighting_keeps_utf8_ranges_and_ignores_comment_markers_in_strings() {
    use scriptsaber_ui::theme::THEME;
    let source = "let 日本語 = tint(#80fFa0, 0.25mps, 1e-3s, \"\\\"//\") // 色\nstock";
    let tokens: Vec<_> = syntax::tokens(source)
        .map(|(range, color)| (&source[range], color))
        .collect();
    let p = &THEME.palette;
    assert_eq!(
        tokens.iter().map(|(token, _)| *token).collect::<String>(),
        source
    );
    for (token, color) in [
        ("let", p.syntax_keyword),
        ("日本語", p.text),
        ("tint", p.syntax_call),
        ("#80fFa0", p.syntax_color),
        ("0.25mps", p.syntax_number),
        ("1e-3s", p.syntax_number),
        ("\"\\\"//\"", p.syntax_string),
        ("// 色", p.syntax_comment),
        ("stock", p.syntax_keyword),
    ] {
        assert!(tokens.contains(&(token, color)), "{token:?}");
    }
}
