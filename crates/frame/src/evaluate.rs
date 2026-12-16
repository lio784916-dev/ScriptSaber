use scriptsaber_abi::MAX_GRADIENT_STOPS;
use std::sync::Arc;

use scriptsaber_model::{
    Binary, BladeColor, FRAME_INPUT_EVENTS, FRAME_INPUT_SPEED, FrameContext, FrameEvaluationError,
    FrameEvent, FrameEventState, FrameGradient, FramePaint, FramePart, FrameProgram, FrameTarget,
    FrameUpdate, GradientStop, MAX_FRAME_DEPTH, MAX_FRAME_STEPS, MAX_MESHES, MAX_TRAILS,
    frame_bytecode::*,
};

use crate::{
    history::{FrameHistory, SongEventHistory, frame_history, shared_frame_history},
    ops::{FrameValue, binary_arithmetic, binary_compare, boolean_not, clamp},
};

/// フレームプログラムを評価し、曲の再生に対応するイベント履歴を初期化する。
pub trait FrameProgramExt: Sized {
    /// Evaluates at the given hand speed with no recorded events.
    fn evaluate(
        &self,
        speed_mps: f32,
        updates: &mut [FrameUpdate],
    ) -> Result<usize, FrameEvaluationError> {
        self.evaluate_with_context(&FrameContext::with_speed(speed_mps), updates)
    }

    /// Evaluates one hand with the supplied built-in inputs and empty part histories.
    /// Use a `FrameHistory` to evaluate part events after notifications.
    /// Errors leave `updates` untouched.
    fn evaluate_with_context(
        &self,
        context: &FrameContext,
        updates: &mut [FrameUpdate],
    ) -> Result<usize, FrameEvaluationError>;

    /// Starts a song at time zero. Initially true predicates have zero fires.
    fn history(&self) -> Result<FrameHistory<'_>, FrameEvaluationError>;

    /// Starts a history for only the selected part of this definition.
    fn history_for(&self, part: FramePart) -> Result<FrameHistory<'_>, FrameEvaluationError>;

    /// Initializes a newly selected part against the current song with zero part fires.
    fn shared_history_for(
        self: Arc<Self>,
        part: FramePart,
        song: SongEventHistory,
        mask: u32,
    ) -> Result<FrameHistory<'static>, FrameEvaluationError>;
}

impl FrameProgramExt for FrameProgram {
    fn evaluate_with_context(
        &self,
        context: &FrameContext,
        updates: &mut [FrameUpdate],
    ) -> Result<usize, FrameEvaluationError> {
        evaluate_with_history(self, context, &[], None, updates)
    }

    fn history(&self) -> Result<FrameHistory<'_>, FrameEvaluationError> {
        frame_history(self, None)
    }

    fn history_for(&self, part: FramePart) -> Result<FrameHistory<'_>, FrameEvaluationError> {
        frame_history(self, Some(part))
    }

    fn shared_history_for(
        self: Arc<Self>,
        part: FramePart,
        song: SongEventHistory,
        mask: u32,
    ) -> Result<FrameHistory<'static>, FrameEvaluationError> {
        shared_frame_history(self, part, song, mask)
    }
}

pub(crate) fn evaluate_with_history(
    program: &FrameProgram,
    context: &FrameContext,
    part_events: &[FrameEventState],
    selected: Option<FramePart>,
    updates: &mut [FrameUpdate],
) -> Result<usize, FrameEvaluationError> {
    if !valid_speed(context.speed_mps) {
        return Err(FrameEvaluationError::InvalidSpeed);
    }
    if !context.valid_events() {
        return Err(FrameEvaluationError::InvalidEvents);
    }
    let mut scratch = [FrameUpdate::default(); MAX_FRAME_STEPS];
    let (count, _, _) = run_program(
        program.bytecode(),
        context,
        part_events,
        &mut scratch,
        true,
        selected,
    )
    .ok_or(FrameEvaluationError::UnrepresentableNumber)?;
    // Keep the last write to each emitter property in program order.
    let mut seen = [[false; 2]; scriptsaber_model::MAX_PARTICLE_EMITTERS];
    let mut first = count;
    for i in (0..count).rev() {
        let update = scratch[i];
        if let FrameTarget::Particle(index) = update.target {
            let property = usize::from(matches!(update.paint, FramePaint::Rate(_)));
            if std::mem::replace(&mut seen[index][property], true) {
                continue;
            }
        }
        first -= 1;
        if first != i {
            scratch[first] = update;
        }
    }
    let count = count - first;
    let output = updates
        .get_mut(..count)
        .ok_or(FrameEvaluationError::BufferTooSmall { required: count })?;
    output.copy_from_slice(&scratch[first..first + count]);
    Ok(count)
}

/// コンパイラが生成したバイトコードを、実行時と同じデコーダーで検証する。
///
/// 成功時は (更新数, 入力マスク, 述語部分のバイト位置) を返す。
/// 実行時の算術エラー判定を抑え、全分岐の構造と型を検証する。
pub fn validate_bytecode(bytes: &[u8]) -> Option<(usize, u32, usize)> {
    let mut scratch = [FrameUpdate::default(); MAX_FRAME_STEPS];
    run_program(
        bytes,
        &FrameContext::with_speed(0.0),
        &[],
        &mut scratch,
        false,
        None,
    )
}

pub(crate) fn predicates(
    program: &FrameProgram,
    context: &FrameContext,
    truths: &mut [bool; MAX_FRAME_STEPS],
    selected: Option<FramePart>,
) -> Result<(), FrameEvaluationError> {
    let mut bytes = program.predicate_bytecode();
    let mut scratch = [];
    let mut evaluation = Evaluation::new(context, &[], &mut scratch, [0; 7]);
    evaluation.in_condition = true;
    for truth in truths {
        if bytes.is_empty() {
            break;
        }
        let part = take_byte(&mut bytes)
            .and_then(FramePart::from_code)
            .expect("validated condition part");
        let active = selected.is_none_or(|selected| selected == part);
        let value = evaluation
            .branch(&mut bytes, 0, 0, active)
            .and_then(FrameValue::boolean)
            .ok_or(FrameEvaluationError::UnrepresentableNumber)?;
        *truth = active && value;
    }
    Ok(())
}

fn valid_speed(speed: f32) -> bool {
    speed.is_finite() && speed >= 0.0
}

fn run_program(
    program: &[u8],
    context: &FrameContext,
    part_events: &[FrameEventState],
    output: &mut [FrameUpdate],
    active: bool,
    selected: Option<FramePart>,
) -> Option<(usize, u32, usize)> {
    let (&header, mut bytes) = read_header(program)?;
    let [
        mesh_count,
        trail_count,
        steps,
        max_updates,
        conditions,
        particle_count,
        bursts,
    ] = header.map(usize::from);
    if mesh_count > MAX_MESHES
        || trail_count > MAX_TRAILS
        || steps > MAX_FRAME_STEPS
        || max_updates > steps
        || conditions > MAX_FRAME_STEPS
        || particle_count > scriptsaber_model::MAX_PARTICLE_EMITTERS
        || bursts > 1
        || bursts > particle_count
        || (max_updates == 0 && conditions == 0 && bursts == 0)
    {
        return None;
    }

    let mut evaluation = Evaluation::new(context, part_events, output, header);
    evaluation.selected = selected;
    if bursts != 0 {
        evaluation.input_mask |= FRAME_INPUT_EVENTS;
    }
    evaluation.remaining_steps = evaluation.remaining_steps.checked_sub(conditions)?;
    evaluation.steps(&mut bytes, steps, 0, 0, active)?;
    let condition_start = program.len() - bytes.len();
    evaluation.in_condition = true;
    for index in 0..conditions {
        let part = FramePart::from_code(take_byte(&mut bytes)?)?;
        if evaluation.event_parts[index].is_some_and(|referenced| referenced != part) {
            return None;
        }
        evaluation.branch(&mut bytes, 0, 0, false)?.boolean()?;
    }
    (evaluation.seen_updates == max_updates && bytes.is_empty()).then_some((
        evaluation.written,
        evaluation.input_mask,
        condition_start,
    ))
}

struct Evaluation<'a> {
    context: &'a FrameContext,
    part_events: &'a [FrameEventState],
    output: &'a mut [FrameUpdate],
    mesh_count: usize,
    trail_count: usize,
    particle_count: usize,
    max_updates: usize,
    condition_count: usize,
    event_parts: [Option<FramePart>; MAX_FRAME_STEPS],
    in_condition: bool,
    part: Option<FramePart>,
    selected: Option<FramePart>,
    seen_updates: usize,
    written: usize,
    input_mask: u32,
    remaining_steps: usize,
    values: [FrameValue; MAX_FRAME_STEPS],
}

impl<'a> Evaluation<'a> {
    fn new(
        context: &'a FrameContext,
        part_events: &'a [FrameEventState],
        output: &'a mut [FrameUpdate],
        header: [u8; 7],
    ) -> Self {
        let [
            mesh_count,
            trail_count,
            _,
            max_updates,
            condition_count,
            particle_count,
            _,
        ] = header.map(usize::from);
        Self {
            context,
            part_events,
            output,
            mesh_count,
            trail_count,
            particle_count,
            max_updates,
            condition_count,
            event_parts: [None; MAX_FRAME_STEPS],
            in_condition: false,
            part: None,
            selected: None,
            seen_updates: 0,
            written: 0,
            input_mask: 0,
            remaining_steps: MAX_FRAME_STEPS,
            values: [FrameValue::Number(0.0); MAX_FRAME_STEPS],
        }
    }

    fn branch(
        &mut self,
        bytes: &mut &[u8],
        slots: usize,
        depth: usize,
        active: bool,
    ) -> Option<FrameValue> {
        let count = usize::from(take_byte(bytes)?);
        let end = self.steps(bytes, count, slots, depth, active)?;
        read_operand(bytes, &self.values[..end])
    }

    fn steps(
        &mut self,
        bytes: &mut &[u8],
        count: usize,
        mut slots: usize,
        depth: usize,
        active: bool,
    ) -> Option<usize> {
        if depth > MAX_FRAME_DEPTH {
            return None;
        }
        self.remaining_steps = self.remaining_steps.checked_sub(count)?;
        for _ in 0..count {
            let opcode = take_byte(bytes)?;
            if opcode == HANDLER && depth == 0 && !self.in_condition {
                self.part = Some(FramePart::from_code(take_byte(bytes)?)?);
                slots = 0;
                continue;
            }
            if !self.in_condition && self.part.is_none() {
                return None;
            }
            let active = active
                && (self.in_condition || self.selected.is_none_or(|part| Some(part) == self.part));
            let values = &self.values[..slots];
            let value = match opcode {
                SPEED if !self.in_condition => {
                    self.input_mask |= FRAME_INPUT_SPEED;
                    FrameValue::Number(f64::from(self.context.speed_mps))
                }
                PART_ELAPSED | PART_COUNT if !self.in_condition => {
                    self.input_mask |= FRAME_INPUT_EVENTS;
                    let index = usize::from(take_byte(bytes)?);
                    if index >= self.condition_count
                        || self.event_parts[index]
                            .is_some_and(|referenced| Some(referenced) != self.part)
                    {
                        return None;
                    }
                    self.event_parts[index] = self.part;
                    let state = self.part_events.get(index).copied().unwrap_or_default();
                    FrameValue::Number(if opcode == PART_ELAPSED {
                        state.elapsed
                    } else {
                        f64::from(state.count)
                    })
                }
                EVENT_ELAPSED | EVENT_COUNT => {
                    self.input_mask |= FRAME_INPUT_EVENTS;
                    let state = self.context.state(read_event(bytes)?)?;
                    FrameValue::Number(if opcode == EVENT_ELAPSED {
                        state.elapsed
                    } else {
                        f64::from(state.count)
                    })
                }
                COMBO => {
                    self.input_mask |= FRAME_INPUT_EVENTS;
                    FrameValue::Number(f64::from(self.context.combo))
                }
                LATEST => {
                    self.input_mask |= FRAME_INPUT_EVENTS;
                    FrameValue::Event(self.context.latest()?)
                }
                DIVIDE | REMAINDER => {
                    let value = values.get(usize::from(take_byte(bytes)?))?.number()?;
                    let divisor = take_finite(bytes)?;
                    if divisor <= 0.0 {
                        return None;
                    }
                    let operator = if opcode == DIVIDE {
                        Binary::Divide
                    } else {
                        Binary::Remainder
                    };
                    FrameValue::Number(if active {
                        binary_arithmetic(operator, value, divisor)?
                    } else {
                        0.0
                    })
                }
                COMPARE => {
                    let code = take_byte(bytes)?;
                    let operator = Binary::COMPARISONS
                        .into_iter()
                        .find(|operator| *operator as u8 == code)?;
                    let left = read_operand(bytes, values)?;
                    let right = read_operand(bytes, values)?;
                    binary_compare(operator, left, right)?
                }
                NOT => FrameValue::Bool(boolean_not(read_operand(bytes, values)?.boolean()?)),
                SELECT => {
                    let condition = read_operand(bytes, values)?.boolean()?;
                    let yes = self.branch(bytes, slots, depth + 1, active && condition)?;
                    let no = self.branch(bytes, slots, depth + 1, active && !condition)?;
                    if std::mem::discriminant(&yes) != std::mem::discriminant(&no) {
                        return None;
                    }
                    if condition { yes } else { no }
                }
                CLAMP => {
                    let value = values.get(usize::from(take_byte(bytes)?))?.number()?;
                    let min = take_finite(bytes)?;
                    let max = take_finite(bytes)?;
                    if min > max {
                        return None;
                    }
                    FrameValue::Number(clamp(value, min, max))
                }
                MIX => {
                    let from = read_operand(bytes, values)?.color()?;
                    let to = read_operand(bytes, values)?.color()?;
                    let amount = read_operand(bytes, values)?.number()?;
                    let [r, g, b] = mix(from, to, amount);
                    FrameValue::Color(u32::from_be_bytes([0, r, g, b]))
                }
                MATCH => self.evaluate_match(bytes, slots, depth, active)?,
                COLOR | GRADIENT | RATE if depth == 0 && !self.in_condition => {
                    self.write_update(bytes, slots, opcode)?;
                    continue;
                }
                _ => return None,
            };
            *self.values.get_mut(slots)? = value;
            slots += 1;
        }
        Some(slots)
    }

    fn evaluate_match(
        &mut self,
        bytes: &mut &[u8],
        slots: usize,
        depth: usize,
        active: bool,
    ) -> Option<FrameValue> {
        let selector = read_operand(bytes, &self.values[..slots])?.event()?;
        let arms = take_byte(bytes)?;
        if !(1..=6).contains(&arms) {
            return None;
        }
        let mut patterns = 0;
        let mut result: Option<FrameValue> = None;
        let mut matched = false;
        for index in 0..arms {
            let pattern = take_byte(bytes)?;
            let selected = if pattern == WILDCARD {
                if index != arms - 1 {
                    return None;
                }
                patterns = FrameEvent::ALL_PATTERNS;
                !matched
            } else {
                let kind = FrameEvent::from_code(u32::from(pattern))?;
                let bit = 1 << pattern;
                if patterns & bit != 0 {
                    return None;
                }
                patterns |= bit;
                kind == selector
            };
            let count = usize::from(take_byte(bytes)?);
            let branch_end = self.steps(bytes, count, slots, depth + 1, active && selected)?;
            let value = read_operand(bytes, &self.values[..branch_end])?;
            if let Some(previous) = result
                && std::mem::discriminant(&previous) != std::mem::discriminant(&value)
            {
                return None;
            }
            if selected || result.is_none() {
                result = Some(value);
            }
            matched |= selected;
        }
        if patterns != FrameEvent::ALL_PATTERNS || !matched {
            return None;
        }
        result
    }

    fn write_update(&mut self, bytes: &mut &[u8], slots: usize, opcode: u8) -> Option<()> {
        if self.seen_updates >= self.max_updates {
            return None;
        }
        let kind = take_byte(bytes)?;
        let index = usize::from(take_byte(bytes)?);
        let target = match kind {
            MESH if matches!(self.part, Some(FramePart::Blade | FramePart::Grip))
                && index < self.mesh_count
                && opcode == COLOR =>
            {
                FrameTarget::Mesh(index)
            }
            PARTICLE if self.part == Some(FramePart::Particles) && index < self.particle_count => {
                FrameTarget::Particle(index)
            }
            TRAIL
                if opcode != RATE
                    && self.part == Some(FramePart::Trail)
                    && index < self.trail_count =>
            {
                FrameTarget::Trail(index)
            }
            _ => return None,
        };
        let values = &self.values[..slots];
        let paint = if opcode == RATE {
            FramePaint::Rate(
                read_operand(bytes, values)?
                    .number()?
                    .clamp(0., scriptsaber_model::MAX_PARTICLE_RATE as f64) as f32,
            )
        } else if opcode == COLOR {
            let [_, r, g, b] = read_operand(bytes, values)?.color()?.to_be_bytes();
            FramePaint::Solid([r, g, b])
        } else {
            FramePaint::Gradient(read_gradient(bytes, values)?)
        };
        self.seen_updates += 1;
        if self.selected.is_none_or(|part| Some(part) == self.part) {
            *self.output.get_mut(self.written)? = FrameUpdate { target, paint };
            self.written += 1;
        }
        Some(())
    }
}

fn read_gradient(bytes: &mut &[u8], values: &[FrameValue]) -> Option<FrameGradient> {
    let count = usize::from(take_byte(bytes)?);
    if !(2..=MAX_GRADIENT_STOPS).contains(&count) {
        return None;
    }
    let mut stops = [GradientStop {
        position: 0.0,
        color: BladeColor::FixedSrgb([0; 3]),
    }; MAX_GRADIENT_STOPS];
    let mut previous = 0.0f64;
    for stop in &mut stops[..count] {
        let position = read_operand(bytes, values)?
            .number()?
            .clamp(0.0, 1.0)
            .max(previous);
        previous = position;
        let color = decode_color(u32::from_le_bytes(take(bytes)?))?;
        *stop = GradientStop {
            position: position as f32,
            color,
        };
    }
    FrameGradient::new(&stops[..count])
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

fn read_header(bytes: &[u8]) -> Option<(&[u8; 7], &[u8])> {
    bytes.strip_prefix(&PROGRAM_HEADER)?.split_first_chunk()
}

fn read_operand(bytes: &mut &[u8], values: &[FrameValue]) -> Option<FrameValue> {
    match take_byte(bytes)? {
        NUMBER => take_finite(bytes).map(FrameValue::Number),
        REGISTER => values.get(usize::from(take_byte(bytes)?)).copied(),
        RGB => {
            let color = u32::from_le_bytes(take(bytes)?);
            (color <= MAX_RGB).then_some(FrameValue::Color(color))
        }
        EVENT => read_event(bytes).map(FrameValue::Event),
        BOOL => match take_byte(bytes)? {
            0 => Some(FrameValue::Bool(false)),
            1 => Some(FrameValue::Bool(true)),
            _ => None,
        },
        _ => None,
    }
}

fn read_event(bytes: &mut &[u8]) -> Option<FrameEvent> {
    FrameEvent::from_code(u32::from(take_byte(bytes)?))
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
