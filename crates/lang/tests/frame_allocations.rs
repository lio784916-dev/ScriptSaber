use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::Arc,
};

use scriptsaber_frame::{FrameProgramExt, SongEventHistory};
use scriptsaber_lang::open;
use scriptsaber_model::{
    BladeColor, FrameEvaluationError, FrameEvent, FrameHand, FrameNotification, FramePaint,
    FramePart, FrameTarget, FrameUpdate, MAX_FRAME_STEPS,
};

thread_local! {
    // テストハーネスや並行テストの確保を数えず、アロケーターからも初期化できる。
    static ALLOCATIONS: Cell<Option<usize>> = const { Cell::new(None) };
}

struct CountingAllocator;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn record_allocation() {
    let _ = ALLOCATIONS.try_with(|count| {
        if let Some(current) = count.get() {
            count.set(Some(current.saturating_add(1)));
        }
    });
}

// Layout とポインターは契約が同じ System に渡し、観測だけを追加する。
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_allocation();
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
    }
}

fn measure<T>(frame: impl FnOnce() -> T) -> (T, usize) {
    ALLOCATIONS.with(|count| count.set(Some(0)));
    let result = frame();
    let allocations = ALLOCATIONS.with(|count| count.replace(None).unwrap());
    (result, allocations)
}

const LEFT_CUT: FrameNotification = FrameNotification::Cut {
    hand: FrameHand::Left,
    kind: FrameEvent::NoteCut,
};

#[test]
fn pulse_reactor_frame_allocates_nothing() {
    let definition = open(include_bytes!(
        "../../../examples/pulse-reactor.scriptsaber"
    ))
    .unwrap();
    let program = Arc::new(definition.frame_program().unwrap().clone());
    let mut histories = [FramePart::Blade, FramePart::Grip, FramePart::Trail].map(|part| {
        program
            .clone()
            .shared_history_for(
                part,
                SongEventHistory::default(),
                SongEventHistory::ALL_EVENTS,
            )
            .unwrap()
    });
    let mut buffers = [[FrameUpdate::default(); MAX_FRAME_STEPS]; 3];
    let (result, allocations) = measure(|| {
        let mut counts = [0; 3];
        for ((history, updates), count) in histories.iter_mut().zip(&mut buffers).zip(&mut counts) {
            history.notify(1.0, FrameNotification::Combo(100))?;
            history.notify(1.0, LEFT_CUT)?;
            *count = history.evaluate(1.125, FrameHand::Left, 5.5, updates)?;
        }
        Ok::<_, FrameEvaluationError>(counts)
    });

    assert_eq!(allocations, 0);
    assert_eq!(result, Ok([1, 1, 1]));
    assert_eq!(buffers[0][0].paint, FramePaint::Solid([0xFF, 0xF6, 0xB0]));
    assert_eq!(buffers[1][0].paint, FramePaint::Solid([255; 3]));
    let FramePaint::Gradient(gradient) = buffers[2][0].paint else {
        panic!("expected Pulse Reactor trail gradient");
    };
    assert_eq!(buffers[2][0].target, FrameTarget::Trail(0));
    assert_eq!(gradient.stops()[1].position, 0.5);
    assert_eq!(gradient.stops()[1].color, BladeColor::PlayerColor);
}

#[test]
fn event_driven_gradient_and_solid_trail_updates_allocate_nothing() {
    let definition = open(
        b"blade {
            event hit = when events.noteCut.count > 0
            let body = box(1mm, 1mm, 1mm).onFrame {
                self.color(if hit.count > 0 { #123456 } else { #000000 })
            }
        }
        grip {}
        trail {
            event active = when events.combo >= 10
            let ribbon = plane(bottom = 0mm, top = 5mm).onFrame {
                let split = if active.count > 0 { (saber.speed / (8m / 1s)).clamp(0, 1) } else { 0 }
                self.color(gradient(0 #010203, split context.playerColor, 1 #FFFFFF))
            }
            let streak = line(z = 5mm, width = 1mm).onFrame {
                self.color(if active.count > 0 { #ABCDEF } else { #000000 })
            }
        }",
    )
    .unwrap();
    let mut history = definition.frame_program().unwrap().history().unwrap();
    let mut updates = [FrameUpdate::default(); 3];
    let (result, allocations) = measure(|| {
        history.notify(0.25, LEFT_CUT)?;
        history.notify(0.25, FrameNotification::Combo(10))?;
        history.evaluate(0.5, FrameHand::Left, 6.0, &mut updates)
    });

    assert_eq!(allocations, 0);
    assert_eq!(result, Ok(3));
    assert_eq!(updates[0].target, FrameTarget::Mesh(0));
    assert_eq!(updates[0].paint, FramePaint::Solid([0x12, 0x34, 0x56]));
    assert_eq!(updates[1].target, FrameTarget::Trail(0));
    let FramePaint::Gradient(gradient) = updates[1].paint else {
        panic!("expected ribbon gradient");
    };
    assert_eq!(gradient.stops()[1].position, 0.75);
    assert_eq!(gradient.stops()[1].color, BladeColor::PlayerColor);
    assert_eq!(updates[2].target, FrameTarget::Trail(1));
    assert_eq!(updates[2].paint, FramePaint::Solid([0xAB, 0xCD, 0xEF]));
}
