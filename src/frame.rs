use std::{error::Error, fmt};

use crate::{BladeColor, GradientStop, MAX_GRADIENT_STOPS, MAX_MESHES, MAX_TRAILS};

const PROGRAM_HEADER: [u8; 4] = *b"SSF\x03";
pub(crate) const MAX_FRAME_STEPS: usize = 128;
pub(crate) const MAX_FRAME_DEPTH: usize = 16;
const MAX_RGB: u32 = 0x00FF_FFFF;
const PLAYER_COLOR: u32 = 0x0100_0000;

const SPEED: u8 = 0;
const DIVIDE: u8 = 1;
const CLAMP: u8 = 2;
const COLOR: u8 = 3;
const GRADIENT: u8 = 4;
const CONSTANT: u8 = 0;
const REGISTER: u8 = 1;
const MESH: u8 = 0;
const TRAIL: u8 = 1;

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
    pub(crate) fn new(stops: &[GradientStop]) -> Option<Self> {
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

#[derive(Clone, Copy)]
pub(crate) enum Target {
    Mesh(u8),
    Trail(u8),
}

#[derive(Clone, Copy)]
pub(crate) struct GradientStopOperand {
    pub position: Operand,
    pub color: BladeColor,
}

#[derive(Clone, Copy)]
pub(crate) enum Operand {
    Constant(f64),
    Register(u8),
}

pub(crate) enum Instruction {
    Speed,
    Divide {
        value: u8,
        divisor: f64,
    },
    Clamp {
        value: u8,
        min: f64,
        max: f64,
    },
    Color {
        target: Target,
        from: u32,
        to: u32,
        amount: Operand,
    },
    Gradient {
        target: Target,
        stops: [GradientStopOperand; MAX_GRADIENT_STOPS],
        count: u8,
    },
}

/// The reusable color updates defined by an `on frame` block.
#[derive(PartialEq)]
pub struct FrameProgram {
    bytes: Vec<u8>,
    update_count: usize,
}

impl FrameProgram {
    /// Returns the number of color updates on each successful evaluation.
    ///
    /// Allocate that many entries once and reuse the buffer for future frames.
    pub fn update_count(&self) -> usize {
        self.update_count
    }

    /// Evaluates the program for one hand at a speed in meters per second.
    ///
    /// Call this separately for each hand. The program keeps no state between
    /// evaluations. On success, returns the number of entries written to
    /// `updates` in source order, including repeated writes to the same mesh.
    /// Any entries past the returned count are left untouched.
    ///
    /// # Errors
    ///
    /// Returns an error for a negative or non-finite speed or an
    /// unrepresentable arithmetic result. If evaluation succeeds but the
    /// slice is shorter than [`Self::update_count`], returns
    /// [`FrameEvaluationError::BufferTooSmall`]. Errors leave all entries
    /// in `updates` untouched.
    pub fn evaluate(
        &self,
        speed_mps: f32,
        updates: &mut [FrameUpdate],
    ) -> Result<usize, FrameEvaluationError> {
        if !valid_speed(speed_mps) {
            return Err(FrameEvaluationError::InvalidSpeed);
        }
        let mut scratch = [FrameUpdate::default(); MAX_FRAME_STEPS];
        let count = evaluate_program(&self.bytes, speed_mps, &mut scratch)
            .ok_or(FrameEvaluationError::UnrepresentableNumber)?;
        let output = updates
            .get_mut(..count)
            .ok_or(FrameEvaluationError::BufferTooSmall { required: count })?;
        output.copy_from_slice(&scratch[..count]);
        Ok(count)
    }

    pub(crate) fn compile(
        mesh_count: usize,
        trail_count: usize,
        instructions: &[Instruction],
    ) -> Self {
        let update_count = instructions
            .iter()
            .filter(|op| matches!(op, Instruction::Color { .. } | Instruction::Gradient { .. }))
            .count();
        let mut bytes = PROGRAM_HEADER.to_vec();
        bytes.extend([
            mesh_count as u8,
            trail_count as u8,
            instructions.len() as u8,
            update_count as u8,
        ]);
        for instruction in instructions {
            match *instruction {
                Instruction::Speed => bytes.push(SPEED),
                Instruction::Divide { value, divisor } => {
                    bytes.extend([DIVIDE, value]);
                    bytes.extend(divisor.to_le_bytes());
                }
                Instruction::Clamp { value, min, max } => {
                    bytes.extend([CLAMP, value]);
                    bytes.extend(min.to_le_bytes());
                    bytes.extend(max.to_le_bytes());
                }
                Instruction::Color {
                    target,
                    from,
                    to,
                    amount,
                } => {
                    let (kind, index) = match target {
                        Target::Mesh(index) => (MESH, index),
                        Target::Trail(index) => (TRAIL, index),
                    };
                    bytes.extend([COLOR, kind, index]);
                    bytes.extend(from.to_le_bytes());
                    bytes.extend(to.to_le_bytes());
                    match amount {
                        Operand::Constant(value) => {
                            bytes.push(CONSTANT);
                            bytes.extend(value.to_le_bytes());
                        }
                        Operand::Register(index) => bytes.extend([REGISTER, index]),
                    }
                }
                Instruction::Gradient {
                    target,
                    stops,
                    count,
                } => {
                    let (kind, index) = match target {
                        Target::Mesh(index) => (MESH, index),
                        Target::Trail(index) => (TRAIL, index),
                    };
                    bytes.extend([GRADIENT, kind, index, count]);
                    for stop in &stops[..usize::from(count)] {
                        match stop.position {
                            Operand::Constant(value) => {
                                bytes.push(CONSTANT);
                                bytes.extend(value.to_le_bytes());
                            }
                            Operand::Register(index) => bytes.extend([REGISTER, index]),
                        }
                        bytes.extend(color_code(stop.color).to_le_bytes());
                    }
                }
            }
        }
        Self {
            bytes,
            update_count,
        }
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn decode(bytes: &[u8], mesh_count: usize, trail_count: usize) -> Option<Self> {
        let (&[program_mesh_count, program_trail_count, _, _], _) = read_header(bytes)?;
        if usize::from(program_mesh_count) != mesh_count
            || usize::from(program_trail_count) != trail_count
        {
            return None;
        }
        let mut scratch = [FrameUpdate::default(); MAX_FRAME_STEPS];
        let update_count = evaluate_program(bytes, 0.0, &mut scratch)?;
        Some(Self {
            bytes: bytes.to_vec(),
            update_count,
        })
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl fmt::Debug for FrameProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameProgram")
            .field("update_count", &self.update_count)
            .finish_non_exhaustive()
    }
}

/// A failed evaluation of an [`on frame` program](FrameProgram).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameEvaluationError {
    /// The speed is negative or non-finite.
    InvalidSpeed,
    /// A numeric operation overflowed or rounded a nonzero result to zero.
    UnrepresentableNumber,
    /// The output slice has fewer entries than the program writes.
    BufferTooSmall {
        /// Number of entries needed.
        required: usize,
    },
}

impl fmt::Display for FrameEvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpeed => f.write_str("frame speed must be finite and nonnegative"),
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

pub(crate) fn valid_speed(speed: f32) -> bool {
    speed.is_finite() && speed >= 0.0
}

pub(crate) fn evaluate_program(
    bytes: &[u8],
    speed: f32,
    output: &mut [FrameUpdate; MAX_FRAME_STEPS],
) -> Option<usize> {
    let (&[mesh_count, trail_count, steps, max_updates], mut bytes) = read_header(bytes)?;
    let mesh_count = usize::from(mesh_count);
    let trail_count = usize::from(trail_count);
    let steps = usize::from(steps);
    let max_updates = usize::from(max_updates);
    if !(1..=MAX_MESHES).contains(&mesh_count)
        || trail_count > MAX_TRAILS
        || steps > MAX_FRAME_STEPS
        || !(1..=steps).contains(&max_updates)
    {
        return None;
    }

    let mut values = [0.0; MAX_FRAME_STEPS];
    let mut value_count = 0;
    let mut updates = 0;
    for _ in 0..steps {
        let value = match take_byte(&mut bytes)? {
            SPEED => f64::from(speed),
            DIVIDE => {
                let value = register(&mut bytes, &values[..value_count])?;
                let divisor = take_finite(&mut bytes)?;
                if divisor <= 0.0 {
                    return None;
                }
                let quotient = value / divisor;
                if !quotient.is_finite() || (value != 0.0 && quotient == 0.0) {
                    return None;
                }
                quotient
            }
            CLAMP => {
                let value = register(&mut bytes, &values[..value_count])?;
                let min = take_finite(&mut bytes)?;
                let max = take_finite(&mut bytes)?;
                if min > max {
                    return None;
                }
                value.clamp(min, max)
            }
            COLOR => {
                let kind = take_byte(&mut bytes)?;
                let index = take_byte(&mut bytes)?;
                let from = u32::from_le_bytes(take(&mut bytes)?);
                let to = u32::from_le_bytes(take(&mut bytes)?);
                let target = match kind {
                    MESH if usize::from(index) < mesh_count => {
                        FrameTarget::Mesh(usize::from(index))
                    }
                    TRAIL if usize::from(index) < trail_count => {
                        FrameTarget::Trail(usize::from(index))
                    }
                    _ => return None,
                };
                if from > MAX_RGB || to > MAX_RGB || updates == max_updates {
                    return None;
                }
                let amount = match take_byte(&mut bytes)? {
                    CONSTANT => take_finite(&mut bytes)?,
                    REGISTER => register(&mut bytes, &values[..value_count])?,
                    _ => return None,
                };
                output[updates] = FrameUpdate {
                    target,
                    paint: FramePaint::Solid(mix(from, to, amount)),
                };
                updates += 1;
                continue;
            }
            GRADIENT => {
                let kind = take_byte(&mut bytes)?;
                let index = take_byte(&mut bytes)?;
                let count = take_byte(&mut bytes)?;
                if !(2..=MAX_GRADIENT_STOPS as u8).contains(&count) || updates == max_updates {
                    return None;
                }
                let target = match kind {
                    MESH if usize::from(index) < mesh_count => {
                        FrameTarget::Mesh(usize::from(index))
                    }
                    TRAIL if usize::from(index) < trail_count => {
                        FrameTarget::Trail(usize::from(index))
                    }
                    _ => return None,
                };
                let mut stops = [GradientStop {
                    position: 0.0,
                    color: BladeColor::FixedSrgb([0, 0, 0]),
                }; MAX_GRADIENT_STOPS];
                let mut previous = 0.0f64;
                for stop in &mut stops[..usize::from(count)] {
                    let position = match take_byte(&mut bytes)? {
                        CONSTANT => take_finite(&mut bytes)?,
                        REGISTER => register(&mut bytes, &values[..value_count])?,
                        _ => return None,
                    };
                    if !position.is_finite() {
                        return None;
                    }
                    let position = position.clamp(0.0, 1.0).max(previous);
                    previous = position;
                    let color = decode_color(u32::from_le_bytes(take(&mut bytes)?))?;
                    stop.position = position as f32;
                    stop.color = color;
                }
                let paint = FrameGradient::new(&stops[..usize::from(count)])?;
                output[updates] = FrameUpdate {
                    target,
                    paint: FramePaint::Gradient(paint),
                };
                updates += 1;
                continue;
            }
            _ => return None,
        };
        values[value_count] = value;
        value_count += 1;
    }
    (updates == max_updates && bytes.is_empty()).then_some(updates)
}

fn color_code(color: BladeColor) -> u32 {
    match color {
        BladeColor::PlayerColor => PLAYER_COLOR,
        BladeColor::FixedSrgb([red, green, blue]) => u32::from_be_bytes([0, red, green, blue]),
    }
}

fn decode_color(code: u32) -> Option<BladeColor> {
    match code {
        PLAYER_COLOR => Some(BladeColor::PlayerColor),
        fixed @ 0..=MAX_RGB => {
            let [_, red, green, blue] = fixed.to_be_bytes();
            Some(BladeColor::FixedSrgb([red, green, blue]))
        }
        _ => None,
    }
}

fn mix(from: u32, to: u32, amount: f64) -> [u8; 3] {
    let amount = amount.clamp(0.0, 1.0);
    let [_, ar, ag, ab] = from.to_be_bytes();
    let [_, br, bg, bb] = to.to_be_bytes();
    let channel = |a: u8, b: u8| {
        let (a, b) = (f64::from(a), f64::from(b));
        (a + (b - a) * amount).round() as u8
    };
    [channel(ar, br), channel(ag, bg), channel(ab, bb)]
}

fn read_header(bytes: &[u8]) -> Option<(&[u8; 4], &[u8])> {
    bytes.strip_prefix(&PROGRAM_HEADER)?.split_first_chunk()
}

fn register(bytes: &mut &[u8], values: &[f64]) -> Option<f64> {
    values.get(usize::from(take_byte(bytes)?)).copied()
}

fn take_finite(bytes: &mut &[u8]) -> Option<f64> {
    let value = f64::from_le_bytes(take(bytes)?);
    value.is_finite().then_some(value)
}

fn take_byte(bytes: &mut &[u8]) -> Option<u8> {
    let [byte] = take(bytes)?;
    Some(byte)
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let (value, remainder) = bytes.split_first_chunk()?;
    *bytes = remainder;
    Some(*value)
}
