use std::{fs, path::Path};

use scriptsaber_analysis::analyze;
use scriptsaber_lang::open;

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "リポジトリ内の全作例を列挙し、実ファイルを検証するため"
)]
fn official_examples_parse_and_evaluate_without_diagnostics() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for entry in fs::read_dir(examples).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("scriptsaber") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let analysis = analyze(&source);
        assert!(
            analysis.diagnostics().is_empty(),
            "{}: {:?}",
            path.display(),
            analysis.diagnostics()
        );
        open(source.as_bytes()).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    }
}
