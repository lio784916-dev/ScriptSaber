use scriptsaber_abi::MAX_GRADIENT_STOPS;
use std::{error::Error, fmt};

use crate::{BladeColor, GradientStop, MeshKind};

/// Input mask bits returned with the extracted program.
pub const FRAME_INPUT_SPEED: u32 = 1;
pub const FRAME_INPUT_EVENTS: u32 = 2;
/// Bit in `FrameProgram::event_kinds` for a reference to `events.combo`.
pub const FRAME_EVENT_COMBO: u32 = 1 << FrameEvent::KINDS.len();
/// The object changed by one frame color update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameTarget {
    /// Zero-based index into [`crate::SaberDefinition::meshes`].
    Mesh(usize),
    /// Zero-based index into [`crate::SaberDefinition::trails`].
    Trail(usize),
}

/// A fixed-capacity gradient payload in a frame update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameGradient {
    stops: [GradientStop; MAX_GRADIENT_STOPS],
    count: usize,
}

impl FrameGradient {
    pub fn new(stops: &[GradientStop]) -> Option<Self> {
        if !(2..=MAX_GRADIENT_STOPS).contains(&stops.len()) {
            return None;
        }
        let mut values = [GradientStop {
            position: 0.0,
            color: BladeColor::FixedSrgb([0, 0, 0]),
        }; MAX_GRADIENT_STOPS];
        values[..stops.len()].copy_from_slice(stops);
        Some(Self {
            stops: values,
            count: stops.len(),
        })
    }

    pub fn stops(&self) -> &[GradientStop] {
        &self.stops[..self.count]
    }
}

/// The color payload of one frame update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FramePaint {
    Solid([u8; 3]),
    Gradient(FrameGradient),
}

impl Default for FramePaint {
    fn default() -> Self {
        Self::Solid([0; 3])
    }
}

/// One ordered color update for a mesh or trail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameUpdate {
    pub target: FrameTarget,
    pub paint: FramePaint,
}

impl Default for FrameUpdate {
    fn default() -> Self {
        Self {
            target: FrameTarget::Mesh(0),
            paint: FramePaint::Solid([0; 3]),
        }
    }
}

/// The reusable event predicates and object color handlers of one definition.
#[derive(Clone, PartialEq)]
pub struct FrameProgram {
    bytes: Vec<u8>,
    update_count: usize,
    input_mask: u32,
    event_kinds: [u32; 3],
    condition_start: usize,
}

impl FrameProgram {
    pub fn update_count(&self) -> usize {
        self.update_count
    }

    pub fn input_mask(&self) -> u32 {
        self.input_mask
    }

    /// Explicit event kinds for this part's controls. A latest-event comparison
    /// against only `none` or a wildcard can yield zero even when events are read.
    /// Use `input_mask() & FRAME_INPUT_EVENTS` to test for event input.
    /// Bit `i` corresponds to `FrameEvent::KINDS[i]`, with `FRAME_EVENT_COMBO`
    /// reserved for `events.combo`.
    pub fn event_kinds(&self, part: FramePart) -> u32 {
        self.event_kinds[part as usize]
    }

    /// 検証済みのバイトコードと集計値からプログラムを組み立てる。
    pub fn from_validated_bytecode(
        bytes: Vec<u8>,
        update_count: usize,
        input_mask: u32,
        event_kinds: [u32; 3],
        condition_start: usize,
    ) -> Self {
        Self {
            bytes,
            update_count,
            input_mask,
            event_kinds,
            condition_start,
        }
    }

    /// ヘッダーと述語を含むバイトコード全体。
    pub fn bytecode(&self) -> &[u8] {
        &self.bytes
    }

    /// 検証済みバイトコードの述語部分。
    pub fn predicate_bytecode(&self) -> &[u8] {
        &self.bytes[self.condition_start..]
    }
}

impl fmt::Debug for FrameProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameProgram")
            .field("update_count", &self.update_count)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameEvaluationError {
    InvalidSpeed,
    InvalidEvents,
    UnrepresentableNumber,
    BufferTooSmall { required: usize },
}

impl fmt::Display for FrameEvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpeed => f.write_str("frame speed must be finite and nonnegative"),
            Self::InvalidEvents => f.write_str("frame event snapshot is invalid"),
            Self::UnrepresentableNumber => {
                f.write_str("frame arithmetic result is unrepresentable")
            }
            Self::BufferTooSmall { required } => {
                write!(f, "frame output requires {required} entries")
            }
        }
    }
}

impl Error for FrameEvaluationError {}

/// The three independently selectable parts of a saber.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FramePart {
    Blade,
    Grip,
    Trail,
}

impl FramePart {
    pub fn from_code(code: u8) -> Option<Self> {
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
    None = scriptsaber_abi::LATEST_NONE,
    NoteCut = scriptsaber_abi::EVENT_NOTE_CUT,
    WrongDirection = scriptsaber_abi::EVENT_WRONG_DIRECTION,
    WrongHand = scriptsaber_abi::EVENT_WRONG_HAND,
    BombCut = scriptsaber_abi::EVENT_BOMB_CUT,
    FullCombo = scriptsaber_abi::EVENT_FULL_COMBO,
}

impl FrameEvent {
    pub const ALL_PATTERNS: u8 = (1 << (Self::KINDS.len() + 1)) - 1;

    pub const KINDS: [Self; scriptsaber_abi::FRAME_EVENT_COUNT] = [
        Self::NoteCut,
        Self::WrongDirection,
        Self::WrongHand,
        Self::BombCut,
        Self::FullCombo,
    ];

    /// ABI order places the shared FullCombo immediately after all hand events.
    pub const HAND_COUNT: usize = Self::FullCombo as usize - 1;

    pub fn kind_mask(self) -> u32 {
        if self == Self::None {
            0
        } else {
            1 << (self as u32 - 1)
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        std::iter::once(Self::None)
            .chain(Self::KINDS)
            .find(|kind| kind.name() == name)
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

    pub fn from_code(code: u32) -> Option<Self> {
        if code == 0 {
            return Some(Self::None);
        }
        Self::KINDS.get(usize::try_from(code - 1).ok()?).copied()
    }
}

const _: () = {
    assert!(FrameEvent::HAND_COUNT + 1 == FrameEvent::KINDS.len());
    let mut i = 0;
    while i < FrameEvent::KINDS.len() {
        assert!(FrameEvent::KINDS[i] as usize == i + 1);
        i += 1;
    }
};

/// Time since the last event and the total number of such events in the song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameEventState {
    pub elapsed: f64,
    pub count: u32,
}

impl FrameEventState {
    pub const fn new(elapsed: f64, count: u32) -> Self {
        Self { elapsed, count }
    }
}

impl Default for FrameEventState {
    fn default() -> Self {
        Self::new(f64::INFINITY, 0)
    }
}

/// An immutable view of the current hand's history and the song's shared events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameContext {
    pub speed_mps: f32,
    latest: u32,
    pub combo: u32,
    pub events: [FrameEventState; scriptsaber_abi::FRAME_EVENT_COUNT],
}

impl FrameContext {
    pub fn new(
        speed_mps: f32,
        combo: u32,
        latest: FrameEvent,
        events: [FrameEventState; scriptsaber_abi::FRAME_EVENT_COUNT],
    ) -> Self {
        Self {
            speed_mps,
            latest: latest as u32,
            combo,
            events,
        }
    }

    pub fn with_speed(speed_mps: f32) -> Self {
        Self::new(
            speed_mps,
            0,
            FrameEvent::None,
            [FrameEventState::default(); scriptsaber_abi::FRAME_EVENT_COUNT],
        )
    }

    pub fn latest(&self) -> Option<FrameEvent> {
        FrameEvent::from_code(self.latest)
    }

    pub fn state(&self, kind: FrameEvent) -> Option<FrameEventState> {
        self.events.get((kind as usize).checked_sub(1)?).copied()
    }

    pub fn valid_events(&self) -> bool {
        if !self.events.iter().all(|state| {
            if state.count == 0 {
                state.elapsed == f64::INFINITY
            } else {
                state.elapsed.is_finite() && state.elapsed >= 0.0
            }
        }) {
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

/// The hand that made contact with a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameHand {
    Left = scriptsaber_abi::HAND_LEFT as isize,
    Right = scriptsaber_abi::HAND_RIGHT as isize,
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
