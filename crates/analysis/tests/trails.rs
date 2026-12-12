use scriptsaber_analysis::{Scope, analyze};
use scriptsaber_model::ValueType;

const BODY: &str = "blade { let body = box(1mm, 1mm, 1mm) }\ngrip {}\n";

fn source(trail: &str) -> String {
    format!("{BODY}trail {{ {trail} }}\n")
}

#[test]
fn analysis_types_trail_bindings_and_completes_trail_values() {
    let text = source("let sheet = plane(bottom = 0mm, top = 1mm)\ndelete sheet\nlet edge = ");
    let analysis = analyze(&text);
    let sheet = analysis
        .declarations()
        .iter()
        .find(|binding| binding.name == "sheet")
        .unwrap();
    assert_eq!(
        (sheet.scope, sheet.value_type),
        (Scope::Trail, ValueType::Trail)
    );
    assert!(sheet.deleted_at.is_some());
    let cursor = text.rfind("let edge = ").unwrap() + "let edge = ".len();
    let labels: Vec<_> = analysis
        .complete(cursor)
        .candidates
        .into_iter()
        .map(|candidate| candidate.label)
        .collect();
    for expected in ["stock", "plane", "line"] {
        assert!(labels.iter().any(|label| label == expected), "{labels:?}");
    }
    let delete = text.find("delete ").unwrap() + "delete ".len();
    assert!(
        analysis
            .complete(delete)
            .candidates
            .iter()
            .any(|candidate| candidate.label == "sheet")
    );
}

#[test]
fn recognizes_static_gradient_stops() {
    let text = format!(
        "{BODY}trail {{ let sheet = plane(bottom = 0mm, top = 700mm, emission = 2, color = gradient(0 #FF0000, 0.5 #00FF00, 1 #0000FF)) }}"
    );
    let analysis = analyze(&text);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
}

#[test]
fn completes_player_color_and_global_numeric_bindings_in_trails() {
    let text = "\
let low = 0mm
let high = 600mm
blade { let body = box(1mm, 1mm, 200mm) }
grip {}
trail {
    let sheet = plane(bottom = low, top = high - 50mm, color = context.playerColor, emission = 1.5)
    let edge = line(z = high, width = 4mm + 4mm, color = context.playerColor)
}
";
    let analysis = analyze(text);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    let labels = |cursor: usize| {
        analysis
            .complete(cursor)
            .candidates
            .into_iter()
            .map(|candidate| candidate.label)
            .collect::<Vec<_>>()
    };
    let bottom = text.find("bottom = ").unwrap() + "bottom = ".len();
    assert!(labels(bottom).iter().any(|label| label == "low"));
    let z = text.find("z = high").unwrap() + "z = ".len();
    assert!(labels(z).iter().any(|label| label == "high"));
    let color = text.find("color = ").unwrap() + "color = ".len();
    assert!(
        labels(color)
            .iter()
            .any(|label| label == "context.playerColor")
    );
}
