use scriptsaber_core::analysis::{Scope, ValueType, analyze};
use scriptsaber_core::{GeometryChange, TrailKind, geometry_steps, open};

const BODY: &str = "blade { let body = box(1mm, 1mm, 1mm) }\ngrip {}\n";

fn source(trail: &str) -> String {
    format!("{BODY}trail {{ {trail} }}\non frame {{}}\n")
}

#[test]
fn plane_and_line_apply_defaults_and_named_arguments_in_any_order() {
    let definition = open(
        source(
            "let sheet = plane(top = 700mm, bottom = 0mm) let edge = line(width = 8mm, z = 650mm)",
        )
        .as_bytes(),
    )
    .unwrap();
    let [sheet, edge] = definition.trails() else {
        panic!("expected two trails");
    };
    assert_eq!((sheet.name(), sheet.kind()), ("sheet", TrailKind::Plane));
    assert_eq!((sheet.bottom_m(), sheet.top_m()), (0.0, 0.7));
    assert_eq!((sheet.duration_s(), sheet.opacity()), (0.15, 1.0));
    assert_eq!(sheet.emission(), 1.0);
    assert_eq!(sheet.color(), scriptsaber_core::BladeColor::PlayerColor);
    assert_eq!((edge.name(), edge.kind()), ("edge", TrailKind::Line));
    assert_eq!((edge.z_m(), edge.width_m()), (0.65, 0.008));

    let custom = open(
        source(
            "let edge = line(z = 650mm, width = 8mm, emission = 2.5, opacity = 0.5, duration = 250ms, color = #1256FF)",
        )
        .as_bytes(),
    )
    .unwrap();
    let edge = &custom.trails()[0];
    assert_eq!(edge.duration_s(), 0.25);
    assert_eq!(edge.opacity(), 0.5);
    assert_eq!(edge.emission(), 2.5);
    assert_eq!(
        edge.color(),
        scriptsaber_core::BladeColor::FixedSrgb([0x12, 0x56, 0xFF])
    );
}

#[test]
fn stock_is_a_single_unchained_binding_that_delete_can_replace() {
    let definition =
        open(source("let first = stock delete first let second = stock").as_bytes()).unwrap();
    assert_eq!(definition.trails().len(), 1);
    assert_eq!(definition.trails()[0].kind(), TrailKind::Stock);

    for (trail, message) in [
        ("let a = stock let b = stock", "only one `stock`"),
        ("let a = stock.move", "cannot be chained"),
        ("let a = stock()", "takes no arguments"),
    ] {
        let error = open(source(trail).as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{trail}: {error}");
    }
}

#[test]
fn rejects_invalid_parameters_at_the_offending_argument() {
    for (trail, fragment, message) in [
        (
            "let a = plane(bottom = -1mm, top = 2mm)",
            "-1mm",
            "must be at least 0",
        ),
        ("let a = plane(bottom = 2mm, top = 2mm)", "", "top > bottom"),
        (
            "let a = plane(bottom = 0mm)",
            "",
            "requires `bottom` and `top`",
        ),
        (
            "let a = line(z = -1mm, width = 1mm)",
            "-1mm",
            "must be at least 0",
        ),
        (
            "let a = line(z = 0mm, width = 0mm)",
            "",
            "must be greater than 0",
        ),
        (
            "let a = line(z = 0mm, width = 101mm)",
            "101mm",
            "must be greater than 0",
        ),
        ("let a = line(z = 0mm)", "", "requires `z` and `width`"),
        (
            "let a = line(z = 0mm, width = 1mm, duration = 0ms)",
            "0ms",
            "duration",
        ),
        (
            "let a = line(z = 0mm, width = 1mm, duration = 3s)",
            "3s",
            "duration",
        ),
        (
            "let a = line(z = 0mm, width = 1mm, opacity = 2)",
            "2",
            "opacity",
        ),
        (
            "let a = line(z = 0mm, width = 1mm, emission = 9)",
            "9",
            "emission",
        ),
        (
            "let a = plane(bottom = 0mm, top = 1mm, width = 1mm)",
            "width",
            "unknown",
        ),
        (
            "let a = line(z = 0mm, width = 1mm, z = 2mm)",
            "z = 2mm",
            "duplicate argument",
        ),
        (
            "let a = sphere(bottom = 0mm, top = 1mm)",
            "",
            "expected `stock`",
        ),
    ] {
        let text = source(trail);
        let error = open(text.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{trail}: {error}");
        if !fragment.is_empty() {
            assert_eq!(
                error.byte_offset,
                text.find(fragment).unwrap(),
                "{trail}: {error}"
            );
        }
    }
}

#[test]
fn caps_live_trail_bindings_and_releases_deleted_slots() {
    let mut trail = String::new();
    for index in 0..32 {
        trail.push_str(&format!("let t{index} = line(z = 0mm, width = 1mm) "));
    }
    assert_eq!(open(source(&trail).as_bytes()).unwrap().trails().len(), 32);
    let overflow = source(&format!("{trail}let extra = line(z = 0mm, width = 1mm)"));
    let error = open(overflow.as_bytes()).unwrap_err();
    assert!(error.message.contains("32 live trails"), "{error}");

    let replaced = source(&format!(
        "{trail} delete t0 let extra = line(z = 0mm, width = 1mm)"
    ));
    assert_eq!(open(replaced.as_bytes()).unwrap().trails().len(), 32);
}

#[test]
fn geometry_steps_count_trail_bindings_and_deletions() {
    let text = source("let sheet = plane(bottom = 0mm, top = 1mm) delete sheet");
    let steps = geometry_steps(text.as_bytes()).unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(
        (steps[1].operation.as_str(), steps[1].target.as_ref()),
        ("let", "trail.sheet")
    );
    assert!(matches!(
        steps[1].change,
        GeometryChange::Trail {
            kind: TrailKind::Plane,
            ..
        }
    ));
    assert_eq!(
        (steps[2].operation.as_str(), steps[2].target.as_ref()),
        ("delete", "trail.sheet")
    );
    assert_eq!(steps[2].change, GeometryChange::TrailDeleted);
}

#[test]
fn analysis_types_trail_bindings_and_completes_trail_values() {
    let text = source("let sheet = plane(bottom = 0mm, top = 1mm)\ndelete sheet\nlet edge = ");
    let analysis = analyze(&text);
    let sheet = analysis
        .declarations()
        .iter()
        .find(|binding| binding.name == "sheet")
        .unwrap();
    assert_eq!(
        (sheet.scope, sheet.value_type),
        (Scope::Trail, ValueType::Trail)
    );
    assert!(sheet.deleted_at.is_some());
    let cursor = text.rfind("let edge = ").unwrap() + "let edge = ".len();
    let labels: Vec<_> = analysis
        .complete(cursor)
        .candidates
        .into_iter()
        .map(|candidate| candidate.label)
        .collect();
    for expected in ["stock", "plane", "line"] {
        assert!(labels.iter().any(|label| label == expected), "{labels:?}");
    }
    let delete = text.find("delete ").unwrap() + "delete ".len();
    assert!(
        analysis
            .complete(delete)
            .candidates
            .iter()
            .any(|candidate| candidate.label == "sheet")
    );
}
