use scriptsaber_frame::{FrameProgramExt, SongEventHistory, validate_bytecode};
use scriptsaber_model::{
    FrameContext, FrameEvaluationError, FrameEvent, FrameEventState, FrameHand, FramePaint,
    FramePart, FrameProgram, FrameTarget, FrameUpdate, frame_bytecode::*,
};

fn checked_program(bytes: Vec<u8>, event_kinds: [u32; 4]) -> FrameProgram {
    let (updates, inputs, predicates) = validate_bytecode(&bytes).expect("valid test bytecode");
    FrameProgram::from_validated_bytecode(bytes, updates, inputs, event_kinds, predicates)
}

fn rgb(bytes: &mut Vec<u8>, color: u32) {
    bytes.push(RGB);
    bytes.extend(color.to_le_bytes());
}

#[test]
fn failed_evaluations_preserve_the_entire_rust_output_buffer() {
    let tiny = 1e-300_f64;
    let huge = 1e308_f64;
    for (first, second, speed) in [(tiny, huge, f32::MAX), (huge, tiny, f32::from_bits(1))] {
        let mut bytes = PROGRAM_HEADER.to_vec();
        bytes.extend([1, 0, 8, 2, 0, 0, 0]);
        bytes.extend([HANDLER, FramePart::Blade as u8, COLOR, MESH, 0]);
        rgb(&mut bytes, 0xAB_CDEF);
        bytes.push(SPEED);
        for (register, divisor) in [8.0, first, second].into_iter().enumerate() {
            bytes.extend([DIVIDE, register as u8]);
            bytes.extend(divisor.to_le_bytes());
        }
        bytes.push(MIX);
        rgb(&mut bytes, 0);
        rgb(&mut bytes, MAX_RGB);
        bytes.extend([REGISTER, 3, COLOR, MESH, 0, REGISTER, 4]);
        let program = checked_program(bytes, [0; 4]);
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
                _ => panic!("expected solid updates"),
            }),
            [[0xAB, 0xCD, 0xEF], [0, 0, 0]]
        );
    }
}

#[test]
fn every_event_round_trips_through_its_abi_slot_and_mask() {
    for (i, kind) in FrameEvent::KINDS.into_iter().enumerate() {
        assert_eq!(FrameEvent::from_name(kind.name()), Some(kind));
        assert_eq!(FrameEvent::from_code(i as u32 + 1), Some(kind));
        assert_eq!(kind.kind_mask(), 1 << i);
        let shared = kind == FrameEvent::FullCombo;
        let mut history = SongEventHistory::default();
        assert!(!history.record(1.0, shared.then_some(FrameHand::Left), kind));
        assert!(history.record(1.0, (!shared).then_some(FrameHand::Left), kind));
        for hand in [FrameHand::Left, FrameHand::Right] {
            for mask in [0, kind.kind_mask()] {
                let context = history.context_masked(1.25, hand, 0.0, mask).unwrap();
                let visible = mask != 0 && (shared || hand == FrameHand::Left);
                let mut expected = [FrameEventState::default(); FrameEvent::KINDS.len()];
                if visible {
                    expected[i] = FrameEventState::new(0.25, 1);
                }
                assert_eq!(context.events, expected);
                assert_eq!(
                    context.latest(),
                    Some(if visible { kind } else { FrameEvent::None })
                );
            }
        }
    }
}

#[test]
fn inconsistent_event_contexts_leave_output_untouched() {
    let mut bytes = PROGRAM_HEADER.to_vec();
    bytes.extend([
        1,
        0,
        2,
        1,
        0,
        0,
        0,
        HANDLER,
        FramePart::Blade as u8,
        COLOR,
        MESH,
        0,
    ]);
    rgb(&mut bytes, 0xAB_CDEF);
    let program = checked_program(bytes, [0; 4]);
    let none = FrameEventState::default();
    let event = FrameEventState::new(1.0, 1);
    let mut states = [none; FrameEvent::KINDS.len()];
    states[0] = event;
    let mut updates = [FrameUpdate::default(); 2];
    assert_eq!(
        program.evaluate_with_context(
            &FrameContext::new(0.0, 0, FrameEvent::NoteCut, states),
            &mut updates
        ),
        Ok(1)
    );
    updates.swap(0, 1);
    let before = updates;
    for (latest, first, second) in [
        (FrameEvent::None, event, none),
        (FrameEvent::NoteCut, none, none),
        (FrameEvent::NoteCut, event, FrameEventState::new(0.5, 1)),
        (FrameEvent::NoteCut, FrameEventState::new(0.0, 0), none),
        (FrameEvent::NoteCut, FrameEventState::new(-0.1, 1), none),
        (FrameEvent::NoteCut, FrameEventState::new(f64::NAN, 1), none),
        (
            FrameEvent::NoteCut,
            FrameEventState::new(f64::INFINITY, 1),
            none,
        ),
    ] {
        states[..2].copy_from_slice(&[first, second]);
        let context = FrameContext::new(0.0, 0, latest, states);
        assert_eq!(
            program.evaluate_with_context(&context, &mut updates),
            Err(FrameEvaluationError::InvalidEvents)
        );
        assert_eq!(updates, before);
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

    let mut bytes = PROGRAM_HEADER.to_vec();
    bytes.extend([1, 0, 4, 1, 0, 0, 0]);
    bytes.extend([
        HANDLER,
        FramePart::Blade as u8,
        LATEST,
        MATCH,
        REGISTER,
        0,
        5,
    ]);
    let mut event_kinds = 0;
    for (kind, color) in [
        (FrameEvent::NoteCut, 0x11_0000),
        (FrameEvent::WrongHand, 0x22_0000),
        (FrameEvent::FullCombo, 0x33_0000),
        (FrameEvent::BombCut, 0x44_0000),
    ] {
        bytes.extend([kind as u8, 0]);
        rgb(&mut bytes, color);
        event_kinds |= kind.kind_mask();
    }
    bytes.extend([WILDCARD, 0]);
    rgb(&mut bytes, 0);
    bytes.extend([COLOR, MESH, 0, REGISTER, 1]);
    let program = checked_program(bytes, [event_kinds, 0, 0, 0]);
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
