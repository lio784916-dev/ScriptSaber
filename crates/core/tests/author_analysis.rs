use scriptsaber_core::analysis::{Scope, analyze};
use scriptsaber_model::{Dimension, ValueType};

const ETCHED: &str = include_str!("fixtures/etched-saber.scriptsaber");

#[test]
fn merge_analysis_resolves_and_consumes_sources_at_the_closing_parenthesis() {
    let source = r#"param count = 3 range(2, 64) step(1)
        let pitch = 12mm
        blade {
            let a = box(1mm, 2mm, 3mm).radial(count, start = 90deg)
            let b = box(2mm, 2mm, 2mm).linear(count, z = pitch / 2)
            let body = merge(a, b).mirror(y)
            let a = cone(2mm, 2mm)
            delete a
        } grip {} trail {}"#;
    let analysis = analyze(source);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    let merge = source.find("merge(a, b)").unwrap();
    let consumed_at = merge + "merge(a, b)".len();
    for name in ["a", "b"] {
        let declaration = analysis
            .declarations()
            .iter()
            .find(|binding| binding.name == name)
            .unwrap();
        assert_eq!(declaration.deleted_at, Some(consumed_at));
        assert!(
            analysis
                .references()
                .iter()
                .any(|reference| reference.range.start >= merge
                    && reference.range.end < consumed_at
                    && &source[reference.range.clone()] == name
                    && reference.declaration == declaration.range)
        );
    }
    let visible: Vec<_> = analysis
        .visible_declarations(consumed_at)
        .filter(|binding| binding.value_type == ValueType::Mesh)
        .collect();
    assert!(visible.is_empty());
}

#[test]
fn analysis_marks_pattern_errors_and_invalid_merge_arguments() {
    let source = r#"blade {
        let a = box(1mm, 2mm, 3mm)
        let b = box(1mm, 2mm, 3mm).onFrame {}
        let duplicate = merge(a, a)
        let animated = merge(a, b)
        let unknown = merge(a, missing)
        let onlyOne = merge(a)
        let radial = box(1mm, 2mm, 3mm).radial(2.5)
        let linear = box(1mm, 2mm, 3mm).linear(2)
        let mirrored = box(1mm, 2mm, 3mm).mirror(w)
        let c = box(1mm, 2mm, 3mm)
        let combined = merge(a, c)
        delete c
        let later = merge(combined, a)
    } grip {} trail {}"#;
    let analysis = analyze(source);
    let diagnostics = analysis.diagnostics();
    let expected = [
        ("a", "duplicate merge source"),
        ("b", "with .onFrame"),
        ("missing", "unknown live mesh"),
        (")", "at least two"),
        ("2.5", "integer in 2..=64"),
        (")", "at least one axis"),
        ("w", "expected mirror axis"),
        ("c", "unknown mesh"),
        ("a", "unknown live mesh"),
    ];
    assert_eq!(diagnostics.len(), expected.len(), "{diagnostics:?}");
    for (diagnostic, (token, message)) in diagnostics.iter().zip(expected) {
        assert_eq!(&source[diagnostic.range.clone()], token);
        assert!(diagnostic.message.contains(message), "{diagnostic:?}");
    }
}

#[test]
fn classifies_the_complete_etched_saber_without_diagnostics() {
    let analysis = analyze(ETCHED);
    assert!(analysis.diagnostics().is_empty());
    for (name, expected_type, scope) in [
        ("grain", ValueType::Noise, Scope::Global),
        ("etchedSteel", ValueType::Material, Scope::Global),
        ("wrapStripes", ValueType::ColorTexture, Scope::Global),
        ("section", ValueType::ClosedPath2, Scope::Blade),
        ("body", ValueType::Mesh, Scope::Blade),
        ("handle", ValueType::Mesh, Scope::Grip),
        ("t", ValueType::Number(Dimension::Scalar), Scope::Frame),
    ] {
        let declaration = analysis
            .declarations()
            .iter()
            .find(|value| value.name == name)
            .unwrap();
        assert_eq!(declaration.value_type, expected_type, "{name}");
        assert_eq!(declaration.scope, scope);
        assert_eq!(&ETCHED[declaration.range.clone()], name);
    }
    assert!(analysis.references().iter().any(|reference| {
        &ETCHED[reference.range.clone()] == "section"
            && &ETCHED[reference.declaration.clone()] == "section"
            && reference.declaration.start < reference.range.start
    }));
}

#[test]
fn recovers_after_an_etched_expression_and_ignores_comment_declarations() {
    let good = "let body = section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
    let source = ETCHED.replace(
        good,
        "let body = section.\n    // let example = box(0s, 0s, 0s) }\n    let dependent = body.move(x = 1mm)\n    let invalid = cylinder(1s, 3mm)\n    let tooBright = cylinder(1mm, 3mm).emission(9)",
    );
    let analysis = analyze(&source);
    let diagnostics = analysis.diagnostics();
    assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    let dot_end = source.find("section.\n").unwrap() + "section.".len();
    assert_eq!(diagnostics[0].range, dot_end..dot_end);
    assert_eq!(&source[diagnostics[1].range.clone()], "1s");
    assert_eq!(&source[diagnostics[2].range.clone()], "9");
    for name in ["rib", "handle", "collar"] {
        assert!(
            analysis
                .declarations()
                .iter()
                .any(|binding| binding.name == name && binding.value_type == ValueType::Mesh)
        );
    }
    for name in ["example", "dependent"] {
        assert!(
            !analysis
                .declarations()
                .iter()
                .any(|binding| binding.name == name && binding.value_type == ValueType::Mesh)
        );
    }
    assert!(
        !analysis
            .declarations()
            .iter()
            .any(|binding| binding.name == "example")
    );
}

#[test]
fn recovers_at_the_next_let_inside_unclosed_call_parentheses() {
    let source = "blade {\n  let torn = box(1mm,\n  // let fake = box(0, 0, 0)\n  let good = cylinder(2mm, 4mm)\n}\n";
    let analysis = analyze(source);
    assert_eq!(
        analysis.diagnostics().len(),
        1,
        "{:?}",
        analysis.diagnostics()
    );
    let good = analysis
        .declarations()
        .iter()
        .find(|binding| binding.name == "good")
        .unwrap();
    assert_eq!(good.value_type, ValueType::Mesh);
    assert_eq!(good.scope, Scope::Blade);
}

#[test]
fn unresolved_block_discards_ambiguous_lets_and_recovers_at_a_later_block() {
    let source = "blade {\n  let torn = box(1mm,\nlet ambiguous = bad()\n\ngrip { let usable = cylinder(2mm, 3mm) }\n";
    let analysis = analyze(source);
    let ambiguous = source.find("ambiguous").unwrap();
    assert_eq!(analysis.scope_at(ambiguous), None);
    assert!(analysis.visible_declarations(ambiguous).next().is_none());
    assert!(
        !analysis
            .declarations()
            .iter()
            .any(|binding| binding.name == "ambiguous")
    );
    let usable = analysis
        .declarations()
        .iter()
        .find(|binding| binding.name == "usable")
        .unwrap();
    assert_eq!(usable.scope, Scope::Grip);
    assert_eq!(usable.value_type, ValueType::Mesh);
    assert!(
        analysis
            .diagnostics()
            .iter()
            .all(|diagnostic| !diagnostic.range.contains(&ambiguous))
    );
}

#[test]
fn maintains_byte_ranges_and_original_locations_with_bom_crlf_and_unicode() {
    let source = "\u{feff}// 日本語\r\nblade {\r\n  let broken = box(1💥, 2mm, 3mm)\r\n  let good = cylinder(3mm, 4mm)\r\n}\r\n";
    let analysis = analyze(source);
    let diagnostics = analysis.diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(&source[diagnostic.range.clone()], "💥");
    assert_eq!((diagnostic.line, diagnostic.column), (3, 21));
    assert!(analysis.scope_at(diagnostic.range.start + 1).is_none());
    assert!(analysis.scope_at(1).is_none());
    let declaration = analysis
        .declarations()
        .iter()
        .find(|binding| binding.name == "good")
        .unwrap();
    assert_eq!(
        &source[declaration.expression.clone()],
        "cylinder(3mm, 4mm)"
    );
}

#[test]
fn exposes_open_paths_dimensions_and_live_meshes_at_the_cursor() {
    let source = "let angle = 15deg\nlet time = 2s\nlet rate = 8m / time\nlet scalar = 1\nblade {\n  let length = 4mm\n  let guide = cylinder(2mm, 4mm)\n  let section = path2(0mm, length).lineTo(2mm, length + 1mm)\n  delete guide\n  let keep = cylinder(3mm, 4mm)\n}\n";
    let analysis = analyze(source);
    for (name, dimension) in [
        ("angle", Dimension::Angle),
        ("time", Dimension::Time),
        ("rate", Dimension::Speed),
        ("scalar", Dimension::Scalar),
        ("length", Dimension::Length),
    ] {
        let binding = analysis
            .declarations()
            .iter()
            .find(|binding| binding.name == name)
            .unwrap();
        assert_eq!(binding.value_type, ValueType::Number(dimension), "{name}");
    }
    let delete = source.find("delete guide").unwrap();
    assert!(
        analysis
            .visible_declarations(delete)
            .any(|binding| binding.name == "guide")
    );
    assert!(
        !analysis
            .visible_declarations(delete + "delete guide".len())
            .any(|binding| binding.name == "guide")
    );
    let section = analysis
        .visible_declarations(delete)
        .find(|binding| binding.name == "section")
        .unwrap();
    assert_eq!(section.value_type, ValueType::Path2);
}

#[test]
fn recognizes_lathe_and_deformations_after_a_recovered_statement() {
    let valid = "let sweep = 9deg
blade {
    let profile = path2(3mm, -10mm).lineTo(4mm, 30mm)
    let body = profile.lathe(segments = 4).bend(sweep * 2, axis = y).twist(sweep).flat()
}
grip {}
trail {}";
    let analysis = analyze(valid);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    let broken = valid.replace("let body", "let incomplete = box(1mm,\n    let body");
    let analysis = analyze(&broken);
    assert_eq!(
        analysis.diagnostics().len(),
        1,
        "{:?}",
        analysis.diagnostics()
    );
    assert_eq!(
        analysis
            .declarations()
            .iter()
            .find(|binding| binding.name == "body")
            .unwrap()
            .value_type,
        ValueType::Mesh
    );
}

#[test]
fn checks_recovered_bindings_against_production_semantics() {
    let source = r#"
let broken = unknown
let duplicate = material().color(#FFFFFF).color(#000000)
let invalidOptics = material().metallic(1.2)
let fractionalSeed = texture.noise(scale = 1mm, seed = 0.5)
let good = material()
blade {
    let guide = box(1mm, 1mm, 1mm)
    let copy = guide.move(x = 1mm)
    let live = cylinder(1mm, 2mm).onFrame {
        let rate = saber.speed / (1m / 1s)
        let invalid = rate / rate
    }
    delete guide
}
grip {}
trail {}
"#;
    let analysis = analyze(source);
    assert_eq!(
        analysis.diagnostics().len(),
        6,
        "{:?}",
        analysis.diagnostics()
    );
    for name in [
        "duplicate",
        "invalidOptics",
        "fractionalSeed",
        "copy",
        "invalid",
    ] {
        let binding = analysis
            .declarations()
            .iter()
            .find(|binding| binding.name == name)
            .unwrap();
        assert_eq!(binding.value_type, ValueType::Unknown, "{name}");
    }
    assert!(
        analysis
            .visible_declarations(source.find("delete guide").unwrap())
            .any(|binding| { binding.name == "good" && binding.value_type == ValueType::Material })
    );
}

#[test]
fn keeps_a_deleted_mesh_visible_at_positions_before_its_deletion() {
    let source = "blade { let first = box(1mm,1mm,1mm) delete first }";
    let analysis = analyze(source);
    assert_eq!(analysis.diagnostics().len(), 1);
    let target = source.find("delete").unwrap() + "delete ".len();
    assert!(
        analysis
            .visible_declarations(target)
            .any(|binding| { binding.name == "first" && binding.value_type == ValueType::Mesh })
    );
    assert!(
        analysis
            .complete(target)
            .candidates
            .iter()
            .any(|candidate| candidate.label == "first")
    );
}

#[test]
fn does_not_assume_a_dedented_number_belongs_to_an_unclosed_block() {
    let source = "blade {\n    let guide = box(1mm,2mm,3mm)\nlet outside = 4mm\nlet dependent = outside\n\ngrip { let handle = cylinder(1mm,2mm) }";
    let analysis = analyze(source);
    for name in ["outside", "dependent"] {
        assert_eq!(analysis.scope_at(source.find(name).unwrap()), None);
        assert!(
            !analysis
                .declarations()
                .iter()
                .any(|binding| binding.name == name)
        );
    }
    assert!(
        analysis
            .declarations()
            .iter()
            .any(|binding| binding.name == "handle" && binding.value_type == ValueType::Mesh)
    );
}

#[test]
fn supports_keyword_spellings_as_names_when_they_do_not_start_statements() {
    let source = "let let = 4mm\nlet amount =\nlet\n + 1mm\nblade {\n let delete = cylinder(1mm, 2mm)\n delete delete\n let keep = cylinder(1mm, 3mm)\n}\ngrip {}\ntrail {}\n";
    assert!(scriptsaber_core::open(source.as_bytes()).is_ok());
    let analysis = analyze(source);
    assert!(analysis.diagnostics().is_empty());
    let amount = analysis
        .declarations()
        .iter()
        .find(|binding| binding.name == "amount")
        .unwrap();
    assert_eq!(amount.value_type, ValueType::Number(Dimension::Length));
    let delete = analysis
        .declarations()
        .iter()
        .find(|binding| binding.name == "delete")
        .unwrap();
    assert!(delete.deleted_at.is_some());
}

#[test]
fn recognizes_an_unfinished_same_line_delete_after_a_complete_binding() {
    let source = "blade { let box1 = box(1mm,1mm,1mm) delete  }";
    let offset = source.find("delete").unwrap() + "delete ".len();
    let analysis = analyze(source);
    assert_eq!(analysis.diagnostics().len(), 1);
    assert_eq!(analysis.complete(offset).candidates[0].label, "box1");
}

#[test]
fn stripe_axis_remains_literal_when_shadowed_by_a_global_name() {
    let source = format!("let v = 5\n{ETCHED}");
    assert!(scriptsaber_core::open(source.as_bytes()).is_ok());
    let analysis = analyze(&source);
    for (name, expected) in [
        ("wrapStripes", ValueType::ColorTexture),
        ("wrappedGrip", ValueType::Material),
        ("handle", ValueType::Mesh),
    ] {
        assert!(
            analysis
                .declarations()
                .iter()
                .any(|binding| binding.name == name && binding.value_type == expected)
        );
    }
}

#[test]
fn frame_global_numbers_have_the_same_type_during_error_recovery() {
    let source = "param amount = 0.5 range(0,1) step(0.1)
let tilt = 30deg
blade { let body = box(1mm,1mm,1mm).onFrame { let k = amount
self.color(mix(#000000,#ffffff,k))
";
    for (suffix, expected_errors) in [("", 0), ("let broken =", 1), ("let bad = tilt", 1)] {
        let text = format!("{source}{suffix}\n}} }} grip {{}} trail {{}}");
        let analysis = analyze(&text);
        let k = analysis
            .declarations()
            .iter()
            .find(|decl| decl.name == "k")
            .unwrap();
        assert_eq!(k.value_type, ValueType::Number(Dimension::Scalar));
        assert_eq!(
            analysis.diagnostics().len(),
            expected_errors,
            "{:?}",
            analysis.diagnostics()
        );
        if expected_errors > 0 {
            assert!(analysis.diagnostics()[0].range.start >= text.find(suffix).unwrap());
            assert!(scriptsaber_core::open(text.as_bytes()).is_err());
        }
    }
}

#[test]
fn resolves_part_events_in_older_and_newer_handlers_after_recovery() {
    let source = "let brightness = 0.5
blade {
    event pulse = when events.combo > 0
    let main = box(1mm, 1mm, 1mm).onFrame {
        let broken =
        let ready = pulse.count > 0 && true
        self.color(if ready { #FFFFFF } else { #000000 })
    }
    let sibling = box(1mm, 1mm, 1mm).onFrame {
        let duration = pulse.elapsed
        let tint = brightness
    }
}
grip {
    event pulse = when events.combo > 10
    let handle = box(1mm, 1mm, 1mm).onFrame { let age = pulse.elapsed }
}
trail {}";
    let analysis = analyze(source);
    assert_eq!(
        analysis.diagnostics().len(),
        1,
        "{:?}",
        analysis.diagnostics()
    );
    let targets: Vec<_> = analysis
        .references()
        .iter()
        .filter(|reference| &source[reference.range.clone()] == "pulse")
        .map(|reference| reference.declaration.start)
        .collect();
    let blade_event = source.find("pulse").unwrap();
    let grip_event = source.rfind("event pulse").unwrap() + "event ".len();
    assert_eq!(targets, [blade_event, blade_event, grip_event]);
    for (name, kind) in [
        ("pulse", ValueType::EventHistory),
        ("ready", ValueType::Bool),
        ("duration", ValueType::Number(Dimension::Time)),
        ("tint", ValueType::Number(Dimension::Scalar)),
    ] {
        assert!(
            analysis
                .declarations()
                .iter()
                .any(|decl| decl.name == name && decl.value_type == kind),
            "{name}"
        );
    }
}

#[test]
fn recovers_an_unclosed_handler_at_the_next_object_and_part() {
    let source = "blade {
        let broken = box(1mm, 1mm, 1mm).onFrame {
            let ready = true
        let recovered = box(1mm, 1mm, 1mm).onFrame { self.color(#FFFFFF) }
    }
    grip { let handle = box(1mm, 1mm, 1mm) }
    trail {}";
    let analysis = analyze(source);
    assert!(!analysis.diagnostics().is_empty());
    for name in ["recovered", "handle"] {
        assert!(
            analysis
                .declarations()
                .iter()
                .any(|decl| decl.name == name && decl.value_type == ValueType::Mesh),
            "{name}: {:?}",
            analysis.diagnostics()
        );
    }
}
