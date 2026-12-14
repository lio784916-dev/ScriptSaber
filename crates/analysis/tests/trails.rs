use scriptsaber_analysis::{Scope, analyze};
use scriptsaber_model::ValueType;

const BODY: &str = "blade { let body = box(1mm, 1mm, 1mm) }\ngrip {}\n";

fn source(trail: &str) -> String {
    format!("{BODY}trail {{ {trail} }}\n")
}

#[test]
fn unclosed_trail_keeps_dedented_trail_constructors() {
    for tail in ["", "}"] {
        let text = format!(
            "{BODY}trail {{\n    let a = stock\nlet b = line(z = 1mm, width = 1mm)\nlet c = plane(bottom = 0mm, top = 1mm)\n{tail}"
        );
        let analysis = analyze(&text);
        assert_eq!(
            analysis
                .declarations()
                .iter()
                .filter(|d| d.scope == Scope::Trail && d.value_type == ValueType::Trail)
                .count(),
            3
        );
        assert_eq!(analysis.diagnostics().len(), usize::from(tail.is_empty()));
    }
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
fn constant_stops_are_checked_before_rounding_even_after_an_earlier_error() {
    for (stops, valid) in [
        ("0 #111111, 1.00000001 #222222", false),
        ("0.50000001 #111111, 0.5 #222222", false),
        ("0 #111111, 0.5 #222222, 0.5 #333333, 1 #444444", true),
        (
            "0 #111111, 0 #222222, 0 #333333, 0 #444444, 0 #555555",
            false,
        ),
    ] {
        for tail in [
            format!(", color = gradient({stops}))"),
            format!(").onFrame {{ self.color(gradient({stops})) }}"),
        ] {
            let text = source(&format!("let edge = line(z = 0mm, width = 1mm{tail}"));
            assert_eq!(
                scriptsaber_lang::open(text.as_bytes()).is_ok(),
                valid,
                "{text}"
            );
            let broken = format!("let broken = missing\n{text}");
            assert_eq!(
                analyze(&broken).diagnostics().len(),
                if valid { 1 } else { 2 },
                "{text}"
            );
        }
    }
}

#[test]
fn trail_limits_agree_before_rounding_and_after_recovery() {
    for (width, duration, valid) in [
        ("100mm", "2s", true),
        ("99.999999mm", "1.99999999s", true),
        ("100.000001mm", "2s", false),
        ("100mm", "2.00000001s", false),
    ] {
        let text = source(&format!(
            "let edge = line(z = 0mm, width = {width}, duration = {duration})"
        ));
        assert_eq!(scriptsaber_lang::open(text.as_bytes()).is_ok(), valid);
        let broken = format!("let broken = missing\n{text}");
        let analysis = analyze(&broken);
        assert_eq!(
            analysis.declarations().last().unwrap().value_type == ValueType::Trail,
            valid
        );
    }
}

#[test]
fn recognizes_static_gradient_stops() {
    let text = format!(
        "{BODY}trail {{ let sheet = plane(bottom = 0mm, top = 700mm, emission = 2, color = gradient(0 #FF0000, 0.5 #00FF00, 1 #0000FF)) }}"
    );
    let analysis = analyze(&text);
    assert_eq!(
        analysis
            .declarations()
            .iter()
            .find(|d| d.name == "sheet")
            .unwrap()
            .value_type,
        ValueType::Trail
    );
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
}

#[test]
fn static_arguments_use_globals_even_when_shadowed_by_live_trails() {
    let text = format!("let high = 6mm let tint = #112233 let stop = 0.5 {BODY}trail {{
        let high = stock
        let tint = plane(bottom = 0mm, top = high, blend = alpha)
        let edge = line(z = high, width = 1mm, color = gradient(0 tint, stop context.playerColor), blend = additive)
        delete high delete tint
        let other = line(z = high, width = 1mm, color = tint)
    }}");
    scriptsaber_lang::open(text.as_bytes()).unwrap();
    let analysis = analyze(&text);
    for d in analysis
        .declarations()
        .iter()
        .filter(|d| d.scope == Scope::Trail)
    {
        assert_eq!(d.value_type, ValueType::Trail, "{}", d.name);
    }
    for (name, count) in [("high", 3), ("tint", 2), ("stop", 1)] {
        let global = text.find(name).unwrap();
        assert_eq!(
            analysis
                .references()
                .iter()
                .filter(|r| r.declaration.start == global)
                .count(),
            count
        );
    }
    let z = text.find("z = high").unwrap() + 4;
    assert!(
        analysis
            .complete(z)
            .candidates
            .iter()
            .any(|c| c.label == "high")
    );
    let blend = text.find("blend = ").unwrap() + 8;
    assert_eq!(
        analysis
            .complete(blend)
            .candidates
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        ["additive", "alpha"]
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
