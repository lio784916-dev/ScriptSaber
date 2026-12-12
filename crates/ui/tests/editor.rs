use scriptsaber_ui::{
    Direction, Key,
    editor::{
        FONT_SIZE, TEXT_ROW,
        rows::{DisplayRows, next, previous},
        text_area::TextInput,
    },
    font::Atlas,
    painter::Rect,
};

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
