use crate::MAX_MESHES;

const PROGRAM_HEADER: [u8; 4] = *b"SSF\x01";
pub(crate) const MAX_FRAME_STEPS: usize = 128;
pub(crate) const MAX_FRAME_DEPTH: usize = 16;
const MAX_RGB: u32 = 0x00FF_FFFF;

const SPEED: u8 = 0;
const DIVIDE: u8 = 1;
const CLAMP: u8 = 2;
const COLOR: u8 = 3;
const CONSTANT: u8 = 0;
const REGISTER: u8 = 1;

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
        mesh: u8,
        from: u32,
        to: u32,
        amount: Operand,
    },
}

#[derive(Debug, PartialEq)]
pub(crate) struct FrameProgram {
    bytes: Vec<u8>,
    max_updates: usize,
}

impl FrameProgram {
    pub fn compile(mesh_count: usize, instructions: &[Instruction]) -> Self {
        let max_updates = instructions
            .iter()
            .filter(|op| matches!(op, Instruction::Color { .. }))
            .count();
        let mut bytes = PROGRAM_HEADER.to_vec();
        bytes.extend([
            mesh_count as u8,
            instructions.len() as u8,
            max_updates as u8,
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
                    mesh,
                    from,
                    to,
                    amount,
                } => {
                    bytes.extend([COLOR, mesh]);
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
            }
        }
        Self { bytes, max_updates }
    }

    pub fn decode(bytes: &[u8], mesh_count: usize) -> Option<Self> {
        let (&[program_mesh_count, _, _], _) = read_header(bytes)?;
        if usize::from(program_mesh_count) != mesh_count {
            return None;
        }
        let mut scratch = [FrameColor::default(); MAX_FRAME_STEPS];
        let max_updates = evaluate(bytes, 0.0, &mut scratch)?;
        Some(Self {
            bytes: bytes.to_vec(),
            max_updates,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn max_updates(&self) -> usize {
        self.max_updates
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameColor {
    pub mesh_index: u32,
    pub color_srgb: u32,
}

pub(crate) fn evaluate(
    bytes: &[u8],
    speed: f32,
    output: &mut [FrameColor; MAX_FRAME_STEPS],
) -> Option<usize> {
    let (&[mesh_count, steps, max_updates], mut bytes) = read_header(bytes)?;
    let mesh_count = usize::from(mesh_count);
    let steps = usize::from(steps);
    let max_updates = usize::from(max_updates);
    if !(1..=MAX_MESHES).contains(&mesh_count)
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
                let mesh = take_byte(&mut bytes)?;
                let from = u32::from_le_bytes(take(&mut bytes)?);
                let to = u32::from_le_bytes(take(&mut bytes)?);
                if usize::from(mesh) >= mesh_count
                    || from > MAX_RGB
                    || to > MAX_RGB
                    || updates == max_updates
                {
                    return None;
                }
                let amount = match take_byte(&mut bytes)? {
                    CONSTANT => take_finite(&mut bytes)?,
                    REGISTER => register(&mut bytes, &values[..value_count])?,
                    _ => return None,
                };
                output[updates] = FrameColor {
                    mesh_index: u32::from(mesh),
                    color_srgb: mix(from, to, amount),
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

fn mix(from: u32, to: u32, amount: f64) -> u32 {
    let amount = amount.clamp(0.0, 1.0);
    let [_, ar, ag, ab] = from.to_be_bytes();
    let [_, br, bg, bb] = to.to_be_bytes();
    let channel = |a: u8, b: u8| {
        let (a, b) = (f64::from(a), f64::from(b));
        (a + (b - a) * amount).round() as u8
    };
    u32::from_be_bytes([0, channel(ar, br), channel(ag, bg), channel(ab, bb)])
}

fn read_header(bytes: &[u8]) -> Option<(&[u8; 3], &[u8])> {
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
