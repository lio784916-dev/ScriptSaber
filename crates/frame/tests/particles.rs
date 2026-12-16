use scriptsaber_frame::{FrameProgramExt, validate_bytecode};
use scriptsaber_model::{frame_bytecode::*, *};
#[test]
fn final_rate_and_paint_are_independent_and_validated() {
    for (value, expected) in [(-1f64, 0.), (300., 256.), (1.5, 1.5)] {
        let mut b = PROGRAM_HEADER.to_vec();
        b.extend([0, 0, 5, 4, 0, 1, 0, HANDLER, FramePart::Particles as u8]);
        for (rate, color) in [(42., 0u32), (value, 0x123456)] {
            b.extend([RATE, PARTICLE, 0, NUMBER]);
            b.extend(rate.to_le_bytes());
            b.extend([COLOR, PARTICLE, 0, RGB]);
            b.extend(color.to_le_bytes());
        }
        let (n, mask, start) = validate_bytecode(&b).unwrap();
        let p = FrameProgram::from_validated_bytecode(b.clone(), n, mask, [0; 4], start);
        let mut out = [FrameUpdate::default(); 2];
        assert_eq!(p.evaluate(0., &mut out), Ok(2));
        assert_eq!(out[0].target, FrameTarget::Particle(0));
        assert_eq!(out[0].paint, FramePaint::Rate(expected));
        assert_eq!(out[1].paint, FramePaint::Solid([0x12, 0x34, 0x56]));
        b[PROGRAM_HEADER.len() + 8] = FramePart::Trail as u8;
        assert!(validate_bytecode(&b).is_none());
    }
}
#[test]
fn burst_history_tracks_only_the_notified_hand() {
    let mut b = PROGRAM_HEADER.to_vec();
    b.extend([0, 0, 0, 0, 0, 1, 1]);
    let (n, mask, start) = validate_bytecode(&b).unwrap();
    let p = FrameProgram::from_validated_bytecode(b, n, mask, [0, 0, 0, 1], start);
    let mut h = p.history().unwrap();
    let kind = FrameEvent::NoteCut;
    for t in [1., 1., 2.] {
        h.notify(
            t,
            FrameNotification::Cut {
                hand: FrameHand::Left,
                kind,
            },
        )
        .unwrap()
    }
    let on = ParticleEvent::BuiltIn(kind);
    assert_eq!(h.burst_firings(FrameHand::Left, on), Some(3));
    assert_eq!(h.burst_firings(FrameHand::Right, on), Some(0));
    h.reset().unwrap();
    assert_eq!(h.burst_firings(FrameHand::Left, on), Some(0));
}
