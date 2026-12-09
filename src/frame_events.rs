//! Song-relative inputs for event predicates and object handlers.

use std::sync::Arc;

use crate::{FrameEvaluationError, FrameProgram, FrameUpdate, MeshKind, frame::MAX_FRAME_STEPS};

/// The three independently selectable parts of a saber.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FramePart {
    Blade,
    Grip,
    Trail,
}

impl FramePart {
    pub(crate) fn from_code(code: u8) -> Option<Self> {
        [Self::Blade, Self::Grip, Self::Trail]
            .get(usize::from(code))
            .copied()
    }
}

impl From<MeshKind> for FramePart {
    fn from(kind: MeshKind) -> Self {
        match kind {
            MeshKind::Blade => Self::Blade,
            MeshKind::Grip => Self::Grip,
        }
    }
}

/// A recorded event or the result of a latest-event query before any event.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameEvent {
    #[default]
    None = 0,
    NoteCut = 1,
    WrongDirection = 2,
    WrongHand = 3,
    BombCut = 4,
    FullCombo = 5,
}

impl FrameEvent {
    pub(crate) const ALL_PATTERNS: u8 = (1 << (Self::KINDS.len() + 1)) - 1;

    pub const KINDS: [Self; 5] = [
        Self::NoteCut,
        Self::WrongDirection,
        Self::WrongHand,
        Self::BombCut,
        Self::FullCombo,
    ];

    pub(crate) fn kind_mask(self) -> u32 {
        if self == Self::None {
            0
        } else {
            1 << (self as u32 - 1)
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Self::None),
            "noteCut" => Some(Self::NoteCut),
            "wrongDirection" => Some(Self::WrongDirection),
            "wrongHand" => Some(Self::WrongHand),
            "bombCut" => Some(Self::BombCut),
            "fullCombo" => Some(Self::FullCombo),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::NoteCut => "noteCut",
            Self::WrongDirection => "wrongDirection",
            Self::WrongHand => "wrongHand",
            Self::BombCut => "bombCut",
            Self::FullCombo => "fullCombo",
        }
    }

    pub(crate) fn from_code(code: u32) -> Option<Self> {
        if code == 0 {
            return Some(Self::None);
        }
        Self::KINDS.get(usize::try_from(code - 1).ok()?).copied()
    }
}

/// Time since the last event and the total number of such events in the song.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameEventState {
    pub elapsed: f64,
    pub count: u32,
    reserved: u32,
}

impl FrameEventState {
    pub const fn new(elapsed: f64, count: u32) -> Self {
        Self {
            elapsed,
            count,
            reserved: 0,
        }
    }
}

impl Default for FrameEventState {
    fn default() -> Self {
        Self::new(f64::INFINITY, 0)
    }
}

/// An immutable view of the current hand's history and the song's shared events.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameContext {
    pub speed_mps: f32,
    latest: u32,
    pub combo: u32,
    reserved: u32,
    pub events: [FrameEventState; 5],
}

impl FrameContext {
    pub fn new(
        speed_mps: f32,
        combo: u32,
        latest: FrameEvent,
        events: [FrameEventState; 5],
    ) -> Self {
        Self {
            speed_mps,
            latest: latest as u32,
            combo,
            reserved: 0,
            events,
        }
    }

    pub fn with_speed(speed_mps: f32) -> Self {
        Self::new(
            speed_mps,
            0,
            FrameEvent::None,
            [FrameEventState::default(); 5],
        )
    }

    pub(crate) fn latest(&self) -> Option<FrameEvent> {
        FrameEvent::from_code(self.latest)
    }

    pub(crate) fn state(&self, kind: FrameEvent) -> Option<FrameEventState> {
        self.events.get((kind as usize).checked_sub(1)?).copied()
    }

    pub(crate) fn valid_events(&self) -> bool {
        if self.reserved != 0
            || !self.events.iter().all(|state| {
                state.reserved == 0
                    && if state.count == 0 {
                        state.elapsed == f64::INFINITY
                    } else {
                        state.elapsed.is_finite() && state.elapsed >= 0.0
                    }
            })
        {
            return false;
        }
        match self.latest() {
            Some(FrameEvent::None) => self.events.iter().all(|state| state.count == 0),
            Some(kind) => {
                let latest = self.events[kind as usize - 1];
                latest.count != 0
                    && self
                        .events
                        .iter()
                        .all(|state| state.elapsed >= latest.elapsed)
            }
            None => false,
        }
    }
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<FrameEventState>() == 16);
    assert!(offset_of!(FrameEventState, count) == 8);
    assert!(offset_of!(FrameEventState, reserved) == 12);
    assert!(size_of::<FrameContext>() == 96);
    assert!(offset_of!(FrameContext, latest) == 4);
    assert!(offset_of!(FrameContext, combo) == 8);
    assert!(offset_of!(FrameContext, reserved) == 12);
    assert!(offset_of!(FrameContext, events) == 16);
};

/// The hand that made contact with a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameHand {
    Left,
    Right,
}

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
    hand: [[LastEvent; 4]; 2],
    latest_hand: [[FrameEvent; 4]; 2],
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
            (
                Some(hand),
                FrameEvent::NoteCut
                | FrameEvent::WrongDirection
                | FrameEvent::WrongHand
                | FrameEvent::BombCut,
            ) => {
                let hand = hand as usize;
                self.hand[hand][kind as usize - 1].record(time_s);
                let order = &mut self.latest_hand[hand];
                let index = order.iter().position(|v| *v == kind).unwrap_or(3);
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
                } else if i == 4 {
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

/// A game notification to apply at its song-relative timestamp.
///
/// Submit each notification in arrival order, including notices with equal timestamps.
/// Combo and full combo are song-wide. Cut events belong to the hand that made the cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameNotification {
    Combo(u32),
    FullCombo,
    Cut { hand: FrameHand, kind: FrameEvent },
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
/// history borrows the program whose declarations and handlers it evaluates.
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

impl FrameProgram {
    /// Starts a song at time zero. Initially true predicates have zero fires.
    pub fn history(&self) -> Result<FrameHistory<'_>, FrameEvaluationError> {
        self.start_history(None)
    }

    /// Starts a history for only the selected part of this definition.
    /// Useful when the displayed parts come from different definitions.
    pub fn history_for(&self, part: FramePart) -> Result<FrameHistory<'_>, FrameEvaluationError> {
        self.start_history(Some(part))
    }

    fn start_history(
        &self,
        selected: Option<FramePart>,
    ) -> Result<FrameHistory<'_>, FrameEvaluationError> {
        FrameHistory::start(
            HistoryProgram::Borrowed(self),
            selected,
            SongEventHistory::default(),
            SongEventHistory::ALL_EVENTS,
        )
    }

    /// Initializes a newly selected part against the current song with zero part fires.
    pub fn shared_history_for(
        self: Arc<Self>,
        part: FramePart,
        song: SongEventHistory,
        mask: u32,
    ) -> Result<FrameHistory<'static>, FrameEvaluationError> {
        FrameHistory::start(HistoryProgram::Shared(self), Some(part), song, mask)
    }
}

impl<'a> FrameHistory<'a> {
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
            self.program.program().predicates(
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
            self.program
                .program()
                .predicates(&context, &mut truth, self.selected)?;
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
        self.program
            .program()
            .evaluate_with_history(&context, &states, self.selected, updates)
    }
}
