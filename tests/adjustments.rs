use scriptsaber_core::{
    BladeColor, Dimension, FramePaint, FrameTarget, FrameUpdate, GeometryChange, MAX_SOURCE_BYTES,
    Mesh, SaberAdjustments, TrailColor, TrailKind,
    analysis::{Scope, ValueType, analyze},
    build, build_handle, evaluate_geometry, geometry_scene, geometry_steps, open,
    open_with_parameters,
};

const BODY: &str = "blade { let body = box(10mm, 20mm, 40mm) }\ngrip {}\ntrail {}\n";
const WIDTH: &str = "param width = 10mm range(0mm, 40mm) step(1mm)\n";

fn near(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

fn extent(mesh: &Mesh, axis: usize) -> f32 {
    let (min, max) = mesh
        .positions
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), point| {
            (min.min(point[axis]), max.max(point[axis]))
        });
    max - min
}

#[test]
fn accepts_one_optional_block_at_each_top_level_boundary() {
    let original = open(BODY.as_bytes()).unwrap();
    assert_eq!(original.adjustments(), SaberAdjustments::default());
    assert_eq!(
        open(format!("{BODY}adjust {{}}").as_bytes()).unwrap(),
        original
    );
    let body = format!("{WIDTH}{BODY}");
    let adjustment = "adjust { thickness = (3mm / 2mm) length = 0.5 // comment\r\n\
                      trailLength = 2 trailOpacity = 0 trailColor = #aBcDeF showTrail = false\n\
                      param.width = 2cm }\n";
    let expected = SaberAdjustments {
        thickness: 1.5,
        length: 0.5,
        trail_length: 2.0,
        trail_opacity: 0.0,
        trail_color: Some([0xab, 0xcd, 0xef]),
        show_trail: false,
    };
    for at in [0, WIDTH.len(), body.find("grip").unwrap(), body.len()] {
        let text = format!(
            "\u{feff}meta {{\"note\":\"adjust {{ nonsense }}\"}} // adjust {{ also ignored }}\n{}{adjustment}{}",
            &body[..at],
            &body[at..]
        );
        let definition = open(text.as_bytes()).unwrap();
        assert_eq!(definition.adjustments(), expected);
        assert_eq!(definition.parameter_values(), [0.02]);
        assert!(analyze(&text).diagnostics().is_empty());
    }
}

#[test]
fn rejects_invalid_adjustments_with_a_matching_strict_and_partial_diagnostic() {
    for (adjustment, offending, message) in [
        (
            "adjust {} adjust {}",
            "adjust {}",
            "duplicate `adjust` block",
        ),
        (
            "adjust { length = 1 length = 2 }",
            "length = 2",
            "duplicate adjustment key",
        ),
        (
            "adjust { param.width = 1mm param.width = 2mm }",
            "param.width = 2mm",
            "duplicate adjustment key",
        ),
        ("adjust { depth = 1 }", "depth", "unknown adjustment key"),
        ("adjust { thickness = 0.49 }", "0.49", "range"),
        ("adjust { length = 2.01 }", "2.01", "range"),
        ("adjust { trailLength = 0 }", "0 }", "range"),
        ("adjust { trailOpacity = -0.1 }", "-0.1", "range"),
        ("adjust { trailOpacity = 2.1 }", "2.1", "range"),
        ("adjust { thickness = 1mm }", "1mm", "unitless"),
        ("adjust { length = 1 / 0 }", "/ 0", "division by zero"),
        ("adjust { showTrail = 1 }", "1 }", "true"),
        ("adjust { trailColor = #AABB }", "#AABB", "#RRGGBB"),
        (
            "adjust { trailColor = context.playerColor }",
            "context",
            "#RRGGBB",
        ),
        (
            "adjust { param.unknown = 1 }",
            "unknown",
            "unknown parameter",
        ),
        ("adjust { param.width = 1 }", "1 }", "requires a length"),
        ("adjust { param.width = 41mm }", "41mm", "range"),
        (
            "adjust { param.width = width }",
            "width }",
            "unknown number",
        ),
        (
            "adjust { length = (1)thickness = 1 }",
            "thickness",
            "expected whitespace",
        ),
    ] {
        let text = format!("{WIDTH}{BODY}{adjustment}");
        let strict = open(text.as_bytes()).unwrap_err();
        assert!(strict.message.contains(message), "{adjustment}: {strict}");
        assert_eq!(
            strict.byte_offset,
            text.rfind(offending).unwrap(),
            "{adjustment}"
        );
        assert_eq!(geometry_steps(text.as_bytes()).unwrap_err(), strict);
        assert_eq!(geometry_scene(text.as_bytes(), 1).unwrap_err(), strict);
        let partial = evaluate_geometry(text.as_bytes(), usize::MAX).unwrap();
        assert_eq!(partial.steps.len(), 1);
        assert_eq!(partial.halt.unwrap().diagnostic, strict);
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
    let nested = BODY.replace("grip {}", "grip { adjust { length = 2 } }");
    assert!(open(nested.as_bytes()).is_err());
}

#[test]
fn resolves_trailing_parameters_before_blade_grip_trail_and_legacy_overrides() {
    let text = format!(
        "{WIDTH}param distance = 50mm range(10mm, 100mm) step(1mm)\n\
         let size = width\n\
         blade {{ let body = box(size, 10mm, distance) }}\n\
         grip {{ let handle = cylinder(width, distance) }}\n\
         trail {{ let ribbon = plane(bottom = width, top = distance) }}\n\
         adjust {{ param.distance = 64mm param.width = 8mm * 3 }}"
    );
    let definition = open(text.as_bytes()).unwrap();
    assert_eq!(definition.parameter_values(), [0.024, 0.064]);
    near(extent(&build(&definition), 0), 0.024);
    near(extent(&build(&definition), 2), 0.064);
    near(extent(&build_handle(&definition).unwrap(), 0), 0.048);
    near(definition.trails()[0].bottom_m(), 0.024);
    near(definition.trails()[0].top_m(), 0.064);

    let external = open_with_parameters(text.as_bytes(), &[0.016, f64::NAN]).unwrap();
    assert_eq!(external.parameter_values(), [0.016, 0.064]);
    assert_eq!(external.parameters(), definition.parameters());
    near(extent(&build(&external), 0), 0.016);
    near(external.trails()[0].bottom_m(), 0.016);
    assert!(open_with_parameters(text.as_bytes(), &[0.041]).is_err());
    let invalid_file = text.replace("8mm * 3", "41mm");
    assert!(open_with_parameters(invalid_file.as_bytes(), &[0.016]).is_err());
}

#[test]
fn scales_saber_meshes_and_step_bounds_after_rotation_and_translation() {
    let body = "blade { let body = cone(10mm, 40mm).rotate(x = 35deg).move(x = 3mm, y = -4mm, z = 100mm) }\n\
                grip { let handle = box(10mm, 20mm, 40mm).move(z = -20mm) }\ntrail {}\n";
    let original = open(body.as_bytes()).unwrap();
    let text = format!("{body}adjust {{ thickness = 2 length = 0.5 }}");
    let adjusted = open(text.as_bytes()).unwrap();
    let scale = [2.0, 2.0, 0.5];
    let mesh = build(&adjusted);
    let original_mesh = build(&original);
    assert_eq!(mesh.indices, original_mesh.indices);
    assert_eq!(mesh.uvs, original_mesh.uvs);
    for (new, old) in mesh.positions.iter().zip(&original_mesh.positions) {
        for axis in 0..3 {
            near(new[axis], old[axis] * scale[axis]);
        }
    }
    for (new, old) in mesh.normals.iter().zip(&original_mesh.normals) {
        let scaled: [f32; 3] = std::array::from_fn(|axis| old[axis] / scale[axis]);
        let length = scaled.iter().map(|value| value * value).sum::<f32>().sqrt();
        for axis in 0..3 {
            near(new[axis], scaled[axis] / length);
        }
    }
    let steps = geometry_steps(text.as_bytes()).unwrap();
    for (index, step) in steps.iter().enumerate() {
        let GeometryChange::Mesh { bounds_m, .. } = &step.change else {
            panic!("expected a mesh step");
        };
        let scene = geometry_scene(text.as_bytes(), index + 1).unwrap();
        let scene_mesh = scene
            .meshes
            .iter()
            .find(|mesh| mesh.name == *step.target)
            .unwrap();
        for (axis, _) in scale.iter().enumerate() {
            let axis_values = || scene_mesh.positions_m.iter().map(|point| point[axis]);
            near(
                bounds_m[0][axis],
                axis_values().fold(f32::INFINITY, f32::min),
            );
            near(
                bounds_m[1][axis],
                axis_values().fold(f32::NEG_INFINITY, f32::max),
            );
        }
        if index == 2 {
            assert_eq!(scene_mesh.positions_m, mesh.positions);
            assert_eq!(scene_mesh.normals, mesh.normals);
        }
    }
    near(extent(&build_handle(&adjusted).unwrap(), 2), 0.020);
}

#[test]
fn preserves_outlines_inner_outlines_and_drag_handles_in_the_source_coordinates() {
    let body = "blade {\n\
        let outline = path2(-1mm, 0mm).lineTo(2mm, 0mm).lineTo(2mm, 3mm).close()\n\
        let body = outline.extrude(40mm)\n\
        let ring = tube(12mm, 9mm, 35mm)\n\
        } grip {} trail {}\n";
    let text = format!("{body}adjust {{ thickness = 2 length = 1.5 }}");
    let count = geometry_steps(body.as_bytes()).unwrap().len();
    for stop in 1..=count {
        let original = geometry_scene(body.as_bytes(), stop).unwrap();
        let adjusted = geometry_scene(text.as_bytes(), stop).unwrap();
        assert_eq!(adjusted.section, original.section, "stop {stop}");
    }
    let path = geometry_scene(text.as_bytes(), 4).unwrap().section.unwrap();
    assert!(!path.handles.is_empty());
    let tube = geometry_scene(text.as_bytes(), count)
        .unwrap()
        .section
        .unwrap();
    assert!(!tube.inner_points_m.is_empty());
}

#[test]
fn scales_custom_trails_and_applies_visibility_and_color_to_every_kind() {
    let text = format!(
        "adjust {{ thickness = 1.5 length = 2 trailLength = 0.5 trailOpacity = 2\n\
                   trailColor = #123ABC showTrail = false }}\n\
         {WIDTH}blade {{ let body = box(10mm, 20mm, 40mm) }} grip {{}}\n\
         trail {{ let stockTrail = stock\n\
                  let ribbon = plane(bottom = width, top = 100mm, duration = 200ms, opacity = 0.25)\n\
                  let edge = line(z = 100mm, width = 20mm, opacity = 0.75, color = #111111) }}"
    );
    let definition = open(text.as_bytes()).unwrap();
    let [stock, plane, line] = definition.trails() else {
        panic!("expected three trails");
    };
    assert_eq!(stock.kind(), TrailKind::Stock);
    assert_eq!(stock.duration_s(), 0.15);
    assert_eq!(stock.opacity(), 1.0);
    for trail in [stock, plane, line] {
        assert!(!trail.visible());
        assert!(trail.has_color_override());
        assert_eq!(
            trail.color(),
            &TrailColor::Solid(BladeColor::FixedSrgb([0x12, 0x3a, 0xbc]))
        );
    }
    near(plane.bottom_m(), 0.02);
    near(plane.top_m(), 0.2);
    near(plane.duration_s(), 0.1);
    near(plane.opacity(), 0.5);
    near(line.z_m(), 0.2);
    near(line.width_m(), 0.03);
    near(line.duration_s(), 0.075);
    assert_eq!(line.opacity(), 1.0);

    let steps = geometry_steps(text.as_bytes()).unwrap();
    let scene = geometry_scene(text.as_bytes(), steps.len()).unwrap();
    assert_eq!(scene.adjustments(), definition.adjustments());
    assert_eq!(scene.trails, definition.trails());
    assert_eq!(
        steps.last().unwrap().change,
        GeometryChange::Trail {
            kind: TrailKind::Line,
            duration_s: line.duration_s(),
            opacity: 1.0
        }
    );
}

#[test]
fn suppresses_solid_and_gradient_frame_colors_only_on_overridden_trails() {
    let body = "blade { let body = box(10mm, 20mm, 40mm).onFrame { self.color(#111122) } }\n\
                grip {}\n\
                trail { let a = line(z = 0mm, width = 1mm).onFrame { self.color(#123456) }\n\
                        let b = plane(bottom = 0mm, top = 100mm).onFrame { self.color(gradient(0 #000000, 1 #FFFFFF)) } }\n";
    let baseline = open(body.as_bytes()).unwrap();
    let mut updates = [FrameUpdate::default(); 3];
    assert_eq!(
        baseline
            .frame_program()
            .unwrap()
            .evaluate(0.0, &mut updates),
        Ok(3)
    );
    assert_eq!(updates[1].target, FrameTarget::Trail(0));
    assert_eq!(updates[2].target, FrameTarget::Trail(1));
    assert!(
        baseline
            .trails()
            .iter()
            .all(|trail| trail.visible() && !trail.has_color_override())
    );

    let text = format!("{body}adjust {{ trailColor = #FF00CC }}");
    let definition = open(text.as_bytes()).unwrap();
    let partial = evaluate_geometry(text.as_bytes(), usize::MAX).unwrap();
    for program in [
        definition.frame_program().unwrap(),
        &partial.frame.as_ref().unwrap().program,
    ] {
        assert_eq!(program.evaluate(0.0, &mut updates), Ok(1));
        assert_eq!(updates[0].target, FrameTarget::Mesh(0));
        assert_eq!(updates[0].paint, FramePaint::Solid([0x11, 0x11, 0x22]));
    }
    let invalid_handler = text.replace("self.color(#123456)", "self.color(unknown)");
    assert!(open(invalid_handler.as_bytes()).is_err());
}

#[test]
fn partial_evaluation_uses_trailing_and_leading_adjustments_before_a_broken_step() {
    let body = format!(
        "{WIDTH}blade {{ let body = box(width, 20mm, 40mm).move(z = 10mm).rotate(x = missing) }}\n\
         grip {{}} trail {{}}\n"
    );
    let adjustment = "adjust { thickness = 2 length = 0.5 param.width = 2cm }\n";
    for text in [format!("{adjustment}{body}"), format!("{body}{adjustment}")] {
        let partial = evaluate_geometry(text.as_bytes(), usize::MAX).unwrap();
        assert_eq!(partial.displayed_stop, 2);
        assert_eq!(partial.steps.len(), 2);
        assert_eq!(partial.scene.adjustments().length, 0.5);
        let bounds = partial.steps[1].change.clone();
        let GeometryChange::Mesh { bounds_m, .. } = bounds else {
            panic!("expected mesh bounds");
        };
        near(bounds_m[0][0], -0.02);
        near(bounds_m[1][0], 0.02);
        near(bounds_m[0][2], -0.005);
        near(bounds_m[1][2], 0.015);
        assert_eq!(
            partial.halt.unwrap().span,
            text.find("missing").unwrap()..text.find("missing").unwrap() + 7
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

#[test]
fn source_size_limit_includes_the_adjustment_block() {
    let text = format!("{BODY}adjust {{ length = 2 }}\n//");
    let text = format!("{text}{}", "x".repeat(MAX_SOURCE_BYTES - text.len()));
    assert_eq!(open(text.as_bytes()).unwrap().adjustments().length, 2.0);
    assert!(evaluate_geometry(text.as_bytes(), 1).is_ok());
    let too_long = text + "x";
    let strict = open(too_long.as_bytes()).unwrap_err();
    assert!(strict.message.contains("65536"));
    assert_eq!(
        evaluate_geometry(too_long.as_bytes(), 1).unwrap_err(),
        strict
    );
    assert_eq!(analyze(&too_long).diagnostics()[0].range, 0..0);
}
