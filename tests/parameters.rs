use scriptsaber_core::{Dimension, build, open, open_with_parameters};

const BODY: &str = "blade { let section = path2(0mm, 0mm).lineTo(width, 0mm).lineTo(0mm, 20mm).close() let body = section.extrude(700mm) }\ngrip {}\ntrail {}\non frame {}\n";

fn source(declaration: &str) -> String {
    format!("{declaration}\n{BODY}")
}

#[test]
fn parameters_expose_metadata_and_change_geometry() {
    let text = source("param width = 32mm range(20mm, 60mm) step(1mm) label(\"刃の幅\")");
    let default = open(text.as_bytes()).unwrap();
    let parameter = &default.parameters()[0];
    assert_eq!(
        (&*parameter.name, &*parameter.label, parameter.dimension),
        ("width", "刃の幅", Dimension::Length)
    );
    assert_eq!(
        (
            parameter.default,
            parameter.min,
            parameter.max,
            parameter.step
        ),
        (0.032, 0.02, 0.06, 0.001)
    );
    let edited = open_with_parameters(text.as_bytes(), &[0.05]).unwrap();
    assert_ne!(build(&default), build(&edited));
    assert_eq!(
        build(&default),
        build(&open_with_parameters(text.as_bytes(), &[f64::NAN]).unwrap())
    );
    assert_eq!(edited.parameters(), default.parameters());
}

#[test]
fn rejects_invalid_parameter_definitions_and_overrides() {
    for declaration in [
        "param width = 32mm range(60mm, 20mm) step(1mm)",
        "param width = 32mm range(20mm, 60mm) step(0mm)",
        "param width = 32mm range(20mm, 60mm) step(41mm)",
        "param width = 32mm range(20mm, 60mm) step(1)",
        "param width = 70mm range(20mm, 60mm) step(1mm)",
        "param width = missing range(20mm, 60mm) step(1mm)",
    ] {
        assert!(
            open(source(declaration).as_bytes()).is_err(),
            "{declaration}"
        );
    }
    let text = source("param width = 32mm range(20mm, 60mm) step(1mm)");
    assert_eq!(
        open(text.as_bytes()).unwrap().parameters()[0].label,
        "width"
    );
    for values in [&[0.019][..], &[f64::INFINITY], &[0.03, 0.04]] {
        assert!(open_with_parameters(text.as_bytes(), values).is_err());
    }
    assert!(
        open(include_bytes!("../examples/compact-prism-core.scriptsaber"))
            .unwrap()
            .parameters()
            .is_empty()
    );
}

#[test]
fn author_analysis_recognizes_parameters() {
    use scriptsaber_core::analysis::{ValueType, analyze};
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
    let box_source = "param width = 32mm range(20mm, 60mm) step(1mm)\nblade { let body = box(width, 32mm, 700mm) } grip {} trail {} on frame {}";
    let original = open(box_source.as_bytes()).unwrap();
    let changed = open_with_parameters(box_source.as_bytes(), &[0.05]).unwrap();
    assert_ne!(build(&original), build(&changed));
}

#[test]
fn frame_color_uses_parameter_override() {
    use scriptsaber_core::{FramePaint, FrameTarget, FrameUpdate};
    let text = b"param amount = 0 range(0, 1) step(0.1)\nblade { let body = box(1mm, 2mm, 3mm) } grip {} trail {} on frame { blade.body.color(mix(#000000, #FFFFFF, amount)) }";
    let mut updates = [FrameUpdate {
        target: FrameTarget::Mesh(0),
        paint: FramePaint::Solid([0; 3]),
    }];
    let definition = open_with_parameters(text, &[1.0]).unwrap();
    definition
        .frame_program()
        .unwrap()
        .evaluate(0.0, &mut updates)
        .unwrap();
    assert_eq!(updates[0].paint, FramePaint::Solid([255; 3]));
}

#[test]
fn parameter_lab_each_type_changes_the_expected_output() {
    use scriptsaber_core::{FramePaint, FrameTarget, FrameUpdate, analysis::analyze};
    let source = include_str!("../examples/parameter-lab.scriptsaber");
    let base = open(source.as_bytes()).unwrap();
    assert_eq!(
        base.parameters()
            .iter()
            .map(|p| p.dimension)
            .collect::<Vec<_>>(),
        [
            Dimension::Scalar,
            Dimension::Length,
            Dimension::Angle,
            Dimension::Time,
            Dimension::Speed
        ]
    );
    assert!(
        analyze(source).diagnostics().is_empty(),
        "{:?}",
        analyze(source).diagnostics()
    );
    let changed = |index: usize, value: f64| {
        let mut values = [f64::NAN; 5];
        values[index] = value;
        open_with_parameters(source.as_bytes(), &values).unwrap()
    };
    assert_ne!(
        base.trails()[0].opacity(),
        changed(0, 0.2).trails()[0].opacity()
    );
    assert_ne!(build(&base), build(&changed(1, 0.06)));
    assert_ne!(
        base.meshes()[0].surface().unwrap().matcap.unwrap().lights()[0].direction,
        changed(2, 45.0).meshes()[0]
            .surface()
            .unwrap()
            .matcap
            .unwrap()
            .lights()[0]
            .direction
    );
    assert_ne!(
        base.trails()[0].duration_s(),
        changed(3, 0.4).trails()[0].duration_s()
    );
    let color = |definition: &scriptsaber_core::SaberDefinition| {
        let mut update = [FrameUpdate {
            target: FrameTarget::Mesh(0),
            paint: FramePaint::Solid([0; 3]),
        }];
        definition
            .frame_program()
            .unwrap()
            .evaluate(4.0, &mut update)
            .unwrap();
        update[0].paint
    };
    assert_ne!(color(&base), color(&changed(4, 4.0)));
}
