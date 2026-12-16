use scriptsaber_abi::MAX_GRADIENT_STOPS;
use scriptsaber_frame::{ops::FrameValue, validate_bytecode};
use scriptsaber_model::{
    Binary, BladeColor, FrameEvent, FramePart, FrameProgram, frame_bytecode::*,
};

#[derive(Clone, Copy)]
pub(super) enum Target {
    Mesh(u8),
    Trail(u8),
    Particle(u8),
}

#[derive(Clone, Copy)]
pub(super) struct GradientStopOperand {
    pub position: Operand,
    pub color: BladeColor,
}

#[derive(Clone, Copy)]
pub(super) enum Operand {
    Constant(FrameValue),
    Register(u8),
}

pub(super) struct Branch {
    pub instructions: Vec<Instruction>,
    pub value: Operand,
}

pub(super) struct EventCondition {
    pub part: FramePart,
    pub branch: Branch,
}

pub(super) struct MatchArm {
    pub pattern: Option<FrameEvent>,
    pub branch: Branch,
}

pub(super) enum Instruction {
    Handler(FramePart),
    Speed,
    PartElapsed(u8),
    PartCount(u8),
    Remainder {
        value: u8,
        divisor: f64,
    },
    Compare {
        operator: Binary,
        left: Operand,
        right: Operand,
    },
    Not(Operand),
    Select {
        condition: Operand,
        yes: Branch,
        no: Branch,
    },
    EventElapsed(FrameEvent),
    EventCount(FrameEvent),
    Combo,
    Latest,
    Divide {
        value: u8,
        divisor: f64,
    },
    Clamp {
        value: u8,
        min: f64,
        max: f64,
    },
    Mix {
        from: Operand,
        to: Operand,
        amount: Operand,
    },
    Match {
        selector: Operand,
        arms: Vec<MatchArm>,
    },
    Update {
        target: Target,
        paint: Paint,
    },
}

pub(super) enum Paint {
    Color(Operand),
    Rate(Operand),
    Gradient {
        stops: [GradientStopOperand; MAX_GRADIENT_STOPS],
        count: u8,
    },
}

pub(super) fn compile_frame_program(
    mesh_count: usize,
    trail_count: usize,
    particle_count: usize,
    bursts: bool,
    instructions: &[Instruction],
    conditions: &[EventCondition],
    event_kinds: [u32; 4],
) -> Option<FrameProgram> {
    let update_count = instructions
        .iter()
        .filter(|op| matches!(op, Instruction::Update { .. }))
        .count();
    if update_count == 0 && conditions.is_empty() && !bursts {
        return None;
    }
    let mut bytes = PROGRAM_HEADER.to_vec();
    bytes.extend([
        mesh_count as u8,
        trail_count as u8,
        instructions.len() as u8,
        update_count as u8,
        conditions.len() as u8,
        particle_count as u8,
        bursts as u8,
    ]);
    encode_instructions(&mut bytes, instructions);
    for condition in conditions {
        bytes.push(condition.part as u8);
        encode_branch(&mut bytes, &condition.branch);
    }
    Some(checked_program(bytes, event_kinds).expect("checked frame instructions"))
}

fn checked_program(bytes: Vec<u8>, event_kinds: [u32; 4]) -> Option<FrameProgram> {
    let (update_count, input_mask, condition_start) = validate_bytecode(&bytes)?;
    Some(FrameProgram::from_validated_bytecode(
        bytes,
        update_count,
        input_mask,
        event_kinds,
        condition_start,
    ))
}

fn encode_instructions(bytes: &mut Vec<u8>, instructions: &[Instruction]) {
    for instruction in instructions {
        match instruction {
            Instruction::Handler(part) => bytes.extend([HANDLER, *part as u8]),
            Instruction::Speed => bytes.push(SPEED),
            Instruction::PartElapsed(index) => bytes.extend([PART_ELAPSED, *index]),
            Instruction::PartCount(index) => bytes.extend([PART_COUNT, *index]),
            Instruction::Remainder { value, divisor } => {
                bytes.extend([REMAINDER, *value]);
                bytes.extend(divisor.to_le_bytes());
            }
            Instruction::Compare {
                operator,
                left,
                right,
            } => {
                bytes.extend([COMPARE, *operator as u8]);
                encode_operand(bytes, *left);
                encode_operand(bytes, *right);
            }
            Instruction::Not(operand) => {
                bytes.push(NOT);
                encode_operand(bytes, *operand);
            }
            Instruction::Select { condition, yes, no } => {
                bytes.push(SELECT);
                encode_operand(bytes, *condition);
                encode_branch(bytes, yes);
                encode_branch(bytes, no);
            }
            Instruction::EventElapsed(kind) => bytes.extend([EVENT_ELAPSED, *kind as u8]),
            Instruction::EventCount(kind) => bytes.extend([EVENT_COUNT, *kind as u8]),
            Instruction::Combo => bytes.push(COMBO),
            Instruction::Latest => bytes.push(LATEST),
            Instruction::Divide { value, divisor } => {
                bytes.extend([DIVIDE, *value]);
                bytes.extend(divisor.to_le_bytes());
            }
            Instruction::Clamp { value, min, max } => {
                bytes.extend([CLAMP, *value]);
                bytes.extend(min.to_le_bytes());
                bytes.extend(max.to_le_bytes());
            }
            Instruction::Mix { from, to, amount } => {
                bytes.push(MIX);
                for operand in [from, to, amount] {
                    encode_operand(bytes, *operand);
                }
            }
            Instruction::Match { selector, arms } => {
                bytes.push(MATCH);
                encode_operand(bytes, *selector);
                bytes.push(arms.len() as u8);
                for arm in arms {
                    bytes.push(arm.pattern.map_or(WILDCARD, |kind| kind as u8));
                    encode_branch(bytes, &arm.branch);
                }
            }
            Instruction::Update { target, paint } => match paint {
                Paint::Rate(value) => {
                    encode_target(bytes, RATE, *target);
                    encode_operand(bytes, *value);
                }
                Paint::Color(value) => {
                    encode_target(bytes, COLOR, *target);
                    encode_operand(bytes, *value);
                }
                Paint::Gradient { stops, count } => {
                    encode_target(bytes, GRADIENT, *target);
                    bytes.push(*count);
                    for stop in &stops[..usize::from(*count)] {
                        encode_operand(bytes, stop.position);
                        bytes.extend(color_code(stop.color).to_le_bytes());
                    }
                }
            },
        }
    }
}

fn encode_branch(bytes: &mut Vec<u8>, branch: &Branch) {
    bytes.push(branch.instructions.len() as u8);
    encode_instructions(bytes, &branch.instructions);
    encode_operand(bytes, branch.value);
}

fn encode_target(bytes: &mut Vec<u8>, opcode: u8, target: Target) {
    match target {
        Target::Mesh(index) => bytes.extend([opcode, MESH, index]),
        Target::Particle(index) => bytes.extend([opcode, PARTICLE, index]),
        Target::Trail(index) => bytes.extend([opcode, TRAIL, index]),
    }
}

fn encode_operand(bytes: &mut Vec<u8>, operand: Operand) {
    match operand {
        Operand::Register(index) => bytes.extend([REGISTER, index]),
        Operand::Constant(FrameValue::Number(value)) => {
            bytes.push(NUMBER);
            bytes.extend(value.to_le_bytes());
        }
        Operand::Constant(FrameValue::Color(color)) => {
            bytes.push(RGB);
            bytes.extend(color.to_le_bytes());
        }
        Operand::Constant(FrameValue::Event(kind)) => bytes.extend([EVENT, kind as u8]),
        Operand::Constant(FrameValue::Bool(value)) => bytes.extend([BOOL, u8::from(value)]),
    }
}

fn color_code(color: BladeColor) -> u32 {
    match color {
        BladeColor::PlayerColor => PLAYER_COLOR,
        BladeColor::FixedSrgb([red, green, blue]) => u32::from_be_bytes([0, red, green, blue]),
    }
}
