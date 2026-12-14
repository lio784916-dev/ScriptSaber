use std::{fs, path::Path};

use scriptsaber_analysis::{Scope, analyze};
use scriptsaber_lang::open;
use scriptsaber_model::{Dimension, ValueType};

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
        let definition =
            open(source.as_bytes()).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        for binding in analysis.declarations() {
            assert_ne!(
                binding.value_type,
                ValueType::Unknown,
                "{}: {}",
                path.display(),
                binding.name
            );
            assert_eq!(analysis.scope_at(binding.range.start), Some(binding.scope));
        }
        for reference in analysis.references() {
            assert_eq!(
                &source[reference.range.clone()],
                &source[reference.declaration.clone()]
            );
        }
        for trail in definition.trails() {
            assert!(
                analysis
                    .declarations()
                    .iter()
                    .any(|d| d.name == trail.name()
                        && d.scope == Scope::Trail
                        && d.value_type == ValueType::Trail
                        && d.deleted_at.is_none()),
                "{}: {}",
                path.display(),
                trail.name()
            );
        }
        if source.contains("let split =") {
            let split = analysis
                .declarations()
                .iter()
                .find(|d| d.name == "split")
                .unwrap();
            assert_eq!(
                (split.scope, split.value_type),
                (Scope::Frame, ValueType::Number(Dimension::Scalar))
            );
            for (name, uses) in [("split", 1), ("trailDuration", 2), ("pulseSpeed", 3)] {
                let binding = analysis
                    .declarations()
                    .iter()
                    .find(|d| d.name == name)
                    .unwrap();
                assert_eq!(
                    analysis
                        .references()
                        .iter()
                        .filter(|r| r.declaration == binding.range)
                        .count(),
                    uses,
                    "{name}"
                );
            }
        }
    }
}
