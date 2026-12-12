use std::{error::Error, fmt};

use crate::{BladeColor, GradientStop, MAX_GRADIENT_STOPS, MeshKind};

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

    /// Event inputs referenced by this part's handlers and event conditions.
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
    None = 0,
    NoteCut = 1,
    WrongDirection = 2,
    WrongHand = 3,
    BombCut = 4,
    FullCombo = 5,
}

impl FrameEvent {
    pub const ALL_PATTERNS: u8 = (1 << (Self::KINDS.len() + 1)) - 1;

    pub const KINDS: [Self; 5] = [
        Self::NoteCut,
        Self::WrongDirection,
        Self::WrongHand,
        Self::BombCut,
        Self::FullCombo,
    ];

    pub fn kind_mask(self) -> u32 {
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

    pub fn from_code(code: u32) -> Option<Self> {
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

    pub fn latest(&self) -> Option<FrameEvent> {
        FrameEvent::from_code(self.latest)
    }

    pub fn state(&self, kind: FrameEvent) -> Option<FrameEventState> {
        self.events.get((kind as usize).checked_sub(1)?).copied()
    }

    pub fn valid_events(&self) -> bool {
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
