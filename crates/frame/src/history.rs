//! Song-relative inputs for event predicates and object handlers.

use std::sync::Arc;

use scriptsaber_model::{
    FrameContext, FrameEvaluationError, FrameEvent, FrameEventState, FrameHand, FrameNotification,
    FramePart, FrameProgram, FrameUpdate, MAX_FRAME_STEPS,
};

use crate::evaluate::{evaluate_with_history, predicates};

#[derive(Clone, Copy, Debug, Default)]
struct LastEvent {
    time_s: f64,
    count: u32,
}

impl LastEvent {
    fn at(self, time_s: f64) -> FrameEventState {
        if self.count == 0 {
            FrameEventState::default()
        } else {
            FrameEventState::new(time_s - self.time_s, self.count)
        }
    }

    fn record(&mut self, time_s: f64) {
        self.time_s = time_s;
        self.count = self.count.saturating_add(1);
    }
}

/// Accumulates events from an ordered song timeline, with one shared combo.
#[derive(Clone, Copy, Debug, Default)]
pub struct SongEventHistory {
    hand: [[LastEvent; FrameEvent::HAND_COUNT]; 2],
    latest_hand: [[FrameEvent; FrameEvent::HAND_COUNT]; 2],
    full_combo: LastEvent,
    combo: u32,
    last_time_s: f64,
}

impl SongEventHistory {
    /// Records an event. Invalid, out-of-order, or mis-scoped events leave the history unchanged.
    pub fn record(&mut self, time_s: f64, hand: Option<FrameHand>, kind: FrameEvent) -> bool {
        if !time_s.is_finite() || time_s < self.last_time_s {
            return false;
        }
        match (hand, kind) {
            (None, FrameEvent::FullCombo) => self.full_combo.record(time_s),
            (Some(hand), kind) if kind != FrameEvent::None && kind != FrameEvent::FullCombo => {
                let hand = hand as usize;
                self.hand[hand][kind as usize - 1].record(time_s);
                let order = &mut self.latest_hand[hand];
                let index = order
                    .iter()
                    .position(|v| *v == kind)
                    .unwrap_or(order.len() - 1);
                order[..=index].rotate_right(1);
                order[0] = kind;
            }
            _ => return false,
        }
        self.last_time_s = time_s;
        true
    }

    pub fn set_combo(&mut self, combo: u32) {
        self.combo = combo;
    }

    /// Snapshots one hand at or after the most recent recorded time.
    pub fn context(&self, time_s: f64, hand: FrameHand, speed_mps: f32) -> Option<FrameContext> {
        self.context_masked(time_s, hand, speed_mps, Self::ALL_EVENTS)
    }

    pub const ALL_EVENTS: u32 = (1 << FrameEvent::KINDS.len()) - 1;

    pub fn time(&self) -> f64 {
        self.last_time_s
    }

    /// Snapshots an event stream with the specified event kinds enabled.
    pub fn context_masked(
        &self,
        time_s: f64,
        hand: FrameHand,
        speed_mps: f32,
        mask: u32,
    ) -> Option<FrameContext> {
        if !time_s.is_finite() || time_s < self.last_time_s {
            return None;
        }
        let index = hand as usize;
        let hand_kind = self.latest_hand[index]
            .iter()
            .copied()
            .find(|kind| *kind != FrameEvent::None && event_enabled(mask, *kind))
            .unwrap_or_default();
        let latest = if event_enabled(mask, FrameEvent::FullCombo)
            && self.full_combo.count != 0
            && (hand_kind == FrameEvent::None
                || self.full_combo.time_s >= self.hand[index][hand_kind as usize - 1].time_s)
        {
            FrameEvent::FullCombo
        } else {
            hand_kind
        };
        let hand_events = &self.hand[index];
        Some(FrameContext::new(
            speed_mps,
            self.combo,
            latest,
            std::array::from_fn(|i| {
                if mask & (1 << i) == 0 {
                    FrameEventState::default()
                } else if FrameEvent::KINDS[i] == FrameEvent::FullCombo {
                    self.full_combo.at(time_s)
                } else {
                    hand_events[i].at(time_s)
                }
            }),
        ))
    }

    /// Records enabled events and the real combo. Disabled events still advance the clock.
    pub fn notify(&mut self, time_s: f64, notification: FrameNotification, mask: u32) -> bool {
        if !time_s.is_finite() || time_s < self.last_time_s || mask & !Self::ALL_EVENTS != 0 {
            return false;
        }
        match notification {
            FrameNotification::Combo(combo) => self.set_combo(combo),
            FrameNotification::FullCombo if event_enabled(mask, FrameEvent::FullCombo) => {
                return self.record(time_s, None, FrameEvent::FullCombo);
            }
            FrameNotification::Cut {
                kind: FrameEvent::None | FrameEvent::FullCombo,
                ..
            } => return false,
            FrameNotification::Cut { hand, kind } if event_enabled(mask, kind) => {
                return self.record(time_s, Some(hand), kind);
            }
            _ => {}
        }
        self.last_time_s = time_s;
        true
    }
}

fn event_enabled(mask: u32, kind: FrameEvent) -> bool {
    mask & kind.kind_mask() != 0
}

#[derive(Clone, Copy)]
struct HandHistory {
    truth: [bool; MAX_FRAME_STEPS],
    events: [LastEvent; MAX_FRAME_STEPS],
}

impl Default for HandHistory {
    fn default() -> Self {
        Self {
            truth: [false; MAX_FRAME_STEPS],
            events: [LastEvent::default(); MAX_FRAME_STEPS],
        }
    }
}

/// Song-relative history for both hands and all parts of one compiled definition.
///
/// Each declaration has its own history even when parts reuse a name. The
/// history borrows its program or shares it through an `Arc`.
#[derive(Clone)]
pub struct FrameHistory<'a> {
    program: HistoryProgram<'a>,
    selected: Option<FramePart>,
    song: SongEventHistory,
    hands: [HandHistory; 2],
    mask: u32,
}

#[derive(Clone)]
enum HistoryProgram<'a> {
    Borrowed(&'a FrameProgram),
    Shared(Arc<FrameProgram>),
}

impl HistoryProgram<'_> {
    fn program(&self) -> &FrameProgram {
        match self {
            Self::Borrowed(program) => program,
            Self::Shared(program) => program,
        }
    }
}

pub(crate) fn frame_history(
    program: &FrameProgram,
    selected: Option<FramePart>,
) -> Result<FrameHistory<'_>, FrameEvaluationError> {
    FrameHistory::start(
        HistoryProgram::Borrowed(program),
        selected,
        SongEventHistory::default(),
        SongEventHistory::ALL_EVENTS,
    )
}

pub(crate) fn shared_frame_history(
    program: Arc<FrameProgram>,
    part: FramePart,
    song: SongEventHistory,
    mask: u32,
) -> Result<FrameHistory<'static>, FrameEvaluationError> {
    FrameHistory::start(HistoryProgram::Shared(program), Some(part), song, mask)
}

impl<'a> FrameHistory<'a> {
    /// Cumulative firings since reset. Sample differences between consecutive frames.
    pub fn burst_firings(
        &self,
        hand: FrameHand,
        on: scriptsaber_model::ParticleEvent,
    ) -> Option<u32> {
        use scriptsaber_model::ParticleEvent;
        if self
            .selected
            .is_some_and(|part| part != FramePart::Particles)
        {
            return None;
        }
        match on {
            ParticleEvent::BuiltIn(kind) => Some(
                self.song
                    .context_masked(self.song.time(), hand, 0., self.mask)?
                    .state(kind)?
                    .count,
            ),
            ParticleEvent::Author(index) => {
                Some(self.hands[hand as usize].events.get(index as usize)?.count)
            }
        }
    }

    fn start(
        program: HistoryProgram<'a>,
        selected: Option<FramePart>,
        song: SongEventHistory,
        mask: u32,
    ) -> Result<Self, FrameEvaluationError> {
        let mut history = Self {
            program,
            selected,
            song,
            hands: [HandHistory::default(); 2],
            mask,
        };
        history.set_event_mask(mask)?;
        Ok(history)
    }

    /// Restores the song-start state. For a seek, replay notifications from
    /// the start through the requested time.
    pub fn reset(&mut self) -> Result<(), FrameEvaluationError> {
        *self = Self::start(
            self.program.clone(),
            self.selected,
            SongEventHistory::default(),
            self.mask,
        )?;
        Ok(())
    }

    /// Re-baselines predicate truth without changing the recorded fires.
    pub fn set_event_mask(&mut self, mask: u32) -> Result<(), FrameEvaluationError> {
        if mask & !SongEventHistory::ALL_EVENTS != 0 {
            return Err(FrameEvaluationError::InvalidEvents);
        }
        let mut hands = self.hands;
        for hand in [FrameHand::Left, FrameHand::Right] {
            let context = self
                .song
                .context_masked(self.song.time(), hand, 0.0, mask)
                .expect("valid song time");
            predicates(
                self.program.program(),
                &context,
                &mut hands[hand as usize].truth,
                self.selected,
            )?;
        }
        self.hands = hands;
        self.mask = mask;
        Ok(())
    }

    /// Records one notification and any false-to-true transitions it causes.
    /// Invalid input or a predicate evaluation failure leaves all state unchanged.
    pub fn notify(
        &mut self,
        time_s: f64,
        notification: FrameNotification,
    ) -> Result<(), FrameEvaluationError> {
        let mut song = self.song;
        if !song.notify(time_s, notification, self.mask) {
            return Err(FrameEvaluationError::InvalidEvents);
        }
        let mut hands = self.hands;
        let affected = match notification {
            FrameNotification::Combo(_) => &[FrameHand::Left, FrameHand::Right][..],
            FrameNotification::FullCombo if event_enabled(self.mask, FrameEvent::FullCombo) => {
                &[FrameHand::Left, FrameHand::Right]
            }
            FrameNotification::Cut {
                hand: FrameHand::Left,
                kind,
            } if event_enabled(self.mask, kind) => &[FrameHand::Left],
            FrameNotification::Cut {
                hand: FrameHand::Right,
                kind,
            } if event_enabled(self.mask, kind) => &[FrameHand::Right],
            _ => &[],
        };
        for &hand in affected {
            let context = song
                .context_masked(time_s, hand, 0.0, self.mask)
                .expect("validated notification time");
            let state = &mut hands[hand as usize];
            let mut truth = [false; MAX_FRAME_STEPS];
            predicates(self.program.program(), &context, &mut truth, self.selected)?;
            for ((was_true, &is_true), event) in
                state.truth.iter_mut().zip(&truth).zip(&mut state.events)
            {
                if !*was_true && is_true {
                    event.record(time_s);
                }
                *was_true = is_true;
            }
        }
        self.song = song;
        self.hands = hands;
        Ok(())
    }

    /// Reads both built-in and part histories without recording any events.
    /// The song time must be at or after the last notification.
    pub fn evaluate(
        &self,
        time_s: f64,
        hand: FrameHand,
        speed_mps: f32,
        updates: &mut [FrameUpdate],
    ) -> Result<usize, FrameEvaluationError> {
        let context = self
            .song
            .context_masked(time_s, hand, speed_mps, self.mask)
            .ok_or(FrameEvaluationError::InvalidEvents)?;
        let states = self.hands[hand as usize]
            .events
            .map(|event| event.at(time_s));
        evaluate_with_history(
            self.program.program(),
            &context,
            &states,
            self.selected,
            updates,
        )
    }
}
