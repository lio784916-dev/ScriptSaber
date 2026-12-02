use std::fmt::Write;

use scriptsaber_core::{FrameEvaluationError, FramePaint, FrameTarget, FrameUpdate, open};

const RIB_MOTION: &str = "let etchedSteel = material().color(#A4ADB9).emission(1.15)\nlet ribRest = #275D88\nlet ribFast = #80E8F2\n\nblade {\n    let body = box(40mm, 12mm, 700mm).move(z = 350mm).material(etchedSteel)\n    let rib = cylinder(1.5mm, 680mm)\n        .move(y = 7mm, z = 350mm)\n        .material(etchedSteel)\n        .color(ribRest)\n        .emission(1.5)\n}\n\ngrip {}\n\ntrail {}\n\non frame {\n    let t = (saber.speed / (8m / 1s)).clamp(0, 1)\n    blade.rib.color(mix(ribRest, ribFast, t))\n}\n";
const COMPACT: &[u8] = include_bytes!("../examples/compact-prism-core.scriptsaber");
const FULL: &[u8] = include_bytes!("../examples/etched-saber.scriptsaber");
const BLADE: &str = "blade { let rib = cylinder(1.5mm, 680mm) }\ngrip {}\ntrail {}\n";

#[test]
fn evaluates_etched_samples_for_either_hand_using_a_reusable_buffer() {
    let sentinel = FrameUpdate {
        target: FrameTarget::Mesh(usize::MAX),
        paint: FramePaint::Solid([255; 3]),
    };
    for (source, update_count) in [(RIB_MOTION.as_bytes(), 1), (FULL, 2)] {
        let definition = open(source).unwrap();
        let program = definition.frame_program().unwrap();
        assert_eq!(program.update_count(), update_count);
        let mut updates = [sentinel; 3];
        for (speed, body, rib) in [
            (0.0, [0x28, 0x63, 0xAD], [0x27, 0x5D, 0x88]),
            (8.0, [0x52, 0xF4, 0xFF], [0x80, 0xE8, 0xF2]),
            (4.0, [0x3D, 0xAC, 0xD6], [0x54, 0xA3, 0xBD]),
            (f32::MAX, [0x52, 0xF4, 0xFF], [0x80, 0xE8, 0xF2]),
            (0.0, [0x28, 0x63, 0xAD], [0x27, 0x5D, 0x88]),
        ] {
            assert_eq!(program.evaluate(speed, &mut updates), Ok(update_count));
            let expected = [("body", body), ("rib", rib)];
            for (update, (name, color)) in updates.iter().zip(&expected[2 - update_count..]) {
                let FrameTarget::Mesh(index) = update.target else {
                    panic!("expected a mesh target");
                };
                assert_eq!(definition.meshes()[index].name(), *name);
                let FramePaint::Solid(actual) = update.paint else {
                    panic!("expected a solid update");
                };
                assert_eq!(actual, *color);
            }
            assert_eq!(updates[update_count..], [sentinel; 3][update_count..]);
        }
    }
}

#[test]
fn definitions_without_color_updates_have_no_frame_program() {
    assert!(open(COMPACT).unwrap().frame_program().is_none());
    for body in ["", "let t = saber.speed"] {
        let source = format!("{BLADE}on frame {{ {body} }}");
        assert!(open(source.as_bytes()).unwrap().frame_program().is_none());
    }
}

#[test]
fn failed_evaluations_preserve_the_entire_rust_output_buffer() {
    let tiny = format!("0.{}1", "0".repeat(299));
    let huge = format!("1{}", "0".repeat(308));
    for (first, second, speed) in [(&tiny, &huge, f32::MAX), (&huge, &tiny, f32::from_bits(1))] {
        let source = format!(
            "{BLADE}on frame {{\n\
                blade.rib.color(#ABCDEF)\n\
                let t = saber.speed / (8m / 1s) / {first} / {second}\n\
                blade.rib.color(mix(#000000, #FFFFFF, t))\n\
             }}"
        );
        let definition = open(source.as_bytes()).unwrap();
        let program = definition.frame_program().unwrap();
        let sentinel = FrameUpdate {
            target: FrameTarget::Mesh(usize::MAX),
            paint: FramePaint::Solid([255; 3]),
        };
        let mut updates = [sentinel; 2];
        for capacity in [updates.len(), updates.len() - 1] {
            assert_eq!(
                program.evaluate(speed, &mut updates[..capacity]),
                Err(FrameEvaluationError::UnrepresentableNumber)
            );
            assert_eq!(updates, [sentinel; 2]);
        }
        for (speed, capacity) in [
            (-1.0, 2),
            (f32::NAN, 2),
            (f32::INFINITY, 2),
            (f32::NEG_INFINITY, 2),
            (f32::NAN, 1),
        ] {
            assert_eq!(
                program.evaluate(speed, &mut updates[..capacity]),
                Err(FrameEvaluationError::InvalidSpeed)
            );
            assert_eq!(updates, [sentinel; 2]);
        }
        assert_eq!(
            program.evaluate(0.0, &mut updates[..1]),
            Err(FrameEvaluationError::BufferTooSmall { required: 2 })
        );
        assert_eq!(updates, [sentinel; 2]);
        assert_eq!(program.evaluate(0.0, &mut updates), Ok(2));
        assert_eq!(
            updates.map(|update| match update.paint {
                FramePaint::Solid(color) => color,
                FramePaint::Gradient(_) => panic!("expected solid updates"),
            }),
            [[0xAB, 0xCD, 0xEF], [0, 0, 0]]
        );
    }
}

#[test]
fn reports_frame_type_scope_and_target_errors_at_the_source() {
    for (body, target, message) in [
        (
            "let t = saber.speed / 8m",
            "/",
            "cannot divide speed by length",
        ),
        (
            "let t = saber.speed / (0m / 1s)",
            "(0m",
            "positive constant divisor",
        ),
        ("let t = 4m / 0s", "0s", "positive constant divisor"),
        (
            "let t = saber.speed / saber.speed",
            "saber.speed }",
            "positive constant divisor",
        ),
        (
            "let t = saber.speed.clamp(0, 1)",
            "clamp",
            "clamp requires a unitless number",
        ),
        ("let t = (1).clamp(1, 0)", "clamp", "lower bound"),
        (
            "let t = (1).clamp(1s, 2)",
            "1s",
            "bounds must be unitless constants",
        ),
        (
            "let t = (1).clamp(0, saber.speed / (8m / 1s))",
            "saber.speed",
            "bounds must be unitless constants",
        ),
        (
            "let t = earlier let earlier = 1",
            "earlier",
            "unknown frame number",
        ),
        ("let saber = 1", "saber", "reserved"),
        ("let t = 1 let t = 2", "t = 2", "duplicate frame name"),
        (
            "blade.rib.color(mix(#000000, #FFFFFF, 1s))",
            "1s",
            "mix amount must be a unitless number",
        ),
        (
            "blade.rib.color(context.playerColor)",
            "context",
            "must be fixed sRGB colors",
        ),
        ("blade.rib.color(future)", "future", "unknown color"),
        (
            "blade.guide.color(#000000)",
            "guide",
            "unknown frame target",
        ),
        (
            "grip.rib.color(#000000)",
            "rib.color",
            "unknown frame target",
        ),
    ] {
        let source = format!("{BLADE}on frame {{ {body} }}");
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{body}: {error}");
        let expected = source.find(target).unwrap();
        assert_eq!(error.byte_offset, expected, "{body}: {error}");
    }
}

#[test]
fn checks_prior_live_targets_and_bounds_frame_syntax() {
    let late = format!("on frame {{ blade.rib.color(#000000) }} {BLADE}");
    assert!(
        open(late.as_bytes())
            .unwrap_err()
            .message
            .contains("surviving mesh first")
    );
    let deleted = b"blade { let rib = box(1mm, 1mm, 1mm) let keep = box(1mm, 1mm, 1mm) delete rib }
        on frame { blade.rib.color(#000000) }";
    assert!(
        open(deleted)
            .unwrap_err()
            .message
            .contains("surviving mesh first")
    );
    let duplicate = format!("{BLADE} on frame {{}} on frame {{}}");
    assert!(
        open(duplicate.as_bytes())
            .unwrap_err()
            .message
            .contains("duplicate `on frame`")
    );

    let nested = format!(
        "{BLADE} on frame {{ let v = {}1{} }}",
        "(".repeat(30),
        ")".repeat(30)
    );
    assert!(
        open(nested.as_bytes())
            .unwrap_err()
            .message
            .contains("16 levels")
    );
    let mut many = format!("{BLADE} on frame {{ ");
    for i in 0..129 {
        write!(many, "let v{i} = 0 ").unwrap();
    }
    many.push('}');
    assert!(
        open(many.as_bytes())
            .unwrap_err()
            .message
            .contains("128 expression and statement steps")
    );
}
