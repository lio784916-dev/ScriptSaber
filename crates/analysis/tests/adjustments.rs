use scriptsaber_analysis::{Scope, analyze};
use scriptsaber_model::{Dimension, ValueType};

const BODY: &str = "blade { let body = box(10mm, 20mm, 40mm) }\ngrip {}\ntrail {}\n";
const WIDTH: &str = "param width = 10mm range(0mm, 40mm) step(1mm)\n";

#[test]
fn accepts_adjustments_at_each_top_level_boundary() {
    let body = format!("{WIDTH}{BODY}");
    let adjustment = "adjust { thickness = (3mm / 2mm) length = 0.5 // comment\r\n\
                      trailLength = 2 trailOpacity = 0 trailColor = #aBcDeF showTrail = false\n\
                      param.width = 2cm }\n";
    for at in [0, WIDTH.len(), body.find("grip").unwrap(), body.len()] {
        let text = format!(
            "\u{feff}meta {{\"note\":\"adjust {{ nonsense }}\"}} // adjust {{ also ignored }}\n{}{adjustment}{}",
            &body[..at],
            &body[at..]
        );
        assert!(analyze(&text).diagnostics().is_empty());
    }
}

#[test]
fn reports_invalid_adjustments() {
    for (adjustment, _offending, message) in
        include!("../../lang/tests/fixtures/invalid_adjustments.rs")
    {
        let text = format!("{WIDTH}{BODY}{adjustment}");
        let analysis = analyze(&text);
        assert!(
            analysis
                .diagnostics()
                .iter()
                .any(|error| error.message.contains(message)),
            "{adjustment}: {:?}",
            analysis.diagnostics()
        );
    }
}

#[test]
fn recovery_reports_independent_errors_and_links_forward_parameter_references() {
    let text = format!(
        "\u{feff}adjust {{\r\nthickness = (1 +\r\nlength = 3\r\ntrailOpacity = 1mm\r\n\
            trailColor = #BADA\r\nshowTrail = maybe\r\nparam.width = 2cm\r\n\
            param.unknown = 1\r\nlength = 1\r\n{WIDTH}{BODY}"
    );
    let analysis = analyze(&text);
    for (offending, message) in [
        ("3", "range"),
        ("1mm\r\ntrailColor", "unitless"),
        ("#BADA", "#RRGGBB"),
        ("maybe", "true"),
        ("unknown", "unknown parameter"),
        ("length = 1", "duplicate adjustment key"),
        ("param width", "closing brace"),
    ] {
        let start = text.find(offending).unwrap();
        let errors: Vec<_> = analysis
            .diagnostics()
            .iter()
            .filter(|e| e.range.start == start)
            .collect();
        assert_eq!(errors.len(), 1, "{offending}: {:?}", analysis.diagnostics());
        assert!(errors[0].message.contains(message), "{:?}", errors[0]);
    }
    let width_reference = text.find("param.width").unwrap() + "param.".len();
    let width_declaration = text.find("param width").unwrap() + "param ".len();
    assert!(analysis.references().iter().any(|reference| {
        reference.range == (width_reference..width_reference + 5)
            && reference.declaration == (width_declaration..width_declaration + 5)
    }));
    assert_eq!(
        analysis.scope_at(text.find("trailColor").unwrap()),
        Some(Scope::Adjust)
    );
    assert_eq!(
        analysis.scope_at(text.find("let body").unwrap()),
        Some(Scope::Blade)
    );
    assert_eq!(analysis.scope_at(width_declaration), Some(Scope::Global));
    assert!(
        analysis
            .declarations()
            .iter()
            .any(|d| d.range.start == width_declaration
                && d.value_type == ValueType::Number(Dimension::Length))
    );
}

#[test]
fn completes_adjustment_keys_forward_parameters_and_literal_values() {
    let complete = |input: &str| {
        let cursor = input.find('|').unwrap();
        let source = input.replacen('|', "", 1);
        let completion = analyze(&source).complete(cursor);
        for candidate in &completion.candidates {
            assert!(candidate.replacement.start <= cursor && cursor <= candidate.replacement.end);
            assert!(source.get(candidate.replacement.clone()).is_some());
        }
        (source, completion.candidates)
    };
    let (_, items) = complete(&format!("adjust {{ | }}\n{WIDTH}let global = 5mm\n{BODY}"));
    assert_eq!(
        items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        [
            "length",
            "param.width",
            "showTrail",
            "thickness",
            "trailColor",
            "trailEmission",
            "trailLength",
            "trailOpacity"
        ]
    );
    assert_eq!(items[1].value_type, ValueType::Number(Dimension::Length));
    let (mut source, items) = complete(&format!(
        "adjust {{ thickness = (\nparam.w|i = 2cm }}\n{WIDTH}{BODY}"
    ));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "param.width");
    source.replace_range(items[0].replacement.clone(), &items[0].insert_text);
    assert!(source.contains("param.width = 2cm"));
    let (_, items) = complete("adjust { trailLength = 1 trailO| }");
    assert_eq!(items[0].insert_text, "trailOpacity = ");
    let (_, items) = complete("adjust { showTrail = f| }");
    assert_eq!(items[0].insert_text, "false");
    let (_, items) = complete(&format!("adjust {{ param.width = 2| }}\n{WIDTH}{BODY}"));
    assert!(items.iter().any(|item| item.label == "mm"));
    assert!(complete("adjust { // trailO|\n }").1.is_empty());
}
