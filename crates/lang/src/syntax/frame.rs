use scriptsaber_abi::MAX_GRADIENT_STOPS;
use std::collections::HashMap;

use scriptsaber_frame::ops::{FrameValue, binary_arithmetic, binary_compare, boolean_not, clamp};
use scriptsaber_model::{
    Binary, BladeColor, Dimension, FRAME_EVENT_COMBO, FrameEvent, FramePart, FrameProgram,
    MAX_FRAME_DEPTH, MAX_FRAME_STEPS, MeshDefinition, TrailDefinition, ValueType,
};

use self::bytecode::{
    Branch, EventCondition, GradientStopOperand, Instruction, MatchArm, Operand, Paint, Target,
    compile_frame_program,
};

use scriptsaber_model::catalog::frame_reserved;

use crate::event_history::EventHistory;

use super::{Diagnostic, GlobalValue, Parser, static_scene::LocalValue};

mod bytecode;

#[derive(Clone, Copy)]
struct Expression {
    kind: ValueType,
    operand: Operand,
    events: EventSources,
}

impl Expression {
    fn new(kind: ValueType, operand: Operand) -> Self {
        Self {
            kind,
            operand,
            events: EventSources::default(),
        }
    }

    fn number(dimension: Dimension, operand: Operand) -> Self {
        Self::new(ValueType::Number(dimension), operand)
    }

    fn dimension(self) -> Option<Dimension> {
        match self.kind {
            ValueType::Number(dimension) => Some(dimension),
            _ => None,
        }
    }

    fn color(value: [u8; 3]) -> Self {
        let [red, green, blue] = value;
        Self::new(
            ValueType::Color,
            Operand::Constant(FrameValue::Color(u32::from_be_bytes([0, red, green, blue]))),
        )
    }

    fn constant(self) -> Option<f64> {
        match self.operand {
            Operand::Constant(value) => value.number(),
            Operand::Register(_) => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct EventSources {
    latest: bool,
    literals: u32,
}

impl EventSources {
    fn union(self, other: Self) -> Self {
        Self {
            latest: self.latest || other.latest,
            literals: self.literals | other.literals,
        }
    }
}

struct Handler<'a> {
    part: FramePart,
    name: &'a str,
    instructions: Vec<Instruction>,
    event_kinds: u32,
}

#[derive(Default)]
pub(super) struct FrameSource<'a> {
    steps: usize,
    events: HashMap<(FramePart, &'a str), u8>,
    conditions: Vec<EventCondition>,
    handlers: Vec<Handler<'a>>,
    condition_event_kinds: [u32; 4],
}

impl<'a> FrameSource<'a> {
    pub(super) fn particle_event(&self, name: &'a str) -> Option<u8> {
        self.events.get(&(FramePart::Particles, name)).copied()
    }
    pub(super) fn has_event(&self, part: FramePart, name: &'a str) -> bool {
        self.events.contains_key(&(part, name))
    }

    pub(super) fn delete_handler(&mut self, part: FramePart, name: &'a str) {
        self.handlers
            .retain(|handler| (handler.part, handler.name) != (part, name));
    }

    pub(super) fn compile(
        self,
        meshes: &[MeshDefinition],
        trails: &[TrailDefinition],
        particles: &[scriptsaber_model::ParticleEmitterDefinition],
    ) -> Option<FrameProgram> {
        let mut combined = Vec::new();
        let mut event_kinds = self.condition_event_kinds;
        for Handler {
            part,
            name,
            mut instructions,
            event_kinds: handler_event_kinds,
        } in self.handlers
        {
            let target = if part == FramePart::Particles {
                Target::Particle(
                    particles
                        .iter()
                        .position(|p| p.name == name)
                        .expect("surviving emitter") as u8,
                )
            } else if part == FramePart::Trail {
                let index = trails
                    .iter()
                    .position(|trail| trail.name() == name)
                    .expect("surviving trail");
                if trails[index].has_color_override() {
                    continue;
                }
                Target::Trail(index as u8)
            } else {
                Target::Mesh(
                    meshes
                        .iter()
                        .position(|mesh| {
                            FramePart::from(mesh.kind()) == part && mesh.name() == name
                        })
                        .expect("surviving mesh") as u8,
                )
            };
            for instruction in &mut instructions {
                if let Instruction::Update {
                    target: destination,
                    ..
                } = instruction
                {
                    *destination = target;
                }
            }
            combined.push(Instruction::Handler(part));
            combined.extend(instructions);
            event_kinds[part as usize] |= handler_event_kinds;
        }
        let mut bursts = false;
        for burst in particles.iter().flat_map(|p| &p.bursts) {
            bursts = true;
            if let scriptsaber_model::ParticleEvent::BuiltIn(kind) = burst.on {
                event_kinds[FramePart::Particles as usize] |= kind.kind_mask();
            }
        }
        compile_frame_program(
            meshes.len(),
            trails.len(),
            particles.len(),
            bursts,
            &combined,
            &self.conditions,
            event_kinds,
        )
    }
}

struct FrameCompiler<'p, 'a> {
    parser: &'p mut Parser<'a>,
    globals: &'p HashMap<&'a str, GlobalValue>,
    part_locals: Option<&'p HashMap<&'a str, LocalValue>>,
    part: FramePart,
    condition: bool,
    locals: HashMap<&'a str, Expression>,
    instructions: Vec<Instruction>,
    slots: u8,
    event_kinds: u32,
}

impl<'a> Parser<'a> {
    fn frame_compiler<'p>(
        &'p mut self,
        part: FramePart,
        globals: &'p HashMap<&'a str, GlobalValue>,
        part_locals: Option<&'p HashMap<&'a str, LocalValue>>,
        condition: bool,
    ) -> FrameCompiler<'p, 'a> {
        FrameCompiler {
            parser: self,
            globals,
            part_locals,
            part,
            condition,
            locals: HashMap::new(),
            instructions: Vec::new(),
            slots: 0,
            event_kinds: 0,
        }
    }

    pub(super) fn event_declaration(
        &mut self,
        part: FramePart,
        globals: &HashMap<&'a str, GlobalValue>,
        locals: Option<&HashMap<&'a str, LocalValue>>,
        name_taken: impl FnOnce(&str) -> bool,
        start: usize,
    ) -> Result<(), Diagnostic> {
        self.begin_operation(start, "event", None);
        let (name, name_start) = self.identifier()?;
        if frame_reserved(name) || name_taken(name) || self.frames.has_event(part, name) {
            return Err(self.error(name_start, format!("duplicate or reserved name `{name}`")));
        }
        self.punctuation('=')?;
        self.word("when")?;
        let mut compiler = self.frame_compiler(part, globals, locals, true);
        compiler.step(start)?;
        let value = compiler.expression(0)?;
        if value.kind != ValueType::Bool {
            return Err(compiler
                .parser
                .error(start, "`when` requires a boolean condition"));
        }
        let event_kinds = compiler.event_kinds;
        let branch = Branch {
            instructions: compiler.instructions,
            value: value.operand,
        };
        self.frames
            .events
            .insert((part, name), self.frames.conditions.len() as u8);
        self.frames.conditions.push(EventCondition { part, branch });
        self.frames.condition_event_kinds[part as usize] |= event_kinds;
        Ok(())
    }

    pub(super) fn frame_handler(
        &mut self,
        part: FramePart,
        name: &'a str,
        globals: &HashMap<&'a str, GlobalValue>,
        locals: Option<&HashMap<&'a str, LocalValue>>,
        start: usize,
    ) -> Result<(), Diagnostic> {
        let mut compiler = self.frame_compiler(part, globals, locals, false);
        compiler.step(start)?;
        compiler.block()?;
        let instructions = compiler.instructions;
        let event_kinds = compiler.event_kinds;
        let handler_end = self.offset;
        self.skip_trivia();
        if self.rest().starts_with('.') {
            return Err(self.error(
                self.offset,
                "`.onFrame` must be the final operation and can appear only once",
            ));
        }
        self.offset = handler_end;
        if instructions
            .iter()
            .any(|op| matches!(op, Instruction::Update { .. }))
        {
            self.frames.handlers.push(Handler {
                part,
                name,
                instructions,
                event_kinds,
            });
        }
        Ok(())
    }
}

impl<'a> FrameCompiler<'_, 'a> {
    fn block(&mut self) -> Result<(), Diagnostic> {
        self.parser.punctuation('{')?;
        loop {
            self.parser.skip_trivia();
            if self.parser.consume('}') {
                return Ok(());
            }
            let start = self.parser.offset;
            self.step(start)?;
            match self.parser.take_word() {
                "let" => {
                    let previous = self.parser.begin_suboperation(start, "let");
                    let (name, name_start) = self.parser.identifier()?;
                    if frame_reserved(name) {
                        return Err(self
                            .parser
                            .error(name_start, format!("`{name}` is reserved in `.onFrame`")));
                    }
                    if self.locals.contains_key(name) {
                        return Err(self
                            .parser
                            .error(name_start, format!("duplicate frame name `{name}`")));
                    }
                    self.parser.punctuation('=')?;
                    let value = self.expression(0)?;
                    self.locals.insert(name, value);
                    self.parser.restore_operation(previous);
                }
                "self" => self.property_update()?,
                _ => {
                    return Err(self
                        .parser
                        .error(start, "expected `let`, `self.color(...)`, or `}`"));
                }
            }
        }
    }

    fn property_update(&mut self) -> Result<(), Diagnostic> {
        self.parser.punctuation('.')?;
        let (method, start, previous) = self.parser.nested_method()?;
        if method == "rate" && self.part == FramePart::Particles {
            self.parser.punctuation('(')?;
            let rate = self.expression(0)?;
            if rate.dimension() != Some(Dimension::Scalar) {
                return Err(self.parser.error(start, "rate requires a unitless number"));
            }
            self.parser.punctuation(')')?;
            self.parser.restore_operation(previous);
            self.instructions.push(Instruction::Update {
                target: Target::Particle(0),
                paint: Paint::Rate(rate.operand),
            });
            return Ok(());
        }
        if method != "color" {
            return Err(self.parser.error(
                start,
                if self.part == FramePart::Particles {
                    "expected `rate` or `color`"
                } else {
                    "expected `color`"
                },
            ));
        }
        // The owner is resolved against the final scene after all deletes.
        let target = if self.part == FramePart::Particles {
            Target::Particle(0)
        } else if self.part == FramePart::Trail {
            Target::Trail(0)
        } else {
            Target::Mesh(0)
        };
        self.parser.punctuation('(')?;
        self.parser.skip_trivia();
        let start = self.parser.offset;
        let head = self.parser.take_word();
        self.parser.skip_trivia();
        let paint = if head == "gradient" {
            if !matches!(self.part, FramePart::Trail | FramePart::Particles) {
                return Err(self
                    .parser
                    .error(start, "gradients are only supported on trail color updates"));
            }
            let (stops, count) = self.gradient_operands()?;
            Paint::Gradient { stops, count }
        } else {
            self.parser.offset = start;
            let color = self.expression(0)?;
            if color.kind != ValueType::Color {
                return Err(self.parser.error(start, "frame updates require a color"));
            }
            Paint::Color(color.operand)
        };
        self.parser.punctuation(')')?;
        self.parser.restore_operation(previous);
        self.instructions
            .push(Instruction::Update { target, paint });
        Ok(())
    }

    fn gradient_operands(
        &mut self,
    ) -> Result<([GradientStopOperand; MAX_GRADIENT_STOPS], u8), Diagnostic> {
        self.parser.punctuation('(')?;
        let empty = GradientStopOperand {
            position: Operand::Constant(FrameValue::Number(0.0)),
            color: BladeColor::FixedSrgb([0, 0, 0]),
        };
        let mut stops = [empty; MAX_GRADIENT_STOPS];
        let mut count = 0usize;
        let mut previous_constant = None;
        loop {
            self.parser.skip_trivia();
            if self.parser.consume(')') {
                break;
            }
            if count == MAX_GRADIENT_STOPS {
                return Err(self.parser.error(
                    self.parser.offset,
                    format!("`gradient` supports at most {MAX_GRADIENT_STOPS} stops"),
                ));
            }
            let position_start = self.parser.offset;
            let position = self.expression(0)?;
            if position.dimension() != Some(Dimension::Scalar) {
                return Err(self.parser.error(
                    position_start,
                    "gradient positions must be unitless numbers",
                ));
            }
            if let Some(value) = position.constant() {
                super::check_gradient_position(previous_constant, value)
                    .map_err(|message| self.parser.error(position_start, message))?;
            }
            previous_constant = position.constant();
            let color = self.gradient_color()?;
            stops[count] = GradientStopOperand {
                position: position.operand,
                color,
            };
            count += 1;
            self.parser.skip_trivia();
            if self.parser.consume(',') {
                continue;
            }
            self.parser.punctuation(')')?;
            break;
        }
        if count < 2 {
            return Err(self.parser.error(
                self.parser.offset,
                format!("`gradient` requires 2 to {MAX_GRADIENT_STOPS} stops"),
            ));
        }
        Ok((stops, count as u8))
    }

    fn gradient_color(&mut self) -> Result<BladeColor, Diagnostic> {
        self.parser.skip_trivia();
        self.parser.named_color(self.globals, |name| {
            self.locals.contains_key(name)
                || self
                    .part_locals
                    .is_some_and(|locals| locals.contains_key(name))
        })
    }

    fn expression(&mut self, depth: usize) -> Result<Expression, Diagnostic> {
        self.binary_expression(depth, 1).map(|(value, _)| value)
    }

    fn binary_expression(
        &mut self,
        depth: usize,
        min_precedence: u8,
    ) -> Result<(Expression, bool), Diagnostic> {
        let mut value = self.prefix(depth)?;
        let mut compared = false;
        loop {
            self.parser.skip_trivia();
            let start = self.parser.offset;
            let Some(operator) = Binary::at(self.parser.rest())
                .filter(|operator| operator.precedence() >= min_precedence)
            else {
                return Ok((value, compared));
            };
            if compared && operator.is_comparison() {
                return Err(self
                    .parser
                    .error(start, "comparison operators cannot be chained"));
            }
            self.parser.offset += operator.text().len();
            let previous = self.parser.begin_suboperation(start, operator.text());
            self.step(start)?;
            self.parser.skip_trivia();
            let right_start = self.parser.offset;
            let base_slots = self.slots;
            let base_instructions = self.instructions.len();
            let right_depth = depth + usize::from(matches!(operator, Binary::And | Binary::Or));
            let (right, right_compared) =
                self.binary_expression(right_depth, operator.precedence() + 1)?;
            if right_compared && operator.is_comparison() {
                return Err(self
                    .parser
                    .error(start, "comparison operators cannot be chained"));
            }
            let kind = operator
                .result_type(value.kind, right.kind)
                .ok_or_else(|| {
                    let message = if operator == Binary::Divide {
                        format!(
                            "cannot divide {} by {}",
                            value.kind.label(),
                            right.kind.label()
                        )
                    } else {
                        format!(
                            "`{}` cannot combine {} and {}",
                            operator.text(),
                            value.kind.label(),
                            right.kind.label()
                        )
                    };
                    self.parser.error(start, message)
                })?;
            let operand = match operator {
                Binary::Divide | Binary::Remainder => {
                    let divisor = right
                        .constant()
                        .filter(|value| value.is_finite() && *value > 0.0)
                        .ok_or_else(|| {
                            self.parser
                                .error(right_start, "expected a positive constant divisor")
                        })?;
                    if let Some(left) = value.constant() {
                        let result =
                            binary_arithmetic(operator, left, divisor).ok_or_else(|| {
                                self.parser
                                    .error(start, "constant arithmetic result is unrepresentable")
                            })?;
                        Operand::Constant(FrameValue::Number(result))
                    } else {
                        let Operand::Register(value) = value.operand else {
                            unreachable!("arithmetic operand is numeric")
                        };
                        self.register(if operator == Binary::Divide {
                            Instruction::Divide { value, divisor }
                        } else {
                            Instruction::Remainder { value, divisor }
                        })
                    }
                }
                Binary::And | Binary::Or => {
                    let right = self.take_branch(base_slots, base_instructions, right);
                    let immediate = Branch {
                        instructions: Vec::new(),
                        value: Operand::Constant(FrameValue::Bool(operator == Binary::Or)),
                    };
                    let (yes, no) = if operator == Binary::And {
                        (right, immediate)
                    } else {
                        (immediate, right)
                    };
                    self.register(Instruction::Select {
                        condition: value.operand,
                        yes,
                        no,
                    })
                }
                _ => {
                    if value.events.latest {
                        self.event_kinds |= right.events.literals;
                    }
                    if right.events.latest {
                        self.event_kinds |= value.events.literals;
                    }
                    if let (Operand::Constant(left), Operand::Constant(right)) =
                        (value.operand, right.operand)
                    {
                        Operand::Constant(
                            binary_compare(operator, left, right).expect("checked comparison"),
                        )
                    } else {
                        self.register(Instruction::Compare {
                            operator,
                            left: value.operand,
                            right: right.operand,
                        })
                    }
                }
            };
            value = Expression::new(kind, operand);
            compared = operator.is_comparison();
            self.parser.restore_operation(previous);
        }
    }

    fn prefix(&mut self, depth: usize) -> Result<Expression, Diagnostic> {
        self.parser.skip_trivia();
        let start = self.parser.offset;
        if depth > MAX_FRAME_DEPTH {
            return Err(self.parser.error(
                start,
                format!("frame expressions support at most {MAX_FRAME_DEPTH} levels of nesting"),
            ));
        }
        if self.parser.rest().starts_with('!') && !self.parser.rest().starts_with("!=") {
            self.parser.offset += 1;
            self.step(start)?;
            let value = self.prefix(depth + 1)?;
            if value.kind != ValueType::Bool {
                return Err(self.parser.error(start, "`!` requires a boolean"));
            }
            let operand = match value.operand {
                Operand::Constant(FrameValue::Bool(value)) => {
                    Operand::Constant(FrameValue::Bool(boolean_not(value)))
                }
                operand => self.register(Instruction::Not(operand)),
            };
            return Ok(Expression::new(ValueType::Bool, operand));
        }
        self.postfix(depth)
    }

    fn take_branch(&mut self, slots: u8, start: usize, value: Expression) -> Branch {
        self.slots = slots;
        Branch {
            instructions: self.instructions.split_off(start),
            value: value.operand,
        }
    }

    fn if_expression(&mut self, depth: usize, start: usize) -> Result<Expression, Diagnostic> {
        let condition = self.expression(depth)?;
        if condition.kind != ValueType::Bool {
            return Err(self
                .parser
                .error(start, "`if` requires a boolean condition"));
        }
        let slots = self.slots;
        let base = self.instructions.len();
        self.parser.punctuation('{')?;
        let yes = self.expression(depth)?;
        self.parser.punctuation('}')?;
        let yes_branch = self.take_branch(slots, base, yes);
        self.parser.word("else")?;
        self.parser.punctuation('{')?;
        let no = self.expression(depth)?;
        self.parser.punctuation('}')?;
        if yes.kind != no.kind {
            return Err(self.parser.error(
                start,
                format!("if branches must both return {}", yes.kind.label()),
            ));
        }
        let no_branch = self.take_branch(slots, base, no);
        Ok(Expression {
            kind: yes.kind,
            operand: self.register(Instruction::Select {
                condition: condition.operand,
                yes: yes_branch,
                no: no_branch,
            }),
            events: yes.events.union(no.events),
        })
    }

    fn postfix(&mut self, depth: usize) -> Result<Expression, Diagnostic> {
        let mut value = self.atom(depth)?;
        loop {
            self.parser.skip_trivia();
            if !self.parser.consume('.') {
                return Ok(value);
            }
            let (method, start, previous) = self.parser.nested_method()?;
            if method != "clamp" {
                return Err(self
                    .parser
                    .error(start, "expected `clamp` on a frame number"));
            }
            self.step(start)?;
            if value.dimension() != Some(Dimension::Scalar) {
                return Err(self.parser.error(start, "clamp requires a unitless number"));
            }
            self.parser.punctuation('(')?;
            let min = self.clamp_bound(depth + 1)?;
            self.parser.punctuation(',')?;
            let max = self.clamp_bound(depth + 1)?;
            self.parser.punctuation(')')?;
            if min > max {
                return Err(self
                    .parser
                    .error(start, "clamp lower bound must be at most its upper bound"));
            }
            value.operand = match value.operand {
                Operand::Constant(FrameValue::Number(value)) => {
                    Operand::Constant(FrameValue::Number(clamp(value, min, max)))
                }
                Operand::Constant(_) => unreachable!("numeric clamp"),
                Operand::Register(value) => self.register(Instruction::Clamp { value, min, max }),
            };
            self.parser.restore_operation(previous);
        }
    }

    fn clamp_bound(&mut self, depth: usize) -> Result<f64, Diagnostic> {
        self.parser.skip_trivia();
        let start = self.parser.offset;
        let bound = self.expression(depth)?;
        bound
            .constant()
            .filter(|_| bound.dimension() == Some(Dimension::Scalar))
            .ok_or_else(|| {
                self.parser
                    .error(start, "clamp bounds must be unitless constants")
            })
    }

    fn atom(&mut self, depth: usize) -> Result<Expression, Diagnostic> {
        self.parser.skip_trivia();
        let start = self.parser.offset;
        self.step(start)?;
        if self.parser.consume('(') {
            let value = self.expression(depth + 1)?;
            self.parser.punctuation(')')?;
            return Ok(value);
        }
        if self
            .parser
            .rest()
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-'))
        {
            return self.literal(start);
        }
        if self.parser.rest().starts_with('#') {
            return match self.parser.color()? {
                BladeColor::FixedSrgb(color) => Ok(Expression::color(color)),
                BladeColor::PlayerColor => unreachable!("literal color"),
            };
        }
        let (name, _) = self.parser.identifier()?;
        match name {
            "true" | "false" => {
                return Ok(Expression::new(
                    ValueType::Bool,
                    Operand::Constant(FrameValue::Bool(name == "true")),
                ));
            }
            "if" => return self.if_expression(depth + 1, start),
            "saber" => {
                if self.condition {
                    return Err(self.parser.error(start, "`when` cannot read `saber.speed`"));
                }
                self.parser.punctuation('.')?;
                self.parser.word("speed")?;
                return Ok(Expression::number(
                    Dimension::Speed,
                    self.register(Instruction::Speed),
                ));
            }
            "events" => return self.event_input(),
            "context" => {
                self.parser.skip_trivia();
                if self.parser.consume('.') {
                    self.parser.word("playerColor")?;
                    return Err(self
                        .parser
                        .error(start, "frame colors must be fixed sRGB colors"));
                }
            }
            "match" => return self.match_expression(depth + 1, start),
            "mix" => {
                self.parser.skip_trivia();
                if self.parser.consume('(') {
                    return self.mix_expression(depth + 1, start);
                }
            }
            _ => {}
        }
        if let Some(value) = self.locals.get(name) {
            return Ok(*value);
        }
        if let Some(&event) = self.parser.frames.events.get(&(self.part, name)) {
            if let Some(error) = EventHistory::Author.access_error(self.condition) {
                return Err(self.parser.error(start, error));
            }
            self.parser.punctuation('.')?;
            let (property, at) = self.parser.identifier()?;
            let property = EventHistory::Author
                .property(self.condition, property)
                .map_err(|error| self.parser.error(at, error))?;
            let ValueType::Number(dimension) = property.result else {
                unreachable!("event history properties must be numeric");
            };
            let instruction = match property.name {
                "elapsed" => Instruction::PartElapsed(event),
                "count" => Instruction::PartCount(event),
                _ => unreachable!("missing event history instruction"),
            };
            return Ok(Expression::number(dimension, self.register(instruction)));
        }
        if let Some(value) = self.part_locals.and_then(|locals| locals.get(name)) {
            if let LocalValue::Number(binding) = value
                && binding.number.dimension.usable_in_frame()
            {
                return Ok(Expression::number(
                    binding.number.dimension,
                    Operand::Constant(FrameValue::Number(binding.number.value)),
                ));
            }
            return Err(self
                .parser
                .error(start, format!("unknown frame number or value `{name}`")));
        }
        match self.globals.get(name) {
            Some(GlobalValue::Number(binding)) if binding.number.dimension.usable_in_frame() => {
                return Ok(Expression::number(
                    binding.number.dimension,
                    Operand::Constant(FrameValue::Number(binding.number.value)),
                ));
            }
            Some(GlobalValue::Color(BladeColor::FixedSrgb(color))) => {
                return Ok(Expression::color(*color));
            }
            _ => {}
        }
        if let Some(event) = FrameEvent::from_name(name) {
            return Ok(Expression {
                kind: ValueType::Event,
                operand: Operand::Constant(FrameValue::Event(event)),
                events: EventSources {
                    latest: false,
                    literals: event.kind_mask(),
                },
            });
        }
        Err(self
            .parser
            .error(start, format!("unknown frame number or value `{name}`")))
    }

    fn event_input(&mut self) -> Result<Expression, Diagnostic> {
        self.parser.punctuation('.')?;
        let (name, start) = self.parser.identifier()?;
        match name {
            "latest" => {
                self.parser.punctuation('(')?;
                self.parser.punctuation(')')?;
                Ok(Expression {
                    kind: ValueType::Event,
                    operand: self.register(Instruction::Latest),
                    events: EventSources {
                        latest: true,
                        literals: 0,
                    },
                })
            }
            "combo" => {
                self.event_kinds |= FRAME_EVENT_COMBO;
                Ok(Expression::number(
                    Dimension::Scalar,
                    self.register(Instruction::Combo),
                ))
            }
            _ => {
                let kind = FrameEvent::from_name(name)
                    .filter(|kind| *kind != FrameEvent::None)
                    .ok_or_else(|| self.parser.error(start, "unknown event kind or query"))?;
                self.parser.punctuation('.')?;
                let (property, start) = self.parser.identifier()?;
                let property = EventHistory::BuiltIn
                    .property(self.condition, property)
                    .map_err(|error| self.parser.error(start, error))?;
                let ValueType::Number(dimension) = property.result else {
                    unreachable!("event history properties must be numeric");
                };
                let instruction = match property.name {
                    "elapsed" => Instruction::EventElapsed(kind),
                    "count" => Instruction::EventCount(kind),
                    _ => unreachable!("missing event history instruction"),
                };
                self.event_kinds |= kind.kind_mask();
                Ok(Expression::number(dimension, self.register(instruction)))
            }
        }
    }

    fn mix_expression(&mut self, depth: usize, start: usize) -> Result<Expression, Diagnostic> {
        let previous = self.parser.begin_suboperation(start, "mix");
        let from = self.expression(depth)?;
        self.parser.punctuation(',')?;
        let to = self.expression(depth)?;
        if from.kind != ValueType::Color || to.kind != ValueType::Color {
            return Err(self
                .parser
                .error(start, "mix requires two fixed sRGB colors"));
        }
        self.parser.punctuation(',')?;
        self.parser.skip_trivia();
        let amount_start = self.parser.offset;
        let amount = self.expression(depth)?;
        if amount.dimension() != Some(Dimension::Scalar) {
            return Err(self
                .parser
                .error(amount_start, "mix amount must be a unitless number"));
        }
        self.parser.punctuation(')')?;
        self.parser.restore_operation(previous);
        Ok(Expression::new(
            ValueType::Color,
            self.register(Instruction::Mix {
                from: from.operand,
                to: to.operand,
                amount: amount.operand,
            }),
        ))
    }

    fn match_expression(&mut self, depth: usize, start: usize) -> Result<Expression, Diagnostic> {
        let previous = self.parser.begin_suboperation(start, "match");
        let selector = self.expression(depth)?;
        if selector.kind != ValueType::Event {
            return Err(self
                .parser
                .error(start, "match requires an event kind to select an arm"));
        }
        self.parser.punctuation('{')?;
        let mut patterns = 0u8;
        let mut arms = Vec::new();
        let mut result: Option<ValueType> = None;
        let mut events = EventSources::default();
        loop {
            self.parser.skip_trivia();
            if self.parser.consume('}') {
                break;
            }
            let (name, at) = self.parser.identifier()?;
            self.step(at)?;
            if patterns == FrameEvent::ALL_PATTERNS {
                return Err(self.parser.error(at, "unreachable match pattern"));
            }
            let pattern = if name == "_" {
                patterns = FrameEvent::ALL_PATTERNS;
                None
            } else {
                let event = FrameEvent::from_name(name)
                    .ok_or_else(|| self.parser.error(at, "unknown match event pattern"))?;
                let bit = 1 << event as u8;
                if patterns & bit != 0 {
                    return Err(self.parser.error(at, "duplicate match pattern"));
                }
                patterns |= bit;
                if selector.events.latest {
                    self.event_kinds |= event.kind_mask();
                }
                Some(event)
            };
            self.parser.punctuation('=')?;
            if !self.parser.consume('>') {
                return Err(self
                    .parser
                    .error(self.parser.offset, "expected `=>` in match arm"));
            }
            self.parser.skip_trivia();
            let value_at = self.parser.offset;
            let base_slots = self.slots;
            let base_instructions = self.instructions.len();
            let value = self.expression(depth)?;
            if let Some(kind) = result
                && kind != value.kind
            {
                return Err(self
                    .parser
                    .error(value_at, format!("match arms must return {}", kind.label())));
            }
            result = Some(value.kind);
            events = events.union(value.events);
            arms.push(MatchArm {
                pattern,
                branch: self.take_branch(base_slots, base_instructions, value),
            });
            self.parser.skip_trivia();
            if !self.parser.consume(',') {
                self.parser.punctuation('}')?;
                break;
            }
        }
        if patterns != FrameEvent::ALL_PATTERNS {
            return Err(self
                .parser
                .error(start, "match requires all event kinds or a final `_` arm"));
        }
        self.parser.restore_operation(previous);
        Ok(Expression {
            kind: result.expect("exhaustive match has an arm"),
            operand: self.register(Instruction::Match {
                selector: selector.operand,
                arms,
            }),
            events,
        })
    }

    fn literal(&mut self, start: usize) -> Result<Expression, Diagnostic> {
        if !self.parser.consume('-') {
            self.parser.consume('+');
        }
        let integer = self.parser.take_while(|ch| ch.is_ascii_digit());
        if integer.is_empty() {
            return Err(self.parser.error(start, "expected a decimal frame number"));
        }
        if self
            .parser
            .rest()
            .as_bytes()
            .get(..2)
            .is_some_and(|bytes| bytes[0] == b'.' && bytes[1].is_ascii_digit())
        {
            self.parser.consume('.');
            self.parser.take_while(|ch| ch.is_ascii_digit());
        }
        let unit_start = self.parser.offset;
        let suffix = self.parser.take_while(|ch| ch.is_ascii_alphabetic());
        let unit = scriptsaber_model::catalog::Unit::from_suffix(suffix)
            .filter(|unit| unit.dimension.usable_in_frame())
            .ok_or_else(|| {
                self.parser.error(
                    unit_start,
                    "expected frame number unit `mm`, `cm`, `m`, `ms`, or `s`",
                )
            })?;
        let value = unit
            .convert(&self.parser.source[start..unit_start])
            .ok_or_else(|| self.parser.error(start, "frame number is unrepresentable"))?;
        Ok(Expression::number(
            unit.dimension,
            Operand::Constant(FrameValue::Number(value)),
        ))
    }

    fn step(&mut self, start: usize) -> Result<(), Diagnostic> {
        if self.parser.frames.steps == MAX_FRAME_STEPS {
            return Err(self.parser.error(
                start,
                format!(
                    "a saber supports at most {MAX_FRAME_STEPS} expression and statement steps"
                ),
            ));
        }
        self.parser.frames.steps += 1;
        Ok(())
    }

    fn register(&mut self, instruction: Instruction) -> Operand {
        self.instructions.push(instruction);
        let register = self.slots;
        self.slots += 1;
        Operand::Register(register)
    }
}
