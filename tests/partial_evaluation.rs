use std::fmt::Write;

use scriptsaber_core::{evaluate_geometry, geometry_scene, geometry_steps, open};

const ETCHED: &str = include_str!("../examples/design/etched-saber.scriptsaber");

#[test]
fn complete_geometry_uses_the_strict_steps_and_selected_scenes() {
    let bytes = ETCHED.as_bytes();
    let steps = geometry_steps(bytes).unwrap();
    for stop in [0, 4, 7, 14, steps.len()] {
        let result = evaluate_geometry(bytes, stop).unwrap();
        assert_eq!(result.steps, steps);
        assert_eq!(result.displayed_stop, stop);
        assert_eq!(result.scene, geometry_scene(bytes, stop).unwrap());
        assert!(result.halt.is_none());
        for step in result.steps {
            assert_eq!(&ETCHED[step.name_span.clone()], step.operation);
            assert!(ETCHED[step.call_span].ends_with(')') || step.operation == "delete");
        }
    }
}

#[test]
fn incomplete_receiver_keeps_prefix_without_claiming_the_following_let() {
    let source = format!(
        "\u{feff}{}",
        ETCHED.replace('\n', "\r\n").replace(
            "section.extrude(700mm, endScale = 0.15).material(etchedSteel)",
            "section.\r\n    // 日本語: let example = box(1mm, 1mm, 1mm)",
        ),
    );
    let bytes = source.as_bytes();
    let original = ETCHED.as_bytes();
    let result = evaluate_geometry(bytes, 14).unwrap();
    assert_eq!(result.displayed_stop, 6);
    assert_eq!(result.steps.len(), 6);
    assert_eq!(
        result.scene.meshes,
        geometry_scene(original, 6).unwrap().meshes
    );
    let section = result.scene.section.unwrap();
    assert!(section.closed);
    assert_eq!(section.handles.len(), 5);
    let halt = result.halt.unwrap();
    assert_eq!(halt.diagnostic, open(bytes).unwrap_err());
    let operation = halt.operation.unwrap();
    let after_dot = source.find("section.").unwrap() + "section.".len();
    assert_eq!(operation.name, "");
    assert_eq!(operation.target.as_deref(), Some("blade.body"));
    assert_eq!(operation.name_span, after_dot..after_dot);
    assert_eq!(halt.span, operation.name_span);

    let earlier = evaluate_geometry(bytes, 2).unwrap();
    assert_eq!(earlier.displayed_stop, 2);
    assert_eq!(earlier.scene, geometry_scene(original, 2).unwrap());
    assert!(earlier.halt.is_some());

    let same_line = "blade { let section = path2(0mm, 0mm).lineTo(5mm, 0mm).lineTo(0mm, 5mm).close() let body = section. let rib = box(1mm, 1mm, 1mm) }";
    let result = evaluate_geometry(same_line.as_bytes(), 5).unwrap();
    assert_eq!(result.displayed_stop, 4);
    let operation = result.halt.unwrap().operation.unwrap();
    let after_dot = same_line.find("section.").unwrap() + "section.".len();
    assert_eq!(operation.name_span, after_dot..after_dot);
    assert_eq!(operation.name, "");
}

#[test]
fn failed_calls_do_not_publish_unfinished_geometry() {
    let source = ETCHED.replace(".material(etchedSteel)", ".material(missing)");
    let result = evaluate_geometry(source.as_bytes(), 14).unwrap();
    assert_eq!(result.displayed_stop, 7);
    assert_eq!(result.scene, geometry_scene(ETCHED.as_bytes(), 7).unwrap());
    let halt = result.halt.unwrap();
    assert_eq!(halt.diagnostic, open(source.as_bytes()).unwrap_err());
    assert_eq!(&source[halt.span], "missing");
    let operation = halt.operation.unwrap();
    assert_eq!(operation.name, "material");
    assert_eq!(&source[operation.name_span], "material");
    assert_eq!(operation.target.as_deref(), Some("blade.body"));

    let invalid_close = "blade { let line = path2(0mm, 0mm).lineTo(1mm, 1mm).close() }";
    let result = evaluate_geometry(invalid_close.as_bytes(), 3).unwrap();
    assert_eq!(result.displayed_stop, 2);
    assert!(!result.scene.section.unwrap().closed);
    let halt = result.halt.unwrap();
    assert_eq!(halt.diagnostic, open(invalid_close.as_bytes()).unwrap_err());
    let operation = halt.operation.unwrap();
    assert_eq!(&invalid_close[operation.name_span], "close");
    assert_eq!(&invalid_close[halt.span], "path2");

    for (end_scale, span) in [("1.15", "1.15"), ("💥", "💥")] {
        let source = ETCHED.replace("0.15", end_scale);
        let result = evaluate_geometry(source.as_bytes(), 8).unwrap();
        assert_eq!(result.displayed_stop, 6);
        let halt = result.halt.unwrap();
        assert_eq!(&source[halt.span], span);
        assert_eq!(halt.operation.unwrap().name, "extrude");
    }
}

#[test]
fn incomplete_arguments_point_before_the_next_declaration() {
    for (expression, operation, stop) in [
        ("box(", "box", 1),
        ("box(1mm, 1mm, 1mm).material(", "material", 2),
    ] {
        let source = format!(
            "blade {{ let a = box(1mm, 1mm, 1mm) let b = {expression}\r\n\
             // 日本語: let is trivia here\r\nlet c = box(1mm, 1mm, 1mm) }}"
        );
        let result = evaluate_geometry(source.as_bytes(), 5).unwrap();
        assert_eq!(result.displayed_stop, stop);
        let halt = result.halt.unwrap();
        let missing = source.find("\r\n").unwrap();
        assert_eq!(halt.span, missing..missing);
        assert_eq!(halt.diagnostic, open(source.as_bytes()).unwrap_err());
        let failure = halt.operation.unwrap();
        assert_eq!(failure.name, operation);
        assert_eq!(&source[failure.name_span], operation);
        assert_eq!(failure.target.as_deref(), Some("blade.b"));
    }
}

#[test]
fn reports_the_failing_nested_surface_and_frame_operations() {
    let prefix = "blade { let a = box(1mm, 1mm, 1mm) }\n";
    for (suffix, operation, target) in [
        ("let bad = material().emission(9)", "emission", None),
        ("let bad = matcap().light(angle = 361deg", "light", None),
        (
            "let grain = texture.noise(scale = 1mm, seed = 1)\n\
             let bad = material().texture(grain.range(0.5, 1.25))",
            "range",
            None,
        ),
        (
            "let grain = texture.noise(scale = 1mm, seed = 1)\n\
             let bad = material().texture(grain.toNormal(height = 1mm))",
            "texture",
            None,
        ),
        (
            "on frame { blade.a.color(mix(#000000, #FFFFFF, 1mm)) }",
            "mix",
            Some("blade.a"),
        ),
        (
            "on frame { let ratio = saber.speed / (1m / 0s) }",
            "/",
            None,
        ),
        ("on frame { let clipped = 1mm.clamp(0, 1) }", "clamp", None),
    ] {
        let source = format!("{prefix}{suffix}");
        let result = evaluate_geometry(source.as_bytes(), 5).unwrap();
        assert_eq!(result.displayed_stop, 1, "{suffix}");
        let halt = result.halt.unwrap();
        assert_eq!(halt.diagnostic, open(source.as_bytes()).unwrap_err());
        let failure = halt.operation.unwrap();
        assert_eq!(failure.name, operation, "{suffix}");
        assert_eq!(&source[failure.name_span.clone()], operation);
        assert_eq!(failure.target.as_deref(), target);
        if operation == "/" {
            assert_eq!(failure.name_span.start, source.rfind('/').unwrap());
        }
    }
}

#[test]
fn zero_and_empty_post_delete_scenes_are_available_prefix_results() {
    let source = b"blade { let box1 = box(1mm, 2mm, 3mm) delete box1 let box2 = box(";
    let result = evaluate_geometry(source, 5).unwrap();
    assert_eq!(result.displayed_stop, 2);
    assert!(result.scene.meshes.is_empty());
    assert!(result.scene.section.is_none());
    let halt = result.halt.unwrap();
    assert_eq!(halt.span, source.len()..source.len());
    assert_eq!(
        halt.operation.unwrap().target.as_deref(),
        Some("blade.box2")
    );
    let zero = evaluate_geometry(source, 0).unwrap();
    assert_eq!(zero.displayed_stop, 0);
    assert!(zero.scene.meshes.is_empty());

    let result = evaluate_geometry(b"blade { let a = box(", 6).unwrap();
    assert_eq!(result.displayed_stop, 0);
    assert!(result.steps.is_empty());
    assert!(result.scene.meshes.is_empty());
    assert_eq!(result.halt.unwrap().operation.unwrap().name, "box");
    assert_eq!(
        evaluate_geometry(b"\xff", 0).unwrap_err(),
        open(b"\xff").unwrap_err()
    );
}

#[test]
fn legacy_box_is_captured_only_if_there_is_capacity_for_it() {
    let mut source = String::from("saber 0.0 grip {");
    for mesh in 0..32 {
        source.push_str(&format!(" let m{mesh} = box(1mm, 2mm, 3mm)"));
    }
    source.push_str(" } blade { box { size = (1mm, 2mm, 3mm) } }");
    let result = evaluate_geometry(source.as_bytes(), 33).unwrap();
    assert_eq!(result.displayed_stop, 32);
    assert_eq!(result.steps.len(), 32);
    assert_eq!(result.scene.meshes.len(), 32);
    let halt = result.halt.unwrap();
    assert_eq!(halt.diagnostic, open(source.as_bytes()).unwrap_err());
    assert!(halt.diagnostic.message.contains("32 live meshes"));
    let operation = halt.operation.unwrap();
    assert_eq!(&source[operation.name_span], "box");
    assert_eq!(operation.target.as_deref(), Some("blade.blade"));
}

#[test]
fn coordinate_provenance_distinguishes_literals_shared_names_and_expressions() {
    let source = format!(
        "\u{feff}let controlX = -15mm\r\n{}",
        ETCHED
            .replace('\n', "\r\n")
            .replace(
                "let section = path2",
                "let alias = controlX\r\n    let section = path2"
            )
            .replace("(-15mm, 8mm)", "(alias, // 制御点\r\n +0.8cm)")
            .replace("(15mm, 8mm)", "((-2 * controlX + alias), (8mm))"),
    );
    let bytes = source.as_bytes();
    let strict = open(bytes).unwrap();
    assert_eq!(strict, open(ETCHED.as_bytes()).unwrap());
    let result = evaluate_geometry(bytes, 4).unwrap();
    assert!(result.halt.is_none());
    let section = result.scene.section.unwrap();
    let first = &section.handles[1];
    assert_eq!(first.position_m, [-0.015, 0.008]);
    assert_eq!(&source[first.role_span.clone().unwrap()], "control1");
    assert_eq!(
        &source[first.argument_span.clone()],
        "(alias, // 制御点\r\n +0.8cm)"
    );
    let [x, y] = &first.provenance;
    assert_eq!(&source[x.expression_span.clone()], "alias");
    assert!(x.editable.is_none());
    assert!(first.coordinates[0].is_none());
    let [reference] = x.references.as_slice() else {
        panic!("expected one binding reference")
    };
    assert_eq!(&source[reference.reference_span.clone()], "alias");
    assert_eq!(
        reference.binding_span.start,
        source.find("let alias").unwrap() + "let ".len()
    );
    assert_eq!(&source[y.expression_span.clone()], "+0.8cm");
    let edit = y.editable.as_ref().unwrap();
    assert_eq!(&source[edit.number_span.clone()], "+0.8");
    assert_eq!(edit.unit, "cm");
    assert_eq!(first.coordinates[1].as_ref(), Some(&edit.number_span));

    let second = &section.handles[2];
    assert_eq!(second.position_m, [0.015, 0.008]);
    assert_eq!(second.coordinates, [None, None]);
    assert_eq!(
        &source[second.provenance[0].expression_span.clone()],
        "(-2 * controlX + alias)"
    );
    assert_eq!(
        second.provenance[0]
            .references
            .iter()
            .map(|reference| (
                &source[reference.reference_span.clone()],
                &source[reference.binding_span.clone()]
            ))
            .collect::<Vec<_>>(),
        [("controlX", "controlX"), ("alias", "alias")],
    );
    assert_eq!(
        &source[second.provenance[1].expression_span.clone()],
        "(8mm)"
    );
    assert_eq!(result.steps[3].operation, "cubicTo");
    assert_eq!(&source[result.steps[3].name_span.clone()], "cubicTo");
}

#[test]
fn coordinates_require_resolved_length_expressions_in_their_scope() {
    for (coordinate, message, operation) in [
        ("15deg", "requires a length", "cubicTo"),
        ("15b", "expected a unit", "cubicTo"),
        ("-15", "requires a length", "cubicTo"),
        ("(1s + 1mm)", "cannot add time and length", "+"),
        ("(1m / 0)", "division by zero", "/"),
        ("(2m / 1s)", "requires a length", "cubicTo"),
        ("missing", "unknown number `missing`", "cubicTo"),
    ] {
        let source = ETCHED.replacen("-15mm", coordinate, 1);
        let result = evaluate_geometry(source.as_bytes(), 4).unwrap();
        assert_eq!(result.displayed_stop, 3, "{coordinate}");
        let halt = result.halt.unwrap();
        assert_eq!(halt.diagnostic, open(source.as_bytes()).unwrap_err());
        assert!(
            halt.diagnostic.message.contains(message),
            "{coordinate}: {}",
            halt.diagnostic
        );
        assert_eq!(halt.operation.unwrap().name, operation);
    }

    let source = format!(
        "let controlX = 1m\n{}",
        ETCHED
            .replace(
                "let section = path2",
                "let controlX = -15mm\n    let section = path2"
            )
            .replacen("-15mm, 8mm", "controlX, 8mm", 1)
    );
    assert_eq!(
        open(source.as_bytes()).unwrap(),
        open(ETCHED.as_bytes()).unwrap()
    );
    let shadowed = source.replace("let controlX = -15mm", "let controlX = box(1mm, 2mm, 3mm)");
    assert!(
        open(shadowed.as_bytes())
            .unwrap_err()
            .message
            .contains("unknown number `controlX`")
    );
}

#[test]
fn attributes_geometry_failures_to_the_precise_section() {
    let triangle = "path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()";
    let invalid = format!("blade {{ let edge = {triangle} }}");
    let halt = evaluate_geometry(invalid.as_bytes(), 3)
        .unwrap()
        .halt
        .unwrap();
    assert!(halt.can_depend_on_path("blade.edge"));
    assert!(!halt.can_depend_on_path("grip.edge"));

    let small = format!("0.{}1mm", "0".repeat(41));
    let triangle = triangle.replace("2mm, 0mm", &format!("2mm, {small}"));
    for suffix in [
        "edge.extrude(50mm, endScale = 0.25)",
        "edge.extrude(50mm).move(y = 1mm)",
    ] {
        let source = format!("blade {{ let edge = {triangle} let body = {suffix} }}");
        let halt = evaluate_geometry(source.as_bytes(), 3)
            .unwrap()
            .halt
            .unwrap();
        assert!(halt.can_depend_on_path("blade.edge"));
        assert!(!halt.can_depend_on_path("blade.body"));
    }

    for suffix in [".material(missing)", ".move(z = 100000000000m)"] {
        let source =
            format!("blade {{ let edge = {triangle} let body = edge.extrude(50mm){suffix} }}");
        let halt = evaluate_geometry(source.as_bytes(), 3)
            .unwrap()
            .halt
            .unwrap();
        assert!(!halt.can_depend_on_path("blade.edge"));
    }
}

#[test]
fn a_vertex_budget_failure_depends_on_pending_and_live_extrusion_paths() {
    let mut source = String::from(
        "blade {
let unused = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 1mm).close()
         let obsolete = unused.extrude(1mm)
delete obsolete
         let ring = path2(100mm, 0mm)",
    );
    for index in 1..128 {
        let angle = f64::from(index) * std::f64::consts::TAU / 128.0;
        writeln!(
            source,
            ".lineTo({:.6}mm, {:.6}mm)",
            100.0 * angle.cos(),
            100.0 * angle.sin()
        )
        .unwrap();
    }
    source.push_str(
        ".close()
",
    );
    for index in 0..26 {
        writeln!(source, "let part{index} = ring.extrude(1mm)").unwrap();
    }
    let pending_ring = source
        [source.find("let ring = ").unwrap()..source.find("let part0 = ").unwrap()]
        .replacen("let ring", "let pending", 1);
    source.push_str(&pending_ring);
    source.push_str("let overflow = pending.extrude(1mm) }");
    let halt = evaluate_geometry(source.as_bytes(), 3)
        .unwrap()
        .halt
        .unwrap();
    assert!(halt.diagnostic.message.contains("live vertices"));
    assert!(halt.can_depend_on_path("blade.ring"));
    assert!(halt.can_depend_on_path("blade.pending"));
    assert!(!halt.can_depend_on_path("blade.unused"));
}
