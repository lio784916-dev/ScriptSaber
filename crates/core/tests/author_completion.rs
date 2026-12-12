use scriptsaber_core::analysis::{
    analyze,
    completion::{Completion, CompletionKind},
};
use scriptsaber_model::{Dimension, ValueType, catalog::ParameterForm};

const ETCHED: &str = include_str!("fixtures/etched-saber.scriptsaber");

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
fn unlit_completion_is_available_for_materials_and_meshes() {
    for (member, call) in [
        (
            "let finish = material().un|",
            "let finish = material().unlit(|)",
        ),
        (
            "blade { let b = sphere(1mm).un| }",
            "blade { let b = sphere(1mm).unlit(|) }",
        ),
    ] {
        assert_eq!(labels(&complete(member)), ["unlit"]);
        let signature = complete(call).signature.unwrap();
        assert_eq!(signature.operation, "unlit");
        assert!(signature.parameters.is_empty());
    }
}

#[test]
fn completion_offers_merge_with_only_live_unanimated_inputs_and_variadic_hints() {
    assert_eq!(labels(&complete("grip { let body = mer| }")), ["merge"]);
    assert!(labels(&complete("let body = mer|")).is_empty());
    let completion = complete(
        "blade {
        let a = box(1mm, 2mm, 3mm)
        let b = box(1mm, 2mm, 3mm)
        let c = merge(a, b)
        let deleted = box(1mm, 2mm, 3mm)
        delete deleted
        let animated = box(1mm, 2mm, 3mm).onFrame {}
        let other = box(1mm, 2mm, 3mm)
        let body = merge(c, |)
    }",
    );
    assert_eq!(labels(&completion), ["other"]);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "merge");
    assert_eq!(signature.active_parameter, Some(1));
    assert!(!signature.parameters[1].optional);
    assert_eq!(signature.parameters[2].form, ParameterForm::PositionalRest);

    let variadic = complete(
        "grip {
        let a = box(1mm, 2mm, 3mm)
        let b = box(1mm, 2mm, 3mm)
        let c = box(1mm, 2mm, 3mm)
        let d = box(1mm, 2mm, 3mm)
        let all = merge(a, b, c, |)
    }",
    );
    assert_eq!(labels(&variadic), ["d"]);
    assert_eq!(variadic.signature.unwrap().active_parameter, Some(2));
}

#[test]
fn pattern_completions_offer_axes_named_angles_and_count_hints() {
    let prefix = "blade { let body = box(1mm, 2mm, 3mm).";
    let members = complete(&format!("{prefix}| }}"));
    for operation in ["radial", "linear", "mirror"] {
        assert!(labels(&members).contains(&operation));
    }
    let radial = complete(&format!("{prefix}radial(4, |) }}"));
    assert_eq!(labels(&radial), ["start", "step"]);
    let signature = radial.signature.unwrap();
    assert_eq!(signature.parameters[0].name, "count");
    assert_eq!(signature.parameters[0].range.unwrap().min, Some(2.0));
    assert_eq!(signature.parameters[0].range.unwrap().max, Some(64.0));
    let step = complete(&format!("{prefix}radial(4, start = 0deg, ste|) }}"));
    assert_eq!(labels(&step), ["step"]);
    assert_eq!(step.signature.unwrap().active_parameter, Some(1));
    let linear = complete(&format!("{prefix}linear(4, |) }}"));
    assert_eq!(labels(&linear), ["x", "y", "z"]);
    let mirror = complete(&format!("{prefix}mirror(|) }}"));
    assert_eq!(labels(&mirror), ["x", "y", "z"]);
    let signature = mirror.signature.unwrap();
    assert_eq!(signature.active_parameter, Some(0));
    assert_eq!(signature.parameters[0].value_type, ValueType::MirrorAxis);
}

#[test]
fn primitive_completions_offer_names_and_length_arguments() {
    for (prefix, name, arguments) in [
        (
            "to",
            "torus",
            &[
                "majorRadius",
                "tubeRadius",
                "axialRadius",
                "segments",
                "tubeSegments",
            ][..],
        ),
        ("sp", "sphere", &["radius", "segments", "rings"][..]),
        (
            "tu",
            "tube",
            &["outerRadius", "innerRadius", "length", "segments"][..],
        ),
    ] {
        assert_eq!(
            labels(&complete(&format!("blade {{ let part = {prefix}| }}"))),
            [name]
        );
        let completion = complete(&format!("grip {{ let part = {name}(| }}"));
        for argument in arguments {
            assert!(completion.candidates.iter().any(|item| {
                item.kind == CompletionKind::Parameter
                    && item.insert_text == format!("{argument} = ")
            }));
        }
        let signature = completion.signature.unwrap();
        assert_eq!(
            signature
                .parameters
                .iter()
                .map(|param| param.name)
                .collect::<Vec<_>>(),
            arguments
        );
    }
    let trailing = complete("blade { let part = torus(10mm, 2mm, ax|) }");
    assert_eq!(labels(&trailing), ["axialRadius"]);
    assert!(trailing.signature.unwrap().parameters[2].optional);
    let named =
        complete("let size = 4mm\nblade { let part = tube(length = 5mm, innerRadius = |) }");
    assert_eq!(labels(&named), ["size"]);
    assert_eq!(named.signature.unwrap().active_parameter, Some(1));
}

#[test]
fn clamp_bounds_offer_frame_constants_with_scalar_dimension() {
    let source = "blade { let body = box(1mm, 2mm, 3mm).onFrame {
            let only = 0.2
            let distance = 3m
            let motion = saber.speed / (8m / 1s)
            let t = 0.5.clamp(|, 1)
        } } grip {} trail {}";
    assert_eq!(labels(&complete(source)), ["only"]);
}

#[test]
fn section_operations_follow_the_inferred_open_or_closed_type() {
    let open_path = "blade { let section = path2(0mm, 0mm).lineTo(10mm, 0mm).| }";
    let open = complete(open_path);
    assert_eq!(labels(&open), ["close", "cubicTo", "lathe", "lineTo"]);
    assert_eq!(open.candidates[0].value_type, ValueType::ClosedPath2);
    assert_eq!(open.candidates[1].value_type, ValueType::Path2);
    assert_eq!(
        labels(&complete(
            "blade { let profile = path2(1mm, 0mm).lineTo(2mm, 10mm) let body = profile.| }"
        )),
        ["close", "cubicTo", "lathe", "lineTo"]
    );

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
fn lathe_and_deformations_offer_operation_names_and_argument_hints() {
    let profile = "let profile = path2(1mm, 0mm).lineTo(2mm, 10mm)";
    let lathe = complete(&format!(
        "blade {{ {profile} let blade = profile.lathe(|) }}"
    ));
    assert_eq!(labels(&lathe), ["segments"]);
    let hint = lathe.signature.unwrap();
    assert_eq!(hint.active_parameter, Some(0));
    let segments = hint.parameters[0];
    assert!(segments.optional);
    assert_eq!(segments.form, ParameterForm::Named);
    assert_eq!(segments.range.unwrap().min, Some(3.0));
    assert_eq!(segments.range.unwrap().max, Some(64.0));

    let mesh = format!("let tilt = 10deg\nblade {{ {profile} let blade = profile.lathe()");
    for (prefix, method) in [("be", "bend"), ("tw", "twist"), ("fl", "flat")] {
        assert_eq!(labels(&complete(&format!("{mesh}.{prefix}| }}"))), [method]);
    }
    let axis_name = complete(&format!("{mesh}.bend(18deg, |) }}"));
    assert_eq!(labels(&axis_name), ["axis"]);
    let axis = complete(&format!("{mesh}.bend(18deg, axis = |) }}"));
    assert_eq!(labels(&axis), ["x", "y"]);
    let hint = axis.signature.unwrap();
    assert_eq!(hint.active_parameter, Some(1));
    assert_eq!(hint.parameters[1].value_type, ValueType::BendAxis);
    assert_eq!(hint.parameters[0].range.unwrap().max, Some(180.0));
    let twist = complete(&format!("{mesh}.twist(|) }}"));
    assert_eq!(labels(&twist), ["tilt"]);
    let hint = twist.signature.unwrap();
    assert_eq!(hint.active_parameter, Some(0));
    assert_eq!(hint.parameters[0].range.unwrap().min, Some(-3600.0));
    let flat = complete(&format!("{mesh}.flat(|) }}"));
    assert!(flat.candidates.is_empty());
    assert!(flat.signature.unwrap().parameters.is_empty());
}

#[test]
fn cone_and_rotation_completion_respect_the_active_axis_and_dimension() {
    assert_eq!(labels(&complete("blade { let part = co| }")), ["cone"]);
    assert_eq!(
        labels(&complete("blade { let part = cone(2mm, 4mm).ro| }")),
        ["rotate"],
    );
    let source = "let tilt = 30deg\nlet size = 2mm\nblade { let part = cone(size * 2, 4mm).rotate(y = tilt, x = | }";
    let completion = complete(source);
    assert_eq!(labels(&completion), ["tilt"]);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "rotate");
    assert_eq!(signature.active_parameter, Some(0));
    assert_eq!(
        signature.parameters[0].value_type,
        ValueType::Number(Dimension::Angle)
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
        ["control1", "control2", "end", "segments"]
    );
    for parameter in &signature.parameters[..3] {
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
fn optical_hints_suggest_scalar_bindings_and_include_both_bounds() {
    let completion =
        complete("let level = 0.25\nlet finish = 90deg\nlet steel = material().roughness(le|)");
    assert_eq!(labels(&completion), ["level"]);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.operation, "roughness");
    assert_eq!(signature.active_parameter, Some(0));
    let [parameter] = signature.parameters else {
        panic!("expected one optical parameter");
    };
    assert_eq!(parameter.value_type, ValueType::Number(Dimension::Scalar));
    let range = parameter.range.unwrap();
    assert_eq!((range.min, range.max), (Some(0.0), Some(1.0)));
    assert!(range.min_inclusive && range.max_inclusive);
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
    assert_eq!(labels(&completion), ["angle", "radius", "x", "y"]);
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
    let source = ETCHED.replacen("self.color", "self.|color", 1);
    assert_eq!(labels(&complete(&source)), ["color"]);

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

#[test]
fn offers_handlers_and_only_the_part_events_visible_at_the_cursor() {
    assert_eq!(
        labels(&complete("blade { let a = box(1mm, 1mm, 1mm).on| }")),
        ["onFrame"]
    );
    assert_eq!(
        labels(&complete(
            "trail { let ribbon = plane(bottom = 0mm, top = 1mm).on| }"
        )),
        ["onFrame"]
    );
    assert!(
        complete("trail { let s = stock.on| }")
            .candidates
            .is_empty()
    );
    assert_eq!(labels(&complete("blade { event pulse = wh| }")), ["when"]);
    let condition = complete("blade { event pulse = when events.| }");
    assert_eq!(
        labels(&condition),
        [
            "bombCut",
            "combo",
            "fullCombo",
            "latest",
            "noteCut",
            "wrongDirection",
            "wrongHand"
        ]
    );
    assert!(
        complete("blade { event pulse = when sab| }")
            .candidates
            .is_empty()
    );

    let source = "blade {
        event pulse = when events.combo > 0
        let body = box(1mm, 1mm, 1mm).onFrame { let a = p| }
        event pending = when events.combo > 1
    }
    grip { event private = when true }
    trail {}";
    assert_eq!(labels(&complete(source)), ["pulse"]);
    assert_eq!(
        labels(&complete(&source.replace("p|", "pulse.|"))),
        ["count", "elapsed"]
    );
    assert!(
        complete(&source.replace("p|", "private.|"))
            .candidates
            .is_empty()
    );
}

#[test]
fn transform_hints_suggest_only_compatible_arguments_and_pivot_value() {
    let box_call =
        "let factor = 2\nlet distance = 5mm\nlet tilt = 90deg\nblade { let p = box(1mm, 2mm, 3mm)";
    let completion = complete(&format!("{box_call}.sca| }}"));
    assert_eq!(labels(&completion), ["scale"]);

    let completion = complete(&format!("{box_call}.scale(|) }}"));
    assert_eq!(labels(&completion), ["factor", "x", "y", "z"]);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.active_parameter, Some(0));
    assert_eq!(signature.parameters[0].form, ParameterForm::Positional);
    assert!(!signature.parameters[0].range.unwrap().min_inclusive);

    let completion = complete(&format!("{box_call}.scale(z = 0.5, x = |) }}"));
    assert_eq!(labels(&completion), ["factor"]);
    assert_eq!(completion.signature.unwrap().active_parameter, Some(1));
    assert!(labels(&complete(&format!("{box_call}.scale(2, |) }}"))).is_empty());

    let completion = complete(&format!("{box_call}.move(radius = distance, |) }}"));
    assert_eq!(labels(&completion), ["angle", "z"]);
    let completion = complete(&format!("{box_call}.move(angle = |, radius = 8mm) }}"));
    assert_eq!(labels(&completion), ["tilt"]);
    let signature = completion.signature.unwrap();
    assert_eq!(
        signature.parameters[signature.active_parameter.unwrap()].name,
        "angle"
    );
    assert_eq!(
        signature.parameters[3].value_type,
        ValueType::Number(Dimension::Length)
    );

    let completion = complete(&format!("{box_call}.rotate(z = tilt, pivot = ce|) }}"));
    assert_eq!(labels(&completion), ["center"]);
    assert_eq!(completion.candidates[0].kind, CompletionKind::Value);
    let signature = completion.signature.unwrap();
    assert_eq!(signature.active_parameter, Some(3));
    assert_eq!(signature.parameters[3].value_type, ValueType::Pivot);
}

#[test]
fn tessellation_hints_offer_named_scalar_parameters_at_their_declared_ranges() {
    let cubic = ETCHED.replacen("end = (20mm, 0mm)", "end = (20mm, 0mm), se|", 1);
    for (source, name, min, max) in [
        (
            "blade { let part = box(3mm, 3mm, 3mm, s|) }".into(),
            "segments",
            1.0,
            64.0,
        ),
        (
            "blade { let part = cylinder(3mm, 3mm, s|) }".into(),
            "segments",
            3.0,
            64.0,
        ),
        (
            "blade { let part = sphere(3mm, r|) }".into(),
            "rings",
            3.0,
            32.0,
        ),
        (
            "blade { let part = torus(3mm, 1mm, tubeS|) }".into(),
            "tubeSegments",
            3.0,
            32.0,
        ),
        (cubic, "segments", 2.0, 64.0),
        (
            ETCHED.replacen("endScale = 0.15", "s|", 1),
            "segments",
            1.0,
            64.0,
        ),
    ] {
        let completion = complete(&source);
        assert_eq!(labels(&completion), [name], "{source}");
        let signature = completion.signature.unwrap();
        let parameter = &signature.parameters[signature.active_parameter.unwrap()];
        assert_eq!(parameter.name, name);
        assert_eq!(parameter.form, ParameterForm::Named);
        assert_eq!(parameter.value_type, ValueType::Number(Dimension::Scalar));
        assert!(parameter.optional);
        let range = parameter.range.unwrap();
        assert_eq!((range.min, range.max), (Some(min), Some(max)));
        assert!(range.min_inclusive && range.max_inclusive);
    }
}
