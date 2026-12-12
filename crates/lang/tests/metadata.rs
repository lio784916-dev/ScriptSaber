use scriptsaber_abi::MAX_SOURCE_BYTES;
use scriptsaber_frame::FrameProgramExt;
use scriptsaber_geometry::build;
use scriptsaber_lang::{geometry_steps, open};
use scriptsaber_model::FrameUpdate;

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
    }
    let empty = format!("{BODY}\nmeta {{}}");
    assert_eq!(open(empty.as_bytes()).unwrap().metadata_json(), Some("{}"));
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
}
