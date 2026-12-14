use scriptsaber_ui::{
    Direction, Key,
    editor::{
        Editor, FIELD_PADDING, FONT_SIZE, TEXT_ROW,
        rows::{DisplayRows, next, previous},
        text_area::TextInput,
    },
    font::Atlas,
    painter::{Painter, Rect, UiMesh},
    theme::THEME,
};

#[test]
fn single_line_clicks_use_utf8_midpoints_after_scroll_and_preedit() {
    let atlas = Atlas::new().unwrap();
    let mut editor = Editor::default();
    editor.replace("a日b".into());
    let rect = Rect::new(10.0, 0.0, 150.0, TEXT_ROW);
    let start = rect.left() + FIELD_PADDING;
    for (midpoint, before, after) in [(0.25, 0, 1), (1.0, 1, 4), (1.75, 4, 5)] {
        for (dx, expected) in [(-0.1, before), (0.0, after), (0.1, after)] {
            editor.focus_pointer(rect, start + midpoint * FONT_SIZE + dx, false, &atlas);
            assert_eq!(editor.caret, expected);
        }
    }
    let narrow = Rect::new(
        10.0,
        0.0,
        rect.left() + 2.0 * FIELD_PADDING + 4.0 + 1.25 * FONT_SIZE,
        TEXT_ROW,
    );
    editor.caret = 1;
    editor.preedit = "本".into();
    editor.focus_pointer(narrow, start + FONT_SIZE, true, &atlas);
    assert_eq!(editor.caret, 1);
    assert!(editor.preedit.is_empty());
    assert_eq!(editor.text, "a日b");
    editor.caret = editor.text.len();
    editor.focus_pointer(narrow, start + 0.5 * FONT_SIZE, true, &atlas);
    assert_eq!(editor.caret, 4);
}

#[test]
fn long_existing_names_survive_insert_until_shortened() {
    let mut editor = Editor::default();
    for count in [166, 167, 170] {
        let name = format!("{}.scriptsaber", "日".repeat(count));
        editor.replace(name.clone());
        editor.caret = "日".len() * count;
        editor.insert("語");
        assert_eq!(editor.text, name);
        assert_eq!(editor.caret, "日".len() * count);
        for _ in 166..count {
            editor.backspace();
        }
        editor.insert("éx");
        assert_eq!(editor.text, format!("{}é.scriptsaber", "日".repeat(166)));
        assert_eq!(editor.text.len(), 512);
    }
}

#[test]
fn display_rows_map_wrapped_utf8_and_preedit_offsets() {
    let atlas = Atlas::new().unwrap();
    let source = "\u{feff}日ab\r\n語\r";
    let caret = "\u{feff}日".len();
    let composed = "本";
    let width = FONT_SIZE;
    let display = DisplayRows::new(source, 1, width, Some((caret, composed)), &atlas);
    let text = display.text(source);
    let rows: Vec<_> = display
        .rows
        .iter()
        .map(|row| (&text[row.start..row.end], row.number, row.continues))
        .collect();
    assert_eq!(
        rows,
        [
            ("日", Some(1), true),
            ("本", None, true),
            ("ab", None, false),
            ("語", Some(2), false),
            ("", Some(3), false),
        ],
    );
    let end = caret + composed.len();
    assert_eq!(display.composition_range(), caret..end);
    assert_eq!(display.to_display(caret), end);
    assert_eq!(display.to_source(end), caret);
    assert_eq!(display.row_at(end, true), 1);
    assert_eq!(display.row_at(end, false), 2);
    assert_eq!(next(source, caret + 2), caret + 4);
    assert_eq!(previous(source, caret + 4), caret + 2);
}

#[test]
fn composing_at_a_wrapped_end_keeps_the_drawn_caret_in_view() {
    let mut atlas = Atlas::new().unwrap();
    let rect = Rect::new(0.0, 0.0, FONT_SIZE + 2.0 * FIELD_PADDING, TEXT_ROW);
    let mut input = TextInput::<32>::default();
    input.replace("日語".into());
    input.click(rect, [FIELD_PADDING, 0.0], &atlas);
    input.navigate(Direction::End, false, rect, &atlas);
    assert_eq!(input.area.scroll, 0.0);
    input.preedit = "本".into();
    input.reveal(rect, &atlas);
    let mut painter = Painter {
        mesh: UiMesh::default(),
        atlas: &mut atlas,
        clip: rect,
    };
    input.draw(&mut painter, rect, true);
    assert!(
        painter
            .mesh
            .vertices
            .iter()
            .any(|vertex| { vertex.color == THEME.palette.accent && rect.contains(vertex.pos) })
    );
    input.preedit.clear();
    input.reveal(rect, &atlas);
    assert_eq!(input.area.scroll, 0.0);
    input.navigate(Direction::Home, false, rect, &atlas);
    input.navigate(Direction::End, true, rect, &atlas);
    input.preedit = "本".into();
    input.reveal(rect, &atlas);
    input.insert("本", rect, &atlas);
    assert_eq!(input.area.text, "本語");
    assert_eq!(input.area.scroll, TEXT_ROW);
}

#[test]
fn text_input_preserves_selection_and_caps_inserts_at_utf8_boundaries() {
    let atlas = Atlas::new().unwrap();
    let rect = Rect::new(0.0, 0.0, 180.0, TEXT_ROW);
    let mut input = TextInput::<8>::default();
    input.insert("日\r\n語", rect, &atlas);
    input.navigate(Direction::Left, true, rect, &atlas);
    input.preedit = "本".into();
    input.reveal(rect, &atlas);
    assert_eq!(input.key(Key::Cut, rect, &atlas), None);
    input.insert("abc本", rect, &atlas);
    assert_eq!(input.area.text, "日\r\nabc");
    assert!(input.preedit.is_empty());
    assert_eq!(input.caret, 8);
    input.navigate(Direction::Home, false, rect, &atlas);
    input.navigate(Direction::Left, true, rect, &atlas);
    assert_eq!(input.key(Key::Cut, rect, &atlas).as_deref(), Some("\r\n"));
    assert_eq!(input.area.text, "日abc");
    assert_eq!(input.caret, "日".len());
}
