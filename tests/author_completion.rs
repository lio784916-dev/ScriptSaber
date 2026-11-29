use scriptsaber_core::analysis::{
    Dimension, ValueType, analyze,
    completion::{Completion, CompletionKind, ParameterForm},
};

const ETCHED: &str = include_str!("../examples/design/etched-saber.scriptsaber");

fn complete(source: &str) -> Completion {
    let cursor = source.find('|').unwrap();
    analyze(&source.replacen('|', "", 1)).complete(cursor)
}

fn labels(completion: &Completion) -> Vec<&str> {
    completion
        .candidates
        .iter()
        .map(|candidate| candidate.label.as_str())
        .collect()
}

#[test]
fn clamp_bounds_offer_frame_constants_with_scalar_dimension() {
    let source = "blade { let body = box(1mm, 2mm, 3mm) }
        on frame {
            let only = 0.2
            let distance = 3m
            let motion = saber.speed / (8m / 1s)
            let t = 0.5.clamp(|, 1)
        }";
    assert_eq!(labels(&complete(source)), ["only"]);
}

#[test]
fn section_operations_follow_the_inferred_open_or_closed_type() {
    let open_path = "blade { let section = path2(0mm, 0mm).lineTo(10mm, 0mm).| }";
    let open = complete(open_path);
    assert_eq!(labels(&open), ["close", "cubicTo", "lineTo"]);
    assert_eq!(open.candidates[0].value_type, ValueType::ClosedPath2);
    assert_eq!(open.candidates[1].value_type, ValueType::Path2);

    let written_to_dot = ETCHED.replacen(
        "section.extrude(700mm, endScale = 0.15).material(etchedSteel)",
        "section.|",
        1,
    );
    assert_eq!(labels(&complete(&written_to_dot)), ["extrude"]);

    let closed = ETCHED.replacen("section.extrude", "section.ex|trude", 1);
    let completion = complete(&closed);
    assert_eq!(labels(&completion), ["extrude"]);
    let candidate = &completion.candidates[0];
    assert_eq!(candidate.value_type, ValueType::Mesh);
    assert_eq!(candidate.kind, CompletionKind::Operation);
    assert_eq!(
        &closed.replace('|', "")[candidate.replacement.clone()],
        "extrude"
    );
}

#[test]
fn material_names_are_visible_before_the_cursor_and_survive_recovery() {
    let source = ETCHED.replacen(
        "let body = section.extrude(700mm, endScale = 0.15).material(etchedSteel)",
        "let broken = cylinder(\n    // let fake = material()\n    let body = section.extrude(700mm, endScale = 0.15).material(|",
        1,
    );
    let completion = complete(&source);
    assert_eq!(labels(&completion), ["etchedSteel", "wrappedGrip"]);
    assert!(
        completion
            .candidates
            .iter()
            .all(|candidate| candidate.value_type == ValueType::Material)
    );
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "material");
    assert_eq!(signature.active_parameter, Some(0));
    assert_eq!(signature.parameters[0].value_type, ValueType::Material);
}

#[test]
fn material_completion_obeys_shadowing_and_source_order() {
    let source = "
        let hidden = material()
        let visible = material()
        blade {
            let hidden = box(1mm, 1mm, 1mm)
            let body = box(1mm, 1mm, 1mm).material(|
        }
        let later = material()
    ";
    assert_eq!(labels(&complete(source)), ["visible"]);
}

#[test]
fn an_unclosed_block_does_not_offer_names_from_an_ambiguous_scope() {
    let source = "
        let global = material()
        blade {
            let guide = box(1mm, 1mm, 1mm)
            let maybe_global = material()
            let body = box(1mm, 1mm, 1mm).material(|
    ";
    assert_eq!(complete(source), Completion::default());
}

#[test]
fn delete_suggests_only_live_meshes_in_this_block() {
    let source = ETCHED.replacen("delete guide", "delete guide\n    delete |", 1);
    let completion = complete(&source);
    assert_eq!(labels(&completion), ["body", "rib"]);
    assert!(
        completion
            .candidates
            .iter()
            .all(|candidate| candidate.value_type == ValueType::Mesh)
    );

    let source = ETCHED.replacen("delete guide", "delete gu|ide", 1);
    let completion = complete(&source);
    assert_eq!(labels(&completion), ["guide"]);
    assert_eq!(
        &source.replace('|', "")[completion.candidates[0].replacement.clone()],
        "guide"
    );

    let source = ETCHED.replacen("let handle =", "delete |\n    let handle =", 1);
    assert!(complete(&source).candidates.is_empty());
}

#[test]
fn cubic_argument_hints_preserve_outer_parameter_across_tuple_commas() {
    let source = ETCHED.replacen("(15mm, 8mm)", "(15mm, 8m|m)", 1);
    let completion = complete(&source);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "cubicTo");
    assert_eq!(signature.active_parameter, Some(1));
    assert_eq!(
        signature
            .parameters
            .iter()
            .map(|hint| hint.name)
            .collect::<Vec<_>>(),
        ["control1", "control2", "end"]
    );
    for parameter in signature.parameters {
        assert_eq!(parameter.form, ParameterForm::Named);
        assert_eq!(parameter.value_type, ValueType::Point2);
        assert_eq!(
            parameter.component_type(),
            Some(ValueType::Number(Dimension::Length))
        );
    }
    let millimeters = completion
        .candidates
        .iter()
        .find(|candidate| candidate.label == "mm")
        .unwrap();
    assert_eq!(millimeters.kind, CompletionKind::Unit);
    assert_eq!(
        &source.replace('|', "")[millimeters.replacement.clone()],
        "mm"
    );
}

#[test]
fn point_arguments_suggest_length_bindings() {
    let source = "
        let dx = 4mm
        let scalar = 4
        let angular = 4deg
        blade {
            let distance = 1m
            let section = path2(0mm, 0mm).cubicTo(control1 = (|, 0mm)
        }
    ";
    assert_eq!(labels(&complete(source)), ["distance", "dx"]);
}

#[test]
fn light_hints_show_argument_types_and_suggest_degree_units() {
    let source = ETCHED.replacen("135deg", "135d|eg", 1);
    let completion = complete(&source);
    assert_eq!(labels(&completion), ["deg"]);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "light");
    assert_eq!(signature.active_parameter, Some(0));
    let angle = ValueType::Number(Dimension::Angle);
    let scalar = ValueType::Number(Dimension::Scalar);
    assert_eq!(
        signature
            .parameters
            .iter()
            .map(|hint| (hint.name, hint.value_type))
            .collect::<Vec<_>>(),
        [
            ("angle", angle),
            ("tilt", angle),
            ("intensity", scalar),
            ("color", ValueType::Color),
            ("width", angle)
        ]
    );
}

#[test]
fn emission_and_end_scale_hints_capture_inclusive_and_exclusive_bounds() {
    let source = ETCHED.replacen(".emission(1.5)", ".emission(|1.5)", 1);
    let signature = complete(&source).signature.unwrap();
    let emission = signature.parameters[0].range.unwrap();
    assert_eq!((emission.min, emission.max), (Some(0.0), Some(8.0)));
    assert!(emission.min_inclusive && emission.max_inclusive);

    let source = ETCHED.replacen("endScale", "endS|cale", 1);
    let completion = complete(&source);
    assert_eq!(labels(&completion), ["endScale"]);
    assert_eq!(completion.candidates[0].insert_text, "endScale");
    let signature = completion.signature.unwrap();
    assert_eq!(signature.active_parameter, Some(1));
    let parameter = signature.parameters[1];
    assert!(parameter.optional);
    let end_scale = parameter.range.unwrap();
    assert_eq!((end_scale.min, end_scale.max), (Some(0.0), Some(1.0)));
    assert!(!end_scale.min_inclusive && end_scale.max_inclusive);
}

#[test]
fn move_named_arguments_can_be_entered_in_any_order() {
    let source = ETCHED.replacen(".move(z = 350mm)", ".move(z = 350mm, |)", 1);
    let completion = complete(&source);
    assert_eq!(labels(&completion), ["x", "y"]);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "move");
    assert_eq!(signature.active_parameter, None);

    let source = ETCHED.replacen(".move(z = 350mm)", ".move(z = |350mm)", 1);
    assert_eq!(
        complete(&source).signature.unwrap().active_parameter,
        Some(2)
    );
}

#[test]
fn comments_and_invalid_utf8_cursor_positions_produce_no_suggestions() {
    let source = "\u{feff}let materialName = material()\r\nblade {\r\n    // 注釈 let ghost = box(1mm, 1mm, 1mm).material(\r\n    let body = box(1mm, 1mm, 1mm).material(\r\n}\r\n";
    let source_analysis = analyze(source);
    let unicode = source.find('注').unwrap();
    assert_eq!(source_analysis.complete(unicode + 1), Completion::default());
    assert_eq!(
        source_analysis.complete(unicode + '注'.len_utf8()),
        Completion::default()
    );
    assert_eq!(
        source_analysis.complete(source.len() + 1),
        Completion::default()
    );
    let offset = source.rfind(".material(").unwrap() + ".material(".len();
    let completion = source_analysis.complete(offset);
    assert_eq!(labels(&completion), ["materialName"]);
    assert_eq!(completion.candidates[0].replacement, offset..offset);
}

#[test]
fn completion_replacement_ranges_are_utf8_safe_at_every_offset() {
    let analysis = analyze(ETCHED);
    for offset in 0..=ETCHED.len() {
        let completion = analysis.complete(offset);
        if !ETCHED.is_char_boundary(offset) {
            assert_eq!(completion, Completion::default());
        }
        for candidate in completion.candidates {
            let range = candidate.replacement;
            assert!(range.start <= offset && offset <= range.end);
            assert!(ETCHED.get(range).is_some());
        }
    }
}

#[test]
fn frame_hints_use_the_actual_receiver_and_numeric_dimension() {
    let source = ETCHED.replacen("blade.rib.color", "blade.|rib.color", 1);
    assert_eq!(labels(&complete(&source)), ["body", "rib"]);

    let source = ETCHED.replacen(".clamp(0, 1)", ".cl|amp(0, 1)", 1);
    assert_eq!(labels(&complete(&source)), ["clamp"]);

    let source = ETCHED.replacen("ribFast, t", "ribFast, |t", 1);
    let completion = complete(&source);
    assert_eq!(labels(&completion), ["t"]);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "mix");
    assert_eq!(signature.active_parameter, Some(2));
    assert_eq!(
        signature.parameters[2].value_type,
        ValueType::Number(Dimension::Scalar)
    );
}
