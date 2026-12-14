use super::super::syntax;

#[test]
fn source_highlighting_keeps_utf8_ranges_and_ignores_comment_markers_in_strings() {
    use scriptsaber_ui::theme::THEME;
    let source = "let 日本語 = tint(#80fFa0, 0.25mps, 1e-3s, 20rad, 4mm, 5ms, 90deg, \"\\\"//\") // 色\nstock";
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
        ("0.25", p.syntax_number),
        ("mps", p.text),
        ("e", p.text),
        ("rad", p.text),
        ("4mm", p.syntax_number),
        ("5ms", p.syntax_number),
        ("90deg", p.syntax_number),
        ("\"\\\"//\"", p.syntax_string),
        ("// 色", p.syntax_comment),
        ("stock", p.syntax_keyword),
    ] {
        assert!(tokens.contains(&(token, color)), "{token:?}");
    }
}
