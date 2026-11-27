use std::fmt::Write;

use scriptsaber_core::{build_mesh, open};

const STATIC: &[u8] = include_bytes!("../examples/etched-saber-static.scriptsaber");
const MOTION: &[u8] = include_bytes!("../examples/etched-saber-motion.scriptsaber");
const BLADE: &str = "blade { let rib = cylinder(1.5mm, 680mm) }\n";

#[test]
fn motion_sample_keeps_the_static_geometry_and_materials() {
    let still = open(STATIC).unwrap();
    let moving = open(MOTION).unwrap();
    assert_eq!(still.meshes(), moving.meshes());
    for (still, moving) in still.meshes().iter().zip(moving.meshes()) {
        assert_eq!(build_mesh(still), build_mesh(moving));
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
