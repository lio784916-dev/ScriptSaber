use scriptsaber_core::analysis::{Scope, ValueType, analyze};
use scriptsaber_core::{
    FramePaint, FrameTarget, GeometryChange, TrailBlend, TrailColor, TrailKind, geometry_scene,
    geometry_steps, open,
};

const BODY: &str = "blade { let body = box(1mm, 1mm, 1mm) }\ngrip {}\n";

fn source(trail: &str) -> String {
    format!("{BODY}trail {{ {trail} }}\non frame {{}}\n")
}

#[test]
fn blend_defaults_to_additive_and_accepts_alpha() {
    let definition = open(
        source("let a = plane(bottom = 0mm, top = 1mm) let b = line(z = 0mm, width = 1mm, blend = alpha)")
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(definition.trails()[0].blend(), TrailBlend::Additive);
    assert_eq!(definition.trails()[1].blend(), TrailBlend::Alpha);

    for trail in [
        "let a = line(z = 0mm, width = 1mm, blend = stock)",
        "let a = plane(bottom = 0mm, top = 1mm, blend = 1)",
    ] {
        let text = source(trail);
        let error = open(text.as_bytes()).unwrap_err();
        assert!(error.message.contains("blend"), "{trail}: {error}");
    }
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
    assert_eq!(
        sheet.color(),
        &TrailColor::Solid(scriptsaber_core::BladeColor::PlayerColor)
    );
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
        &TrailColor::Solid(scriptsaber_core::BladeColor::FixedSrgb([0x12, 0x56, 0xFF]))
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
fn geometry_scene_trails_follow_live_bindings_at_every_stop() {
    let text = "\
blade { let body = box(1mm, 1mm, 1mm) }
trail {
    let sheet = plane(bottom = 0mm, top = 1mm)
    delete sheet
    let edge = line(z = 0mm, width = 1mm)
}
grip { let handle = box(2mm, 2mm, 10mm) }
on frame {}
";
    let trails_at = |stop| geometry_scene(text.as_bytes(), stop).unwrap().trails;

    assert!(trails_at(0).is_empty());
    assert!(trails_at(1).is_empty());

    let sheet = trails_at(2);
    assert_eq!(sheet.len(), 1);
    assert_eq!(
        (sheet[0].name(), sheet[0].kind()),
        ("sheet", TrailKind::Plane)
    );

    assert!(trails_at(3).is_empty());

    let edge = trails_at(4);
    assert_eq!(edge.len(), 1);
    assert_eq!((edge[0].name(), edge[0].kind()), ("edge", TrailKind::Line));

    let after_grip = trails_at(5);
    assert_eq!(after_grip, edge);
    assert_eq!(after_grip, open(text.as_bytes()).unwrap().trails());

    let scene = geometry_scene(text.as_bytes(), 4).unwrap();
    assert_eq!(scene.trail_creation_stops, vec![4]);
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

const BLADE: &str = "blade { let body = box(1mm, 1mm, 1mm) }";
const GRIP: &str = "grip {}";
const TRAIL: &str = "trail {}";
const FRAME: &str = "on frame {}";

#[test]
fn requires_each_top_level_block_exactly_once_in_any_order() {
    let blocks = [BLADE, GRIP, TRAIL, FRAME];
    for (skipped, expected) in [
        (0, "expected `blade`"),
        (1, "expected `grip`"),
        (2, "expected `trail`"),
        (3, "expected `on frame`"),
    ] {
        let text = blocks
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != skipped)
            .map(|(_, block)| *block)
            .collect::<Vec<_>>()
            .join("\n");
        let error = open(text.as_bytes()).unwrap_err();
        assert!(error.message.contains(expected), "{text}: {error}");
        assert_eq!(error.byte_offset, text.len(), "{text}: {error}");
    }

    let reordered = [FRAME, TRAIL, GRIP, BLADE].join("\n");
    assert!(open(reordered.as_bytes()).is_ok());

    for (block, message) in [
        (BLADE, "duplicate `blade` block"),
        (GRIP, "duplicate `grip` block"),
        (TRAIL, "duplicate `trail` block"),
        (FRAME, "duplicate `on frame` block"),
    ] {
        let text = format!("{}\n{block}", blocks.join("\n"));
        let error = open(text.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{text}: {error}");
        assert_eq!(
            error.byte_offset,
            text.rfind(block).unwrap(),
            "{text}: {error}"
        );
    }
}

#[test]
fn updates_live_plane_and_line_trails_inside_on_frame() {
    let text = format!(
        "{BODY}trail {{ let a = line(z = 0mm, width = 1mm) let b = plane(bottom = 0mm, top = 1mm) }}\n\
         on frame {{ trail.a.color(#FFFFFF) trail.b.color(mix(#000000, #102030, saber.speed / (1m / 1s))) }}"
    );
    let definition = open(text.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    let mut updates = [scriptsaber_core::FrameUpdate::default(); 2];
    assert_eq!(program.evaluate(0.5, &mut updates), Ok(2));
    assert_eq!(updates[0].target, FrameTarget::Trail(0));
    let scriptsaber_core::FramePaint::Solid(first) = updates[0].paint else {
        panic!("expected a solid update");
    };
    assert_eq!(first, [0xFF, 0xFF, 0xFF]);
    assert_eq!(updates[1].target, FrameTarget::Trail(1));
    let scriptsaber_core::FramePaint::Solid(second) = updates[1].paint else {
        panic!("expected a solid update");
    };
    assert_eq!(second, [0x08, 0x10, 0x18]);
}

#[test]
fn on_frame_gradients_accept_player_stops_and_clamp_dynamic_positions() {
    let text = format!(
        "{BODY}trail {{ let a = line(z = 0mm, width = 1mm) }}\n\
         on frame {{ trail.a.color(gradient(saber.speed / (8m / 1s) context.playerColor, 0.2 #00FF00, 1 #FF0000)) }}"
    );
    let definition = open(text.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    let mut updates = [scriptsaber_core::FrameUpdate::default(); 1];
    assert_eq!(program.evaluate(4.0, &mut updates), Ok(1));
    let FramePaint::Gradient(gradient) = updates[0].paint else {
        panic!("expected a gradient");
    };
    assert_eq!(gradient.stops().len(), 3);
    assert_eq!(
        gradient.stops()[0].color,
        scriptsaber_core::BladeColor::PlayerColor
    );
    assert_eq!(gradient.stops()[1].position, 0.5);
    assert_eq!(
        gradient.stops()[2].color,
        scriptsaber_core::BladeColor::FixedSrgb([0xFF, 0, 0])
    );

    assert_eq!(program.evaluate(8.0, &mut updates), Ok(1));
    let FramePaint::Gradient(gradient) = updates[0].paint else {
        panic!("expected a gradient");
    };
    assert_eq!(gradient.stops()[0].position, 1.0);
    assert_eq!(gradient.stops()[1].position, 1.0);

    let toolate = format!(
        "{BODY}trail {{ let a = line(z = 0mm, width = 1mm) }}\n\
         on frame {{ trail.a.color(gradient(0.5 #FFFFFF, 0.4 #000000)) }}"
    );
    assert!(open(toolate.as_bytes()).is_err());

    let mixed = format!(
        "{BODY}trail {{ let a = line(z = 0mm, width = 1mm) }}\n\
         on frame {{ trail.a.color(#FFFFFF) trail.a.color(gradient(0 #000000, 1 #FFFFFF)) }}"
    );
    let definition = open(mixed.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    let mut updates = [scriptsaber_core::FrameUpdate::default(); 2];
    assert_eq!(program.evaluate(0.0, &mut updates), Ok(2));
    assert!(matches!(
        updates[0].paint,
        FramePaint::Solid([0xFF, 0xFF, 0xFF])
    ));
    assert!(matches!(updates[1].paint, FramePaint::Gradient(_)));
}

#[test]
fn rejects_stock_removed_unknown_later_and_player_colored_trail_updates() {
    for (text, message, target) in [
        (
            format!(
                "{BODY}trail {{ let standard = stock }}\non frame {{ trail.standard.color(#FFFFFF) }}"
            ),
            "stock",
            "standard.color",
        ),
        (
            format!(
                "{BODY}trail {{ let a = line(z = 0mm, width = 1mm) delete a }}\non frame {{ trail.a.color(#FFFFFF) }}"
            ),
            "surviving trail",
            "a.color",
        ),
        (
            format!("{BODY}trail {{}}\non frame {{ trail.a.color(#FFFFFF) }}"),
            "unknown frame target",
            "a.color",
        ),
        (
            format!(
                "{BODY}trail {{ let a = line(z = 0mm, width = 1mm) }}\non frame {{ trail.a.color(context.playerColor) }}"
            ),
            "fixed sRGB",
            "context",
        ),
        (
            format!(
                "on frame {{ trail.a.color(#FFFFFF) }}\n{BODY}trail {{ let a = line(z = 0mm, width = 1mm) }}"
            ),
            "surviving trail",
            "a.color",
        ),
    ] {
        let error = open(text.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{error}");
        assert_eq!(error.byte_offset, text.find(target).unwrap(), "{error}");
    }
}

#[test]
fn static_gradients_accept_stops_and_sample_srgb_colors() {
    let text = format!(
        "{BODY}trail {{ let sheet = plane(bottom = 0mm, top = 700mm, emission = 2, color = gradient(0 #FF0000, 0.5 #00FF00, 1 #0000FF)) }}\non frame {{}}"
    );
    let analysis = analyze(&text);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    let definition = open(text.as_bytes()).unwrap();
    let TrailColor::Gradient(stops) = definition.trails()[0].color() else {
        panic!("expected a gradient");
    };
    assert_eq!(stops.len(), 3);
    assert_eq!(stops[1].position, 0.5);
    let color = definition.trails()[0].color();
    assert_eq!(
        color.sample(0.0, [10, 20, 30], 2.0),
        scriptsaber_core::TrailSample {
            color_srgb: [0xFF, 0, 0],
            bloom_alpha: 0.0,
        }
    );
    assert_eq!(
        color.sample(0.25, [10, 20, 30], 2.0).color_srgb,
        [0x80, 0x80, 0]
    );
    assert_eq!(
        color.sample(1.0, [10, 20, 30], 2.0).color_srgb,
        [0, 0, 0xFF]
    );
}

#[test]
fn gradients_allow_equal_positions_and_player_color_bloom() {
    let text = format!(
        "{BODY}trail {{ let sheet = line(z = 0mm, width = 1mm, emission = 1.5, color = gradient(0 context.playerColor, 0.5 #FF0000, 0.5 #00FF00, 1 #0000FF)) }}\non frame {{}}"
    );
    let definition = open(text.as_bytes()).unwrap();
    let color = definition.trails()[0].color();
    assert_eq!(
        color.sample(0.0, [10, 20, 30], 1.5),
        scriptsaber_core::TrailSample {
            color_srgb: [10, 20, 30],
            bloom_alpha: 1.0,
        }
    );
    assert_eq!(
        color.sample(0.5, [10, 20, 30], 1.5).color_srgb,
        [0, 0xFF, 0]
    );
    assert_eq!(
        color.sample(0.75, [10, 20, 30], 1.5).color_srgb,
        [0, 0x80, 0x80]
    );
}

#[test]
fn static_gradients_reject_invalid_stop_counts_positions_and_order() {
    let cases = [
        "gradient(0 #FF0000)",
        "gradient(0 #FF0000, 0.5 #00FF00, 1 #0000FF, 1 #FFFFFF, 1 #000000)",
        "gradient(-0.1 #FF0000, 1 #00FF00)",
        "gradient(0 #FF0000, 1.1 #00FF00)",
        "gradient(0.5 #FF0000, 0.25 #00FF00)",
        "gradient(0 1mm, 1 #00FF00)",
    ];
    for gradient in cases {
        let text = format!(
            "{BODY}trail {{ let sheet = plane(bottom = 0mm, top = 1mm, color = {gradient}) }}\non frame {{}}"
        );
        assert!(open(text.as_bytes()).is_err(), "{gradient}");
    }
}

#[test]
fn plane_and_line_accept_player_color_and_global_numeric_bindings() {
    let text = "\
let low = 0mm
let high = 600mm
blade { let body = box(1mm, 1mm, 200mm) }
grip {}
trail {
    let sheet = plane(bottom = low, top = high - 50mm, color = context.playerColor, emission = 1.5)
    let edge = line(z = high, width = 4mm + 4mm, color = context.playerColor)
}
on frame {}
";
    let definition = open(text.as_bytes()).unwrap();
    let [sheet, edge] = definition.trails() else {
        panic!("expected two trails");
    };
    assert_eq!((sheet.bottom_m(), sheet.top_m()), (0.0, 0.55));
    assert_eq!(
        sheet.color(),
        &TrailColor::Solid(scriptsaber_core::BladeColor::PlayerColor)
    );
    assert_eq!(sheet.emission(), 1.5);
    assert_eq!((edge.z_m(), edge.width_m()), (0.6, 0.008));
    assert_eq!(
        edge.color(),
        &TrailColor::Solid(scriptsaber_core::BladeColor::PlayerColor)
    );

    let analysis = analyze(text);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
    let labels = |cursor: usize| {
        analysis
            .complete(cursor)
            .candidates
            .into_iter()
            .map(|candidate| candidate.label)
            .collect::<Vec<_>>()
    };
    let bottom = text.find("bottom = ").unwrap() + "bottom = ".len();
    assert!(labels(bottom).iter().any(|label| label == "low"));
    let z = text.find("z = high").unwrap() + "z = ".len();
    assert!(labels(z).iter().any(|label| label == "high"));
    let color = text.find("color = ").unwrap() + "color = ".len();
    assert!(
        labels(color)
            .iter()
            .any(|label| label == "context.playerColor")
    );
}

#[test]
fn rejects_values_just_above_the_trail_limits() {
    for (trail, fragment) in [
        (
            "let a = line(z = 0mm, width = 100.000001mm)",
            "100.000001mm",
        ),
        (
            "let a = line(z = 0mm, width = 1mm, duration = 2.00000001s)",
            "2.00000001s",
        ),
        (
            "let a = line(z = 0mm, width = 1mm, opacity = 1.00000001)",
            "1.00000001",
        ),
        (
            "let a = line(z = 0mm, width = 1mm, emission = 8.0000001)",
            "8.0000001",
        ),
    ] {
        let text = source(trail);
        let error = open(text.as_bytes()).unwrap_err();
        assert_eq!(
            error.byte_offset,
            text.find(fragment).unwrap(),
            "{trail}: {error}"
        );
    }
}

#[test]
fn trail_diagnostics_point_at_the_value_token() {
    let text = source("let a =\n  plane(bottom = 5mm, top = 1mm)");
    let error = open(text.as_bytes()).unwrap_err();
    assert!(error.message.contains("top > bottom"), "{error}");
    assert_eq!(error.byte_offset, text.find("plane").unwrap(), "{error}");

    let text = source("let a =\n  stock.move()");
    let error = open(text.as_bytes()).unwrap_err();
    assert!(error.message.contains("cannot be chained"), "{error}");
    assert_eq!(error.byte_offset, text.find("stock").unwrap(), "{error}");
}

#[test]
fn stock_call_span_stops_before_trailing_trivia() {
    let text = "blade { let body = box(1mm, 1mm, 1mm) }\ngrip {}\ntrail { let a = stock  // trailing comment\n}\non frame {}\n";
    let steps = geometry_steps(text.as_bytes()).unwrap();
    let step = steps
        .iter()
        .find(|step| step.target.as_ref() == "trail.a")
        .unwrap();
    assert_eq!(&text[step.call_span.clone()], "let a = stock");
}
