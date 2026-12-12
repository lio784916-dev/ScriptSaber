use scriptsaber_core::FrameProgramExt;
use scriptsaber_core::{FrameHistory, SongEventHistory, analysis::analyze, open};
use scriptsaber_model::{
    FRAME_EVENT_COMBO, FRAME_INPUT_EVENTS, FRAME_INPUT_SPEED, FrameContext, FrameEvaluationError,
    FrameEvent, FrameEventState, FrameHand, FrameNotification, FramePaint, FramePart, FrameUpdate,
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
fn aggregates_by_hand_with_shared_priority_order_and_song_seconds() {
    let mut history = SongEventHistory::default();
    assert!(history.record(0.0, Some(FrameHand::Left), FrameEvent::NoteCut));
    assert!(history.record(0.0, Some(FrameHand::Right), FrameEvent::WrongDirection));
    assert!(history.record(0.0, Some(FrameHand::Right), FrameEvent::WrongHand));
    assert!(!history.record(0.0, None, FrameEvent::BombCut));
    history.set_combo(3);
    let left = history.context(0.0, FrameHand::Left, 0.0).unwrap();
    let right = history.context(0.0, FrameHand::Right, 0.0).unwrap();
    assert_eq!(left.events[0], FrameEventState::new(0.0, 1));
    assert_eq!(left.events[1], FrameEventState::default());
    assert_eq!(right.events[1], FrameEventState::new(0.0, 1));
    assert_eq!(right.events[2], FrameEventState::new(0.0, 1));

    let source = body_handler(
        "self.color(match events.latest() {
            noteCut => #110000,
            wrongHand => #220000,
            fullCombo => #330000,
            bombCut => #440000,
            _ => #000000
        })",
    );
    let definition = open(source.as_bytes()).unwrap();
    let program = definition.frame_program().unwrap();
    let color = |context: FrameContext| {
        let mut updates = [FrameUpdate::default()];
        assert_eq!(program.evaluate_with_context(&context, &mut updates), Ok(1));
        updates[0].paint
    };
    assert_eq!(color(left), FramePaint::Solid([0x11, 0, 0]));
    assert_eq!(color(right), FramePaint::Solid([0x22, 0, 0]));

    assert!(history.record(1.0, None, FrameEvent::FullCombo));
    assert!(history.record(1.0, Some(FrameHand::Right), FrameEvent::WrongHand));
    assert!(!history.record(0.5, Some(FrameHand::Right), FrameEvent::BombCut));
    let at = |time, hand| history.context(time, hand, 0.0).unwrap();
    assert_eq!(
        color(at(1.0, FrameHand::Left)),
        FramePaint::Solid([0x33, 0, 0])
    );
    let right = at(1.25, FrameHand::Right);
    assert_eq!(right.combo, 3);
    assert_eq!(right.events[2], FrameEventState::new(0.25, 2));
    assert_eq!(right.events[4], FrameEventState::new(0.25, 1));
    assert_eq!(color(right), FramePaint::Solid([0x33, 0, 0]));

    let mut almost_same_time = SongEventHistory::default();
    assert!(almost_same_time.record(0.0, None, FrameEvent::FullCombo));
    assert!(almost_same_time.record(1e-20, Some(FrameHand::Right), FrameEvent::BombCut));
    assert_eq!(
        color(
            almost_same_time
                .context(10.0, FrameHand::Right, 0.0)
                .unwrap()
        ),
        FramePaint::Solid([0x44, 0, 0])
    );
}

#[test]
fn uses_typed_lazy_match_and_preserves_absence_through_division_and_gradient() {
    let source = r#"
        blade { let body = box(1mm, 1mm, 1mm).onFrame {
            let latest = events.latest()
            let amount = match latest {
                noteCut => events.noteCut.count / 4,
                none => events.noteCut.elapsed / 250ms,
                _ => events.combo / 10,
            }
            let shade = match latest {
                noteCut => #400000,
                _ => #000000,
            }
            self.color(mix(shade, #FFFFFF, amount))
        } }
        grip {}
        trail { let ribbon = plane(bottom = 0mm, top = 5mm).onFrame {
            let amount = match events.latest() {
                noteCut => events.noteCut.count / 4,
                none => events.noteCut.elapsed / 250ms,
                _ => events.combo / 10,
            }
            self.color(gradient(0 #FF0000, amount #0000FF))
        } }
    "#;
    let analysis = analyze(source);
    assert!(
        analysis.diagnostics().is_empty(),
        "{:?}",
        analysis.diagnostics()
    );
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
    for (text, expected) in [
        ("match none { none => 1 }", "requires all event kinds"),
        ("match 0 { _ => 1 }", "requires an event kind"),
        ("match none { noteCut => 1, _ => 1s }", "arms must return"),
        (
            "match none { none => 1, none => 0, _ => 1 }",
            "duplicate match pattern",
        ),
        (
            "match none { _ => 1, none => 0 }",
            "unreachable match pattern",
        ),
        ("events.none.elapsed", "unknown event kind"),
    ] {
        let source = body_handler(&format!("let a = {text}"));
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(expected), "{error}");
        assert!(!analyze(&source).diagnostics().is_empty(), "{source}");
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

    for (time, combo) in [(0.0, 99), (0.125, 100), (0.25, 101)] {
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
    for (time, combo) in [(0.0, 99), (0.125, 100), (0.25, 101)] {
        history
            .notify(time, FrameNotification::Combo(combo))
            .unwrap();
    }
    assert_eq!(paints(&history, 0.25, FrameHand::Right), middle);
}

#[test]
fn selects_independent_parts_from_different_programs_and_preserves_hand_scope() {
    let blade_work = open(
        b"blade {
        event pulse = when events.noteCut.count > 0
        let body = box(1mm, 1mm, 1mm).onFrame {
            self.color(if pulse.count > 0 { #FFFFFF } else { #000000 })
        }
    }
    grip {
        event failed = when events.combo > 0 && events.bombCut.elapsed / 1s % 2 == 0
        let grip = box(1mm, 1mm, 1mm).onFrame { self.color(#AA00BB) }
    }
    trail {}",
    )
    .unwrap();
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
    assert_eq!(
        blade.evaluate(1.0, FrameHand::Left, 0.0, &mut updates),
        Ok(1)
    );
    assert_eq!(updates[0].paint, FramePaint::Solid([255; 3]));
    assert_eq!(
        blade.evaluate(1.0, FrameHand::Right, 0.0, &mut updates),
        Ok(1)
    );
    assert_eq!(updates[0].paint, FramePaint::Solid([0; 3]));
    assert_eq!(
        trail.evaluate(1.0, FrameHand::Right, 0.0, &mut updates),
        Ok(1)
    );
    assert_eq!(updates[0].paint, FramePaint::Solid([0x12, 0x34, 0x56]));
}

#[test]
fn rejects_failed_notifications_without_publishing_any_of_the_changes() {
    let definition = open(
        b"blade {
        event edge = when events.combo > 0
        event safe = when events.combo == 0 || events.noteCut.elapsed / 1s % 2 == 0
        let body = box(1mm, 1mm, 1mm).onFrame {
            self.color(if edge.count == 1 && safe.count == 1 { #FFFFFF } else { #000000 })
        }
    } grip {} trail {}",
    )
    .unwrap();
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
}

#[test]
fn validates_predicate_scope_and_expression_types_even_in_unselected_branches() {
    for (condition, message) in [
        ("events.combo", "boolean"),
        ("saber.speed > 1m / 1s", "cannot read"),
        ("future.count > 0", "unknown frame"),
        ("prior.count > 0", "cannot read part events"),
        ("true && 0", "cannot combine"),
        ("events.combo % 0 == 0", "positive constant divisor"),
        (
            "events.combo % events.combo == 0",
            "positive constant divisor",
        ),
        ("1s % 1 == 0", "cannot combine"),
        ("0 < events.combo < 100", "cannot be chained"),
        ("true == events.combo > 0", "cannot be chained"),
        ("if false { 1s } else { 1m } == 0", "if branches"),
        ("if true { true } else { 1 > 2s }", "cannot combine"),
    ] {
        let source = format!(
            "blade {{ event prior = when true event test = when {condition} let body = box(1mm,1mm,1mm) }} grip {{}} trail {{}}"
        );
        let error = open(source.as_bytes()).unwrap_err();
        assert!(error.message.contains(message), "{condition}: {error}");
        assert!(!analyze(&source).diagnostics().is_empty(), "{source}");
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
