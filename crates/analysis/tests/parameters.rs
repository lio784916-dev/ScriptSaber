use scriptsaber_analysis::analyze;
use scriptsaber_model::{Dimension, ValueType};

const BODY: &str = "blade { let section = path2(0mm, 0mm).lineTo(width, 0mm).lineTo(0mm, 20mm).close() let body = section.extrude(700mm) }\ngrip {}\ntrail {}\n";

fn source(declaration: &str) -> String {
    format!("{declaration}\n{BODY}")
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
