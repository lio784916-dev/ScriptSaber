use scriptsaber_lang::{
    evaluate_geometry, geometry_scene, geometry_steps, open, open_with_parameters,
};
use scriptsaber_model::MAX_SOURCE_BYTES;

#[test]
fn source_limit_counts_bom_and_utf8_bytes_at_every_lang_entry() {
    let prefix = "﻿// 刀
blade { let body = box(1mm, 1mm, 1mm) } grip {} trail {}
//";
    let source = format!("{prefix}{}", " ".repeat(MAX_SOURCE_BYTES - prefix.len()));
    assert_eq!(source.len(), MAX_SOURCE_BYTES);
    for (text, valid) in [(&source, true), (&format!("{source} "), false)] {
        let bytes = text.as_bytes();
        assert_eq!(open(bytes).is_ok(), valid);
        assert_eq!(open_with_parameters(bytes, &[]).is_ok(), valid);
        assert_eq!(geometry_steps(bytes).is_ok(), valid);
        assert_eq!(geometry_scene(bytes, 0).is_ok(), valid);
        assert_eq!(evaluate_geometry(bytes, 0).is_ok(), valid);
    }
}
