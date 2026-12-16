use scriptsaber_abi::MAX_SOURCE_BYTES;
use scriptsaber_frame::FrameProgramExt;
use scriptsaber_geometry::{build, build_handle};
use scriptsaber_lang::{
    GeometryChange, evaluate_geometry, geometry_scene, geometry_steps, open, open_with_parameters,
};
use scriptsaber_model::{
    BladeColor, FramePaint, FrameTarget, FrameUpdate, Mesh, SaberAdjustments, TrailColor, TrailKind,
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
        trail_emission: 1.0,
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
    }
}

#[test]
fn rejects_invalid_adjustments_with_a_matching_strict_and_partial_diagnostic() {
    for (adjustment, offending, message) in include!("fixtures/invalid_adjustments.rs") {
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
fn preserves_path_outlines_and_drag_handles_in_the_source_coordinates() {
    let body = "blade {\n\
        let outline = path2(-1mm, 0mm).lineTo(2mm, 0mm).lineTo(2mm, 3mm).close()\n\
        let body = outline.extrude(40mm)\n\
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
}

#[test]
fn common_adjustment_device_inputs_preserve_the_requested_visibility() {
    let inputs = [
        (
            include_bytes!("../../../tools/TestHarness/fixtures/common-adjustments.scriptsaber")
                .as_slice(),
            true,
            [true, true, true],
        ),
        (
            include_bytes!(
                "../../../tools/TestHarness/fixtures/common-adjustments-zero-duration.scriptsaber"
            )
            .as_slice(),
            true,
            [false, false, false],
        ),
        (
            include_bytes!(
                "../../../tools/TestHarness/fixtures/common-adjustments-zero-emission.scriptsaber"
            )
            .as_slice(),
            true,
            [false, true, false],
        ),
        (
            include_bytes!(
                "../../../tools/TestHarness/fixtures/common-adjustments-zero-length.scriptsaber"
            )
            .as_slice(),
            false,
            [false, false, false],
        ),
        (
            include_bytes!(
                "../../../tools/TestHarness/fixtures/common-adjustments-zero-opacity.scriptsaber"
            )
            .as_slice(),
            true,
            [false, false, false],
        ),
        (
            include_bytes!(
                "../../../tools/TestHarness/fixtures/common-adjustments-zero-thickness.scriptsaber"
            )
            .as_slice(),
            false,
            [true, true, false],
        ),
    ];
    for (source, mesh_visible, trails_visible) in inputs {
        let definition = open(source).unwrap();
        assert!(definition.adjustments().show_trail);
        for mesh in [build(&definition), build_handle(&definition).unwrap()] {
            assert_eq!(!mesh.indices.is_empty(), mesh_visible);
            assert!(mesh.normals.iter().flatten().all(|value| value.is_finite()));
        }
        for (trail, visible) in definition.trails().iter().zip(trails_visible) {
            assert_eq!(trail.visible(), visible, "{}", trail.name());
        }
    }
}

#[test]
fn adjusted_custom_trails_respect_rendering_limits() {
    let source = b"blade { let body = box(10mm, 20mm, 40mm) } grip {}
        trail { let edge = line(z = 10mm, width = 90mm, duration = 1s, opacity = 0.8, emission = 6) }
        adjust { thickness = 5 trailLength = 5 trailOpacity = 2 trailEmission = 2 }";
    let definition = open(source).unwrap();
    let trail = &definition.trails()[0];
    assert!(trail.visible());
    near(trail.width_m(), 0.1);
    near(trail.duration_s(), 2.0);
    near(trail.opacity(), 1.0);
    near(trail.emission(), 8.0);
    near(extent(&build(&definition), 0), 0.05);
}
