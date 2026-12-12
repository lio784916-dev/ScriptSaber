use scriptsaber_core::{analysis::analyze, evaluate_geometry, geometry_steps, open};
use scriptsaber_frame::FrameProgramExt;
use scriptsaber_geometry::build;
use scriptsaber_model::{FrameUpdate, MAX_SOURCE_BYTES};

const BODY: &str = concat!(
    "let meta = 7mm\n",
    "blade { let body = box(meta, 4mm, 6mm)",
    ".onFrame { self.color(mix(#000000, #FFFFFF, (saber.speed / (8m / 1s)).clamp(0, 1))) } } grip {} trail {}"
);

#[test]
fn preserves_exact_metadata_and_keeps_rendering_and_names_independent() {
    let json = concat!(
        "{\r\n",
        "  \"名前\": \"{ // let fake = 1 } 😀 \\\" \\/\",\r\n",
        "  \"number\": 9007199254740993, \"number\": -0.0100e+99999,\r\n",
        "  \"data\": [null, true, false, {\"unicode\": \"\\uDEAD\\u0041\"}]\r\n",
        "}"
    );
    let plain = open(BODY.as_bytes()).unwrap();
    assert_eq!(plain.metadata_json(), None);
    for source in [
        format!("\u{feff}meta // 説明\r\n{json}\r\n{BODY}"),
        format!("{BODY}\nmeta {json}"),
    ] {
        let definition = open(source.as_bytes()).unwrap();
        assert_eq!(definition.metadata_json(), Some(json));
        assert_eq!(build(&definition), build(&plain));
        let mut actual = [FrameUpdate::default(); 1];
        let mut expected = actual;
        assert_eq!(
            definition
                .frame_program()
                .unwrap()
                .evaluate(4.0, &mut actual),
            plain.frame_program().unwrap().evaluate(4.0, &mut expected)
        );
        assert_eq!(actual, expected);
        let steps = geometry_steps(source.as_bytes()).unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].operation, "box");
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
    let empty = format!("{BODY}\nmeta {{}}");
    assert_eq!(open(empty.as_bytes()).unwrap().metadata_json(), Some("{}"));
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

#[test]
fn counts_json_nesting_and_metadata_bytes_with_the_source_bom() {
    let nested = |arrays: usize| {
        format!(
            "meta {{\"x\":{}0{}}}\n{BODY}",
            "[".repeat(arrays),
            "]".repeat(arrays)
        )
    };
    assert!(open(nested(31).as_bytes()).is_ok());
    let deep = nested(32);
    let error = open(deep.as_bytes()).unwrap_err();
    assert_eq!(error.byte_offset, "meta {\"x\":".len() + 31);
    assert!(error.message.contains("32"));

    let prefix = "\u{feff}meta {\"text\":\"";
    let suffix = format!("\"}}\n{BODY}");
    let available = MAX_SOURCE_BYTES - prefix.len() - suffix.len();
    let mut text = format!("{prefix}{}{suffix}", "x".repeat(available));
    assert_eq!(text.len(), MAX_SOURCE_BYTES);
    assert!(open(text.as_bytes()).is_ok());
    text.insert(prefix.len(), 'x');
    assert!(open(text.as_bytes()).unwrap_err().message.contains("65536"));
    assert!(analyze(&text).metadata_ranges().next().is_none());
}
