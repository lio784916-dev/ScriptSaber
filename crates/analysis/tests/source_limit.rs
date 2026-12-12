use scriptsaber_analysis::analyze;
use scriptsaber_model::MAX_SOURCE_BYTES;

#[test]
fn analysis_counts_bom_utf8_metadata_and_adjustments_in_the_source_limit() {
    let source = "\u{feff}meta {\"名前\": \"刃\"}\nadjust { length = 2 }\nblade { let body = box(1mm, 1mm, 1mm) } grip {} trail {}\n//";
    let mut source = format!("{source}{}", " ".repeat(MAX_SOURCE_BYTES - source.len()));
    let analysis = analyze(&source);
    assert!(analysis.diagnostics().is_empty());
    assert_eq!(analysis.metadata_ranges().count(), 1);
    source.push(' ');
    let analysis = analyze(&source);
    assert_eq!(analysis.diagnostics().len(), 1);
    assert_eq!(analysis.diagnostics()[0].range, 0..0);
    assert_eq!(analysis.metadata_ranges().count(), 0);
}
