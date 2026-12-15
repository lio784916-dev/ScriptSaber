mod support;

use support::reject;

use scriptsaber_frame::FrameProgramExt;
use scriptsaber_frame::{FrameHistory, SongEventHistory};
use scriptsaber_lang::open;
use scriptsaber_model::{
    FRAME_EVENT_COMBO, FRAME_INPUT_EVENTS, FRAME_INPUT_SPEED, FrameContext, FrameEvaluationError,
    FrameEvent, FrameHand, FrameNotification, FramePaint, FramePart, FrameUpdate,
};

fn body_handler(handler: &str) -> String {
    format!(
        "blade {{ let body = box(1mm, 1mm, 1mm).onFrame {{ {handler} }} }} grip {{}} trail {{}}"
    )
}

#[test]
fn event_kinds_include_counts_and_elapsed_for_the_owning_part() {
    let source = body_handler(
        "self.color(if events.noteCut.count > 0 && events.bombCut.elapsed < 1s {
            #FFFFFF
        } else {
            #000000
        })",
    );
    let definition = open(source.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    assert_eq!(program.event_kinds(FramePart::Blade), 1 | (1 << 3));
    assert_eq!(program.event_kinds(FramePart::Grip), 0);
    assert_eq!(program.event_kinds(FramePart::Trail), 0);
}

#[test]
fn event_kinds_follow_latest_comparisons_and_explicit_patterns_in_each_part() {
    let definition = open(
        b"blade {
            event hit = when events.wrongDirection.count > 0
            let body = box(1mm, 1mm, 1mm).onFrame {
                let latest = events.latest()
                let expected = if events.combo > 0 { noteCut } else { bombCut }
                self.color(if expected != latest { #FFFFFF } else { #000000 })
            }
        }
        grip {
            event hit = when match events.latest() { wrongHand => true, _ => false }
        }
        trail {
            event hit = when events.latest() == fullCombo
        }",
    )
    .unwrap();
    let program = definition.frame_program().unwrap();
    assert_eq!(
        program.event_kinds(FramePart::Blade),
        1 | (1 << 1) | (1 << 3) | FRAME_EVENT_COMBO,
    );
    assert_eq!(program.event_kinds(FramePart::Grip), 1 << 2);
    assert_eq!(program.event_kinds(FramePart::Trail), 1 << 4);
}

#[test]
fn event_kinds_exclude_none_wildcard_and_non_input_event_literals() {
    for (handler, expected) in [
        (
            "self.color(if events.latest() == none { #FFFFFF } else { #000000 })",
            0,
        ),
        (
            "self.color(match events.latest() { none => #FFFFFF, _ => #000000 })",
            0,
        ),
        (
            "let kind = if events.combo > 0 { noteCut } else { bombCut }
          self.color(match kind { noteCut => #FFFFFF, _ => #000000 })",
            FRAME_EVENT_COMBO,
        ),
    ] {
        let source = body_handler(handler);
        let definition = open(source.as_bytes()).unwrap();
        let program = definition.frame_program().unwrap();
        assert_eq!(program.input_mask(), FRAME_INPUT_EVENTS);
        assert_eq!(program.event_kinds(FramePart::Blade), expected, "{handler}");
    }
}

#[test]
fn event_kinds_track_combo_in_each_parts_handler_and_unused_condition() {
    let parts = [
        (FramePart::Blade, "blade", "box(1mm, 1mm, 1mm)"),
        (FramePart::Grip, "grip", "box(1mm, 1mm, 1mm)"),
        (FramePart::Trail, "trail", "plane(bottom = 0mm, top = 1mm)"),
    ];
    assert_eq!(FRAME_EVENT_COMBO, 1 << 5);
    assert_eq!(FRAME_EVENT_COMBO & SongEventHistory::ALL_EVENTS, 0);
    for (selected, _, shape) in parts {
        for body in [
            "event unused = when false && events.combo > 0".to_owned(),
            format!(
                "let body = {shape}.onFrame {{
                    self.color(if events.combo > 0 {{ #FFFFFF }} else {{ #000000 }})
                }}"
            ),
        ] {
            let source: String = parts
                .iter()
                .map(|&(part, name, _)| {
                    let contents = if part == selected { body.as_str() } else { "" };
                    let base = if part == FramePart::Blade {
                        "let base = box(1mm, 1mm, 1mm)"
                    } else {
                        ""
                    };
                    format!("{name} {{ {contents}\n{base} }}\n")
                })
                .collect();
            let definition = open(source.as_bytes()).unwrap();
            let program = definition.frame_program().unwrap();
            for (part, _, _) in parts {
                let expected = if part == selected {
                    FRAME_EVENT_COMBO
                } else {
                    0
                };
                assert_eq!(program.event_kinds(part), expected, "{source}");
            }
        }
    }
}

#[test]
fn uses_typed_lazy_match_and_preserves_absence_through_division_and_gradient() {
    let source = include_str!("fixtures/frame-match.scriptsaber");
    let definition = open(source.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    assert_eq!(program.input_mask(), FRAME_INPUT_EVENTS);
    let evaluate = |context: FrameContext, color, gradient_stop| {
        let mut updates = [FrameUpdate::default(); 2];
        assert_eq!(program.evaluate_with_context(&context, &mut updates), Ok(2));
        assert_eq!(updates[0].paint, FramePaint::Solid(color));
        let FramePaint::Gradient(gradient) = updates[1].paint else {
            panic!("expected a gradient");
        };
        assert_eq!(gradient.stops()[1].position, gradient_stop);
    };
    evaluate(FrameContext::with_speed(0.0), [255; 3], 1.0);
    let mut history = SongEventHistory::default();
    history.record(0.0, Some(FrameHand::Left), FrameEvent::NoteCut);
    evaluate(
        history.context(0.5, FrameHand::Left, 0.0).unwrap(),
        [112, 64, 64],
        0.25,
    );
    history.record(0.5, Some(FrameHand::Left), FrameEvent::BombCut);
    history.set_combo(5);
    evaluate(
        history.context(0.5, FrameHand::Left, 0.0).unwrap(),
        [128; 3],
        0.5,
    );

    let huge_divisor = format!("0.{}1", "0".repeat(300));
    let source = body_handler(&format!(
        "let tint = match events.latest() {{
            noteCut => saber.speed / (1m / 1s) / {huge_divisor},
            _ => 0.5,
        }}
        self.color(mix(#000000, #FFFFFF, tint))"
    ));
    let definition = open(source.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    assert_eq!(program.input_mask(), FRAME_INPUT_SPEED | FRAME_INPUT_EVENTS);
    let mut update = [FrameUpdate::default()];
    assert_eq!(program.evaluate(f32::MAX, &mut update), Ok(1));
    let mut history = SongEventHistory::default();
    history.record(0.0, Some(FrameHand::Left), FrameEvent::NoteCut);
    let context = history.context(0.0, FrameHand::Left, f32::MAX).unwrap();
    let previous = update;
    assert_eq!(
        program.evaluate_with_context(&context, &mut update),
        Err(FrameEvaluationError::UnrepresentableNumber)
    );
    assert_eq!(update, previous);
}

#[test]
fn rejects_inconsistent_non_exhaustive_and_duplicate_patterns() {
    for (text, expected) in include!("fixtures/invalid_match_expressions.rs") {
        let source = body_handler(&format!("let a = {text}"));
        reject(&source, expected);
    }
}

#[test]
fn records_intermediate_combo_edges_and_resets_at_song_start() {
    let source = b"blade {
        event hundred = when events.combo > 0 && events.combo % 100 == 0
        event initial = when events.combo == 0
        let body = box(1mm, 1mm, 1mm).onFrame {
            self.color(mix(#FFFFFF, #000000, hundred.elapsed / 300ms))
        }
        let rib = box(1mm, 1mm, 1mm).onFrame {
            self.color(if initial.count == 0 { mix(#000000, #FF0000, hundred.count / 4) } else { #00FF00 })
        }
    }
    grip {}
    trail {
        event hundred = when events.combo > 0 && events.combo % 200 == 0
        let ribbon = plane(bottom = 0mm, top = 1mm).onFrame {
            self.color(gradient(0 #FFFFFF, (hundred.elapsed / 800ms).clamp(0, 1) #123456))
        }
    }";
    let definition = open(source).unwrap();
    let program = definition.frame_program().unwrap();
    let mut history = program.history().unwrap();
    let paints = |history: &FrameHistory<'_>, time, hand| {
        let mut updates = [FrameUpdate::default(); 3];
        assert_eq!(history.evaluate(time, hand, 0.0, &mut updates), Ok(3));
        let FramePaint::Gradient(gradient) = updates[2].paint else {
            panic!("expected gradient")
        };
        (
            updates[0].paint,
            updates[1].paint,
            gradient.stops()[1].position,
        )
    };
    let rest = (FramePaint::Solid([0; 3]), FramePaint::Solid([0; 3]), 1.0);
    assert_eq!(paints(&history, 0.0, FrameHand::Left), rest);

    let intermediate = [(0.0, 99), (0.125, 100), (0.25, 101)];
    for (time, combo) in intermediate {
        history
            .notify(time, FrameNotification::Combo(combo))
            .unwrap();
    }
    let middle = (
        FramePaint::Solid([149; 3]),
        FramePaint::Solid([64, 0, 0]),
        1.0,
    );
    assert_eq!(paints(&history, 0.25, FrameHand::Left), middle);
    assert_eq!(paints(&history, 0.25, FrameHand::Right), middle);
    assert_eq!(paints(&history, 0.25, FrameHand::Left), middle);
    assert_eq!(paints(&history, 0.5, FrameHand::Left).0, rest.0);

    for (time, combo) in [(1.0, 200), (1.125, 200), (1.25, 0), (1.5, 100)] {
        history
            .notify(time, FrameNotification::Combo(combo))
            .unwrap();
    }
    assert_eq!(
        paints(&history, 1.5, FrameHand::Left),
        (
            FramePaint::Solid([255; 3]),
            FramePaint::Solid([0, 255, 0]),
            0.625
        )
    );
    history.reset().unwrap();
    assert_eq!(paints(&history, 0.0, FrameHand::Right), rest);
    for (time, combo) in intermediate {
        history
            .notify(time, FrameNotification::Combo(combo))
            .unwrap();
    }
    assert_eq!(paints(&history, 0.25, FrameHand::Right), middle);
}

#[test]
fn selects_independent_parts_from_different_programs_and_preserves_hand_scope() {
    let tiny = format!("0.{}1", "0".repeat(308));
    let source = format!(
        "blade {{
        event pulse = when events.noteCut.count > 0
        let body = box(1mm, 1mm, 1mm).onFrame {{
            self.color(if pulse.count > 0 {{ #FFFFFF }} else {{ #000000 }})
        }}
    }}
    grip {{
        event failed = when events.combo > 0 && events.combo / {tiny} == 0
        let grip = box(1mm, 1mm, 1mm).onFrame {{ self.color(#AA00BB) }}
    }}
    trail {{}}"
    );
    let blade_work = open(source.as_bytes()).unwrap();
    let trail_work = open(
        b"blade { let body = box(1mm, 1mm, 1mm) }
    grip {}
    trail {
        event pulse = when events.combo == 100
        let ribbon = line(z = 1mm, width = 1mm).onFrame {
            self.color(if pulse.count > 0 { #123456 } else { #000000 })
        }
    }",
    )
    .unwrap();
    let mut blade = blade_work
        .frame_program()
        .unwrap()
        .history_for(FramePart::Blade)
        .unwrap();
    let mut trail = trail_work
        .frame_program()
        .unwrap()
        .history_for(FramePart::Trail)
        .unwrap();
    let mut grip = blade_work
        .frame_program()
        .unwrap()
        .history_for(FramePart::Grip)
        .unwrap();
    assert_eq!(
        grip.notify(1.0, FrameNotification::Combo(100)),
        Err(FrameEvaluationError::UnrepresentableNumber)
    );
    for history in [&mut blade, &mut trail] {
        history
            .notify(
                0.5,
                FrameNotification::Cut {
                    hand: FrameHand::Left,
                    kind: FrameEvent::NoteCut,
                },
            )
            .unwrap();
        history.notify(1.0, FrameNotification::Combo(100)).unwrap();
    }
    let mut updates = [FrameUpdate::default(); 1];
    for (history, hand, color) in [
        (&blade, FrameHand::Left, [255; 3]),
        (&blade, FrameHand::Right, [0; 3]),
        (&trail, FrameHand::Right, [0x12, 0x34, 0x56]),
    ] {
        assert_eq!(history.evaluate(1.0, hand, 0.0, &mut updates), Ok(1));
        assert_eq!(updates[0].paint, FramePaint::Solid(color));
    }
}

#[test]
fn rejects_failed_notifications_without_publishing_any_of_the_changes() {
    let tiny = format!("0.{}1", "0".repeat(308));
    let source = format!("blade {{
        event edge = when events.combo > 0
        event safe = when events.combo > 0 && (events.noteCut.count > 0 || events.combo / {tiny} == 0)
        let body = box(1mm, 1mm, 1mm).onFrame {{
            self.color(if edge.count == 1 && safe.count == 1 {{ #FFFFFF }} else {{
                if edge.count == 2 && safe.count == 2 {{ #FF0000 }} else {{ #000000 }}
            }})
        }}
    }} grip {{}} trail {{}}");
    let definition = open(source.as_bytes()).unwrap();
    let mut history = definition.frame_program().unwrap().history().unwrap();
    assert_eq!(
        history.notify(1.0, FrameNotification::Combo(100)),
        Err(FrameEvaluationError::UnrepresentableNumber)
    );
    for hand in [FrameHand::Left, FrameHand::Right] {
        history
            .notify(
                0.0,
                FrameNotification::Cut {
                    hand,
                    kind: FrameEvent::NoteCut,
                },
            )
            .unwrap();
    }
    history.notify(0.5, FrameNotification::Combo(1)).unwrap();
    history.notify(2.0, FrameNotification::Combo(2)).unwrap();
    assert_eq!(
        history.notify(1.0, FrameNotification::FullCombo),
        Err(FrameEvaluationError::InvalidEvents)
    );
    let mut updates = [FrameUpdate::default(); 1];
    assert_eq!(
        history.evaluate(2.0, FrameHand::Right, 0.0, &mut updates),
        Ok(1)
    );
    assert_eq!(updates[0].paint, FramePaint::Solid([255; 3]));
    for (time, combo) in [(2.5, 0), (3.0, 1), (3.5, 2)] {
        history
            .notify(time, FrameNotification::Combo(combo))
            .unwrap();
    }
    assert_eq!(
        history.evaluate(3.5, FrameHand::Right, 0.0, &mut updates),
        Ok(1)
    );
    assert_eq!(updates[0].paint, FramePaint::Solid([255, 0, 0]));
}

#[test]
fn validates_predicate_scope_and_expression_types_even_in_unselected_branches() {
    for (condition, message) in include!("fixtures/invalid_predicates.rs") {
        let source = format!(
            "blade {{ event prior = when true event test = when {condition} let body = box(1mm,1mm,1mm) }} grip {{}} trail {{}}"
        );
        reject(&source, message);
    }
    for source in [
        "event outside = when true blade { let body = box(1mm,1mm,1mm) } grip {} trail {}",
        "blade { event body = when true let body = box(1mm,1mm,1mm) } grip {} trail {}",
        "blade { event one = when false event one = when true let body = box(1mm,1mm,1mm) } grip {} trail {}",
        "blade { let body = box(1mm,1mm,1mm).onFrame { let count = pulse.count } event pulse = when true } grip {} trail {}",
        "blade { let body = box(1mm,1mm,1mm).onFrame { let count = pulse.count } } grip { event pulse = when true } trail {}",
    ] {
        assert!(open(source.as_bytes()).is_err(), "{source}");
    }
}

#[test]
fn short_circuits_logic_and_if_while_including_all_inputs_in_the_mask() {
    let source = body_handler("let safe = !false && (-9 / 2 % 3 == -1.5) && (none != noteCut)
        let amount = if safe || events.noteCut.elapsed / 1s % 2 == 0 {
            if false && events.noteCut.elapsed / 1s % 2 == 0 { saber.speed / (1m / 1s) } else { 0.5 }
        } else { 0 }
        self.color(mix(#000000, #FFFFFF, amount))");
    let definition = open(source.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    let mut updates = [FrameUpdate::default(); 1];
    assert_eq!(program.input_mask(), FRAME_INPUT_SPEED | FRAME_INPUT_EVENTS);
    assert_eq!(program.evaluate(0.0, &mut updates), Ok(1));
    assert_eq!(updates[0].paint, FramePaint::Solid([128; 3]));
}
