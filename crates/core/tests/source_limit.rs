use scriptsaber_core::{
    analysis::analyze, evaluate_geometry, geometry_scene, geometry_steps, open,
    open_with_parameters,
};
use scriptsaber_model::MAX_SOURCE_BYTES;

#[test]
fn source_limit_counts_bom_and_utf8_bytes_at_every_core_entry() {
    let prefix = "﻿// 刀
blade { let body = box(1mm, 1mm, 1mm) } grip {} trail {}
//";
    let source = format!("{prefix}{}", " ".repeat(MAX_SOURCE_BYTES - prefix.len()));
    assert_eq!(source.len(), MAX_SOURCE_BYTES);
    assert!(open(source.as_bytes()).is_ok());
    assert!(open_with_parameters(source.as_bytes(), &[]).is_ok());
    assert!(geometry_steps(source.as_bytes()).is_ok());
    assert!(geometry_scene(source.as_bytes(), 0).is_ok());
    assert!(evaluate_geometry(source.as_bytes(), 0).is_ok());
    assert!(analyze(&source).diagnostics().is_empty());
    let oversized = format!("{source} ");
    assert!(open(oversized.as_bytes()).is_err());
    assert!(open_with_parameters(oversized.as_bytes(), &[]).is_err());
    assert!(geometry_steps(oversized.as_bytes()).is_err());
    assert!(geometry_scene(oversized.as_bytes(), 0).is_err());
    assert!(evaluate_geometry(oversized.as_bytes(), 0).is_err());
    assert_eq!(analyze(&oversized).diagnostics().len(), 1);
}
