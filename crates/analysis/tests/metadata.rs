use scriptsaber_analysis::analyze;
use scriptsaber_lang::{evaluate_geometry, open};

const BODY: &str = concat!(
    "let meta = 7mm\n",
    "blade { let body = box(meta, 4mm, 6mm)",
    ".onFrame { self.color(mix(#000000, #FFFFFF, (saber.speed / (8m / 1s)).clamp(0, 1))) } } grip {} trail {}"
);

#[test]
fn metadata_has_a_source_range_without_contributing_bindings() {
    let json = concat!(
        "{\r\n",
        "  \"名前\": \"{ // let fake = 1 } 😀 \\\" \\/\",\r\n",
        "  \"number\": 9007199254740993, \"number\": -0.0100e+99999,\r\n",
        "  \"data\": [null, true, false, {\"unicode\": \"\\uDEAD\\u0041\"}]\r\n",
        "}"
    );
    for source in [
        format!("\u{feff}meta // 説明\r\n{json}\r\n{BODY}"),
        format!("{BODY}\nmeta {json}"),
    ] {
        let analysis = analyze(&source);
        assert!(analysis.diagnostics().is_empty());
        assert_eq!(
            analysis
                .declarations()
                .iter()
                .map(|value| value.name.as_str())
                .collect::<Vec<_>>(),
            ["meta", "body"],
        );
        let ranges = analysis.metadata_ranges().collect::<Vec<_>>();
        assert_eq!(ranges.len(), 1);
        assert!(source[ranges[0].clone()].ends_with(json));
        assert!(analysis.scope_at(source.find("fake").unwrap()).is_none());
    }
}

#[test]
fn invalid_json_is_rejected_with_the_same_span_in_strict_parse_and_recovery() {
    for (body, error_at, message) in [
        ("[]", "[", "expected a JSON object"),
        (r#"{"x":1,}"#, "}", "member name"),
        (r#"{"x":[1,]}"#, "]", "JSON value"),
        (r#"{"x":01}"#, "1", "leading zero"),
        (r#"{"x":1.}"#, "}", "digit"),
        (r#"{"x":1e+}"#, "}", "digit"),
        (r#"{"x":+1}"#, "+", "JSON value"),
        (r#"{"x":NaN}"#, "N", "JSON value"),
        (r#"{"x":"\q"}"#, "q", "string escape"),
        (r#"{"x":"\u123g"}"#, "g", "hexadecimal digits"),
        ("{\"x\":\"line\nnext\"}", "\n", "control character"),
        ("{💥}", "💥", "member name"),
        ("{ // \"fake\": \"}\"\n\"x\":1}", "//", "member name"),
        (r#"{"x":true // comment"#, "//", "expected `,` or `}`"),
    ] {
        let source = format!("meta {body}\n{BODY}");
        let range_start = 5 + body.find(error_at).unwrap();
        let range =
            range_start..range_start + source[range_start..].chars().next().unwrap().len_utf8();
        let strict = open(source.as_bytes()).unwrap_err();
        assert_eq!(
            strict.explicit_span(),
            Some(range.clone()),
            "{source}: {strict}"
        );
        assert!(strict.message.contains(message), "{source}: {strict}");
        let analysis = analyze(&source);
        assert_eq!(
            analysis.diagnostics().len(),
            1,
            "{source}: {:?}",
            analysis.diagnostics()
        );
        assert_eq!(analysis.diagnostics()[0].range, range);
        assert_eq!(analysis.diagnostics()[0].message, strict.message);
        assert!(
            analysis
                .declarations()
                .iter()
                .any(|value| value.name == "body")
        );
    }
}

#[test]
fn reports_unclosed_and_duplicate_metadata_without_hiding_later_declarations() {
    let broken = format!("meta {{\"broken\": 42\n{BODY}");
    let analysis = analyze(&broken);
    assert_eq!(analysis.diagnostics().len(), 1);
    let error = &analysis.diagnostics()[0];
    assert!(error.message.contains("JSON object"));
    assert_eq!(&broken[error.range.clone()], "l");
    assert_eq!(analysis.declarations().len(), 2);

    let duplicate = format!("meta {{}}\n{BODY}\n  meta {{}}");
    let analysis = analyze(&duplicate);
    assert_eq!(analysis.diagnostics().len(), 1);
    let error = &analysis.diagnostics()[0];
    assert_eq!(&duplicate[error.range.clone()], "meta");
    assert_eq!(error.line, 4);
    let halt = evaluate_geometry(duplicate.as_bytes(), 1)
        .unwrap()
        .halt
        .unwrap();
    assert_eq!(halt.span, error.range);
    assert!(halt.diagnostic.message.contains("duplicate"));
    let eof = format!("{BODY}\nmeta {{\"open\": [");
    let strict = open(eof.as_bytes()).unwrap_err();
    assert_eq!(strict.explicit_span(), Some(eof.len()..eof.len()));
}
