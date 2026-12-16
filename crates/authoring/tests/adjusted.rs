use scriptsaber_authoring::{adjusted, catalog::Work};

#[test]
fn derived_source_preserves_metadata_and_uses_normalized_parent_content() {
    let source = include_str!("fixtures/adjustments.scriptsaber");
    let copied = format!("\u{feff}{}\r\n", source.replace('\n', "\r\n"));
    let parent = Work::read(source.as_bytes()).unwrap();
    let alias = Work::read(copied.as_bytes()).unwrap();
    assert_eq!(alias.content_id, parent.content_id);
    let mut values = parent.definition.adjustments();
    values.length = 1.5;
    values.trail_length = 2.0;
    values.trail_opacity = 1.5;
    values.trail_emission = 1.75;
    values.trail_color = Some([0x01, 0xab, 0xff]);
    values.show_trail = false;
    let text = adjusted::source(&parent, &alias, values, &[0.04, 0.2])
        .unwrap()
        .unwrap();
    assert!(text.contains("// adjust { comments must survive }"));
    assert!(text.contains(r#""title":"Pulse } adjust {""#));
    assert!(text.contains(r#""largeNumber":1e999"#));
    assert!(text.ends_with(concat!(
        "adjust {\n",
        "    thickness = 1.2\n    length = 1.5\n    trailLength = 2\n    trailOpacity = 1.5\n    trailEmission = 1.75\n",
        "    trailColor = #01ABFF\n    showTrail = false\n    param.width = 0.04m\n    param.life = 0.2s\n}\n",
    )));
    let derived = Work::read(text.as_bytes()).unwrap();
    assert_eq!(derived.definition.adjustments(), values);
    assert_eq!(derived.definition.parameter_values(), [0.04, 0.2]);
    let keys: Vec<_> = text
        .rsplit_once("adjust {")
        .unwrap()
        .1
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim()))
        .filter(|name| !name.starts_with("param."))
        .collect();
    assert_eq!(
        keys,
        scriptsaber_model::catalog::ADJUSTMENT_FIELDS
            .iter()
            .map(|&(name, _)| name)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        adjusted::parent_id(&derived.definition),
        Some(parent.content_id.clone())
    );
}
