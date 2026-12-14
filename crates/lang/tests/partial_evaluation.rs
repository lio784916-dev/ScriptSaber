use std::fmt::Write;

use scriptsaber_lang::{evaluate_geometry, geometry_scene, geometry_steps, open};

#[test]
fn pattern_budget_failure_reports_live_usage_and_keeps_the_unexpanded_scene() {
    let prefix = "blade { let used = sphere(20mm, segments = 64, rings = 32).flat()
        let body = torus(8mm, 2mm)";
    for (call, operation, base, breakdown) in [
        (
            ".radial(16)",
            "radial",
            561,
            ".radial(16) needs 561 * 16 = 8976 vertices",
        ),
        (
            ".linear(16, y = 2mm)",
            "linear",
            561,
            ".linear(16) needs 561 * 16 = 8976 vertices",
        ),
        (
            ".linear(8, x = 2mm).mirror(x)",
            "mirror",
            4488,
            ".mirror(x) needs 4488 * 2 = 8976 vertices",
        ),
    ] {
        let source = format!("{prefix}{call} }}");
        let result = evaluate_geometry(source.as_bytes(), usize::MAX).unwrap();
        assert_eq!(result.displayed_stop, result.steps.len());
        assert_eq!(result.scene.meshes[0].positions_m.len(), 11904);
        assert_eq!(result.scene.meshes[1].positions_m.len(), base);
        let halt = result.halt.unwrap();
        assert_eq!(halt.diagnostic, open(source.as_bytes()).unwrap_err());
        assert_eq!(&source[halt.span], operation);
        assert_eq!(halt.operation.unwrap().name, operation);
        assert_eq!(
            halt.diagnostic.message,
            format!("vertex limit exceeded (20000): {breakdown} (used 11904)")
        );
    }
}

#[test]
fn merge_transfers_path_provenance_and_a_rejected_merge_keeps_all_sources() {
    let mut prefix = String::from(
        "blade { let first = path2(1mm, 0mm).lineTo(2mm, 8mm)
        let second = path2(2mm, 0mm).lineTo(1mm, 8mm)
        let a = first.lathe() let b = second.lathe()",
    );
    let invalid = format!("{prefix} let combined = merge(a, b, a) }}");
    let result = evaluate_geometry(invalid.as_bytes(), usize::MAX).unwrap();
    assert_eq!(
        result
            .scene
            .meshes
            .iter()
            .map(|mesh| mesh.name.as_str())
            .collect::<Vec<_>>(),
        ["blade.a", "blade.b"]
    );
    assert_eq!(result.halt.unwrap().operation.unwrap().name, "merge");
    prefix.push_str(" let combined = merge(a, b).radial(64).mirror(y) }");
    let result = evaluate_geometry(prefix.as_bytes(), usize::MAX).unwrap();
    assert_eq!(result.scene.meshes.len(), 1);
    assert_eq!(result.scene.meshes[0].name, "blade.combined");
    let halt = result.halt.unwrap();
    assert!(halt.can_depend_on_path("blade.first"));
    assert!(halt.can_depend_on_path("blade.second"));
    assert_eq!(halt.operation.unwrap().name, "mirror");
}

const ETCHED: &str = include_str!("fixtures/etched-saber.scriptsaber");

#[test]
fn complete_geometry_uses_the_strict_steps_and_selected_scenes() {
    let bytes = ETCHED.as_bytes();
    let steps = geometry_steps(bytes).unwrap();
    for stop in 0..=steps.len() {
        let result = evaluate_geometry(bytes, stop).unwrap();
        assert_eq!(result.steps, steps);
        assert_eq!(result.displayed_stop, stop);
        assert_eq!(result.scene, geometry_scene(bytes, stop).unwrap());
        for mesh in &result.scene.meshes {
            let block = match mesh.kind {
                scriptsaber_model::MeshKind::Blade => "blade.",
                scriptsaber_model::MeshKind::Grip => "grip.",
            };
            assert!(mesh.name.starts_with(block));
            assert_eq!(steps[mesh.creation_stop - 1].target.as_ref(), mesh.name);
        }
        assert!(result.halt.is_none());
        for step in result.steps {
            assert_eq!(&ETCHED[step.name_span.clone()], step.operation);
            assert!(
                ETCHED[step.call_span].ends_with(')')
                    || step.operation == "delete"
                    || step.operation == "let"
            );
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
    let result = evaluate_geometry(bytes, 24).unwrap();
    assert_eq!(result.displayed_stop, 20);
    assert_eq!(result.steps.len(), 20);
    assert_eq!(
        result.scene.meshes,
        geometry_scene(original, 20).unwrap().meshes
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

    let earlier = evaluate_geometry(bytes, 16).unwrap();
    assert_eq!(earlier.displayed_stop, 16);
    assert_eq!(earlier.scene, geometry_scene(original, 16).unwrap());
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
fn unfinished_methods_keep_the_dot_and_the_last_successful_geometry() {
    let frame = "blade { let body = box(1mm, 1mm, 1mm).onFrame { self.";
    let valid = format!("{frame}color(#ffffff) }} }} grip {{}} trail {{}}");
    let complete = evaluate_geometry(valid.as_bytes(), usize::MAX).unwrap();
    assert!(complete.halt.is_none() && complete.frame.is_some());
    for (prefix, target) in [
        (frame, Some("blade.body")),
        ("blade { let body = box(1mm, 1mm, 1mm).", Some("blade.body")),
        (
            "blade { let body = box(1mm, 1mm, 1mm) } let t = texture.",
            None,
        ),
    ] {
        for suffix in [
            "",
            " ",
            "//one\nlet x = 1 }",
            "//💥\nlet x = 1 }",
            "\nevent pulse = when true",
        ] {
            let source = format!("{prefix}{suffix}");
            let result = evaluate_geometry(source.as_bytes(), usize::MAX).unwrap();
            assert_eq!(result.steps, complete.steps);
            assert_eq!(result.scene, complete.scene);
            let halt = result.halt.unwrap();
            assert_eq!(halt.diagnostic, open(source.as_bytes()).unwrap_err());
            let operation = halt.operation.unwrap();
            assert_eq!(operation.name_span, prefix.len()..prefix.len(), "{source}");
            assert_eq!(operation.target.as_deref(), target);
            assert!(operation.name.is_empty());
            assert_eq!(halt.span, operation.name_span);
        }
    }
}

#[test]
fn frame_update_uses_the_written_method_name_after_trivia() {
    for name in ["col", "color"] {
        let source = format!(
            "meta {{\"名\":\"刀\"}} blade {{ let body = box(1mm, 1mm, 1mm).onFrame {{ self. //💥\n {name}("
        );
        let result = evaluate_geometry(source.as_bytes(), usize::MAX).unwrap();
        let halt = result.halt.unwrap();
        let operation = halt.operation.unwrap();
        assert_eq!(operation.name, name);
        assert_eq!(&source[operation.name_span], name);
        assert_eq!(operation.target.as_deref(), Some("blade.body"));
        assert!(source.get(halt.span).is_some());
        assert_eq!(&source[result.steps[0].name_span.clone()], "box");
        assert_eq!(
            &source[result.steps[0].call_span.clone()],
            "box(1mm, 1mm, 1mm)"
        );
    }
}

#[test]
fn failed_calls_do_not_publish_unfinished_geometry() {
    let source = ETCHED.replace(".material(etchedSteel)", ".material(missing)");
    let result = evaluate_geometry(source.as_bytes(), 24).unwrap();
    assert_eq!(result.displayed_stop, 21);
    assert_eq!(result.scene, geometry_scene(ETCHED.as_bytes(), 21).unwrap());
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
        let result = evaluate_geometry(source.as_bytes(), 22).unwrap();
        assert_eq!(result.displayed_stop, 20);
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
    for (suffix, operation, target, completed) in [
        ("let bad = material().emission(9)", "emission", None, 2),
        (
            "let bad = material().roughness(361deg)",
            "roughness",
            None,
            2,
        ),
        (
            "let grain = texture.noise(scale = 1mm, seed = 1)\n\
             let bad = material().texture(grain.range(0.5, 1.25))",
            "range",
            None,
            3,
        ),
        (
            "let grain = texture.noise(scale = 1mm, seed = 1)\n\
             let bad = material().texture(grain.toNormal(height = 1mm))",
            "texture",
            None,
            4,
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm).onFrame { self.color(mix(#000000, #FFFFFF, 1mm)) }",
            "mix",
            Some("blade.a"),
            1,
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm).onFrame { let ratio = saber.speed / (1m / 0s) }",
            "/",
            Some("blade.a"),
            1,
        ),
        (
            "blade { let a = box(1mm, 1mm, 1mm).onFrame { let clipped = 1mm.clamp(0, 1) }",
            "clamp",
            Some("blade.a"),
            1,
        ),
    ] {
        let source = if suffix.starts_with("blade") {
            suffix.to_owned()
        } else {
            format!("{prefix}{suffix}")
        };
        let result = evaluate_geometry(source.as_bytes(), 5).unwrap();
        assert_eq!(result.displayed_stop, completed, "{suffix}");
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
    let result = evaluate_geometry(bytes, 18).unwrap();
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
    assert_eq!(result.steps[17].operation, "cubicTo");
    assert_eq!(&source[result.steps[17].name_span.clone()], "cubicTo");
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
        let result = evaluate_geometry(source.as_bytes(), 18).unwrap();
        assert_eq!(result.displayed_stop, 17, "{coordinate}");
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
        "edge.extrude(50mm).rotate(x = 90deg).move(z = 1mm)",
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
fn lathe_height_can_affect_a_later_depth_transform_failure() {
    let source = b"blade {
        let profile = path2(5mm, 0mm).lineTo(5mm, 10mm)
        let body = profile.lathe().move(z = 100000000000m)
    } grip {} trail {}";
    let result = evaluate_geometry(source, 3).unwrap();
    let halt = result.halt.unwrap();
    assert_eq!(halt.operation.as_ref().unwrap().name, "move");
    assert!(halt.can_depend_on_path("blade.profile"));
    assert_eq!(result.scene.section.unwrap().plane.axes(), ['R', 'Z']);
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
    for index in 0..5 {
        writeln!(source, "let part{index} = ring.extrude(1mm, segments = 13)").unwrap();
    }
    let pending_ring = source
        [source.find("let ring = ").unwrap()..source.find("let part0 = ").unwrap()]
        .replacen("let ring", "let pending", 1);
    source.push_str(&pending_ring);
    source.push_str("let overflow = pending.extrude(1mm, segments = 5) }");
    let halt = evaluate_geometry(source.as_bytes(), 3)
        .unwrap()
        .halt
        .unwrap();
    assert!(halt.diagnostic.message.contains("live vertices"));
    assert!(halt.can_depend_on_path("blade.ring"));
    assert!(halt.can_depend_on_path("blade.pending"));
    assert!(!halt.can_depend_on_path("blade.unused"));
}

#[test]
fn partial_geometry_keeps_the_last_successful_segmented_transform() {
    let source = "blade {
        let body = box(4mm, 8mm, 12mm, segments = 3)
            .scale(x = 2).move(radius = 20mm, angle = 90deg)
            .rotate(z = 90deg, pivot = center)
            .scale(0)
        let later = sphere(8mm, rings = 3)
    } grip {} trail {}";
    let evaluation = evaluate_geometry(source.as_bytes(), 5).unwrap();
    assert_eq!(evaluation.displayed_stop, 4);
    assert_eq!(
        evaluation
            .steps
            .iter()
            .map(|step| step.operation.as_str())
            .collect::<Vec<_>>(),
        ["box", "scale", "move", "rotate"]
    );
    assert_eq!(evaluation.scene.meshes[0].positions_m.len(), 40);
    assert!(
        evaluation.scene.meshes[0]
            .positions_m
            .contains(&[-0.004, 0.024, -0.006])
    );
    let halt = evaluation.halt.unwrap();
    assert_eq!(halt.operation.unwrap().name, "scale");
    assert_eq!(&source[halt.span], "0");
}
