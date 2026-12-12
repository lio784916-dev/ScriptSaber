use scriptsaber_analysis::analyze;

fn body_handler(handler: &str) -> String {
    format!(
        "blade {{ let body = box(1mm, 1mm, 1mm).onFrame {{ {handler} }} }} grip {{}} trail {{}}"
    )
}

#[test]
fn recognizes_typed_match_division_and_gradient() {
    let source = include_str!("../../lang/tests/fixtures/frame-match.scriptsaber");
    let analysis = analyze(source);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
}

#[test]
fn reports_inconsistent_non_exhaustive_and_duplicate_patterns() {
    for (text, _expected) in include!("../../lang/tests/fixtures/invalid_match_expressions.rs") {
        let source = body_handler(&format!("let a = {text}"));
        assert!(!analyze(&source).diagnostics().is_empty(), "{source}");
    }
}

#[test]
fn reports_predicate_scope_and_expression_errors() {
    for (condition, _message) in include!("../../lang/tests/fixtures/invalid_predicates.rs") {
        let source = format!(
            "blade {{ event prior = when true event test = when {condition} let body = box(1mm,1mm,1mm) }} grip {{}} trail {{}}"
        );
        assert!(!analyze(&source).diagnostics().is_empty(), "{source}");
    }
}
