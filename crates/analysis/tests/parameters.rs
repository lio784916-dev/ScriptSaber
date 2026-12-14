use scriptsaber_analysis::analyze;
use scriptsaber_model::{Dimension, ValueType};

const BODY: &str = "blade { let section = path2(0mm, 0mm).lineTo(width, 0mm).lineTo(0mm, 20mm).close() let body = section.extrude(700mm) }\ngrip {}\ntrail {}\n";

fn source(declaration: &str) -> String {
    format!("{declaration}\n{BODY}")
}

#[test]
fn invalid_step_is_independent_of_previous_errors() {
    for prefix in ["", "let broken = unknown\n"] {
        let text = source(&format!(
            "{prefix}param width = 32mm range(20mm, 60mm) step(0mm)"
        ));
        let analysis = analyze(&text);
        let width = analysis
            .declarations()
            .iter()
            .find(|d| d.name == "width")
            .unwrap();
        assert_eq!(width.value_type, ValueType::Unknown);
        assert!(
            analysis
                .diagnostics()
                .iter()
                .any(|d| d.range == width.range && d.message.contains("step"))
        );
    }
}

#[test]
fn literals_agree_in_static_and_frame_declarations() {
    let tiny = format!("0.{}1", "0".repeat(400));
    let small = format!("0.{}1", "0".repeat(300));
    let converted = format!("0.{}5mm", "0".repeat(323));
    for (value, dimension) in [
        (tiny.as_str(), None),
        (converted.as_str(), None),
        (small.as_str(), Some(Dimension::Scalar)),
        ("0.000", Some(Dimension::Scalar)),
        ("1mm", Some(Dimension::Length)),
        ("1cm", Some(Dimension::Length)),
        ("1m", Some(Dimension::Length)),
        ("1ms", Some(Dimension::Time)),
        ("1s", Some(Dimension::Time)),
        ("1deg", Some(Dimension::Angle)),
        ("1rad", None),
    ] {
        for frame in [false, true] {
            let binding = format!("let value = {value}");
            let (outer, inner) = if frame {
                ("", binding.as_str())
            } else {
                (binding.as_str(), "")
            };
            let text = format!(
                "{outer} blade {{ let body = box(1mm,1mm,1mm).onFrame {{ {inner} }} }} grip {{}} trail {{}}"
            );
            let expected = dimension.filter(|d| !frame || d.usable_in_frame());
            assert_eq!(
                scriptsaber_lang::open(text.as_bytes()).is_ok(),
                expected.is_some(),
                "{text}"
            );
            let analysis = analyze(&text);
            assert_eq!(
                analysis
                    .declarations()
                    .iter()
                    .find(|d| d.name == "value")
                    .unwrap()
                    .value_type,
                expected.map_or(ValueType::Unknown, ValueType::Number),
                "{text}"
            );
        }
    }
}

#[test]
fn author_analysis_recognizes_parameters() {
    let text = source("param width = 32mm range(20mm, 60mm) step(1mm) label(\"刃の幅\")");
    let analysis = analyze(&text);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    assert!(analysis.declarations().iter().any(
        |item| item.name == "width" && item.value_type == ValueType::Number(Dimension::Length)
    ));
}

#[test]
fn accepts_the_parameter_lab() {
    let analysis = analyze(include_str!(
        "../../lang/tests/fixtures/parameter-lab.scriptsaber"
    ));
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
}

#[test]
fn recognizes_primitive_arguments_and_scene_number_bindings() {
    let source = r#"
        param size = 10mm range(5mm, 15mm) step(1mm)
        blade {
            let half = size / 2
            let a = box(z = half, x = size, y = size)
            let b = cylinder(length = size, radius = half)
            let c = cone(half, length = size)
            let d = torus(tubeRadius = half, majorRadius = size)
            let e = sphere(radius = half)
            let f = tube(size, length = size, innerRadius = half)
        }
        grip {} trail {}
    "#;
    let analysis = analyze(source);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
}
