use std::collections::HashMap;

use crate::{
    BladeColor, MeshDefinition, MeshKind, TrailDefinition, TrailKind,
    frame::{GradientStopOperand, Instruction, MAX_FRAME_DEPTH, MAX_FRAME_STEPS, Operand, Target},
};

use super::{Diagnostic, GlobalValue, Parser};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Scalar,
    Length,
    Time,
    Speed,
}

impl Dimension {
    fn divide_by(self, divisor: Self) -> Option<Self> {
        if divisor == Self::Scalar {
            Some(self)
        } else if self == divisor {
            Some(Self::Scalar)
        } else if (self, divisor) == (Self::Length, Self::Time) {
            Some(Self::Speed)
        } else {
            None
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Scalar => "unitless number",
            Self::Length => "length",
            Self::Time => "time",
            Self::Speed => "speed",
        }
    }
}

#[derive(Clone, Copy)]
struct Number {
    dimension: Dimension,
    operand: Operand,
}

impl Number {
    fn constant(self) -> Option<f64> {
        match self.operand {
            Operand::Constant(value) => Some(value),
            Operand::Register(_) => None,
        }
    }
}

struct FrameCompiler<'p, 'a> {
    parser: &'p mut Parser<'a>,
    globals: &'p HashMap<&'a str, GlobalValue>,
    locals: HashMap<&'a str, Number>,
    instructions: Vec<Instruction>,
    numeric_slots: u8,
    steps: usize,
}

impl<'a> Parser<'a> {
    pub(super) fn frame_block(
        &mut self,
        meshes: &[MeshDefinition],
        trails: &[TrailDefinition],
        globals: &HashMap<&'a str, GlobalValue>,
    ) -> Result<Vec<Instruction>, Diagnostic> {
        FrameCompiler {
            parser: self,
            globals,
            locals: HashMap::new(),
            instructions: Vec::new(),
            numeric_slots: 0,
            steps: 0,
        }
        .block(meshes, trails)
    }
}

impl FrameCompiler<'_, '_> {
    fn block(
        mut self,
        meshes: &[MeshDefinition],
        trails: &[TrailDefinition],
    ) -> Result<Vec<Instruction>, Diagnostic> {
        self.parser.punctuation('{')?;
        loop {
            self.parser.skip_trivia();
            if self.parser.consume('}') {
                return Ok(self.instructions);
            }
            let start = self.parser.offset;
            self.step(start)?;
            match self.parser.take_word() {
                "let" => {
                    let previous = self.parser.begin_suboperation(start, "let");
                    let (name, name_start) = self.parser.identifier()?;
                    if name == "saber" {
                        return Err(self
                            .parser
                            .error(name_start, "`saber` is reserved in `on frame`"));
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
                group @ ("blade" | "grip" | "trail") => {
                    self.color_update(group, meshes, trails)?;
                }
                _ => {
                    return Err(self.parser.error(
                        start,
                        "expected `let`, a mesh or trail color update, or `}`",
                    ));
                }
            }
        }
    }

    fn color_update(
        &mut self,
        group: &str,
        meshes: &[MeshDefinition],
        trails: &[TrailDefinition],
    ) -> Result<(), Diagnostic> {
        self.parser.punctuation('.')?;
        let (name, start) = self.parser.identifier()?;
        let (target, trace_target) = if group == "trail" {
            let index = trails
                .iter()
                .position(|trail| trail.name() == name)
                .ok_or_else(|| {
                    self.parser.error(
                        start,
                        format!(
                            "unknown frame target `{group}.{name}`; declare a surviving trail first"
                        ),
                    )
                })?;
            if trails[index].kind() == TrailKind::Stock {
                return Err(self
                    .parser
                    .error(start, "`stock` trails cannot be updated in `on frame`"));
            }
            (Target::Trail(index as u8), None)
        } else {
            let kind = if group == "blade" {
                MeshKind::Blade
            } else {
                MeshKind::Grip
            };
            let index = meshes
                .iter()
                .position(|mesh| mesh.kind() == kind && mesh.name() == name)
                .ok_or_else(|| {
                    self.parser.error(
                        start,
                        format!(
                            "unknown frame target `{group}.{name}`; declare a surviving mesh first"
                        ),
                    )
                })?;
            (Target::Mesh(index as u8), Some((kind, name)))
        };
        self.parser.punctuation('.')?;
        let dot_end = self.parser.offset;
        let previous = self.parser.replace_operation(dot_end, "", trace_target);
        self.parser.skip_trivia();
        let color_start = self.parser.offset;
        let method = self.parser.take_word();
        self.parser
            .mark_method(dot_end, color_start, method, trace_target);
        if method != "color" {
            return Err(self.parser.error(color_start, "expected `color`"));
        }
        self.parser.punctuation('(')?;
        self.parser.skip_trivia();
        let start = self.parser.offset;
        let head = self.parser.take_word();
        self.parser.skip_trivia();
        if head == "gradient" {
            if group != "trail" {
                return Err(self
                    .parser
                    .error(start, "gradients are only supported on trail color updates"));
            }
            let (stops, count) = self.gradient_operands()?;
            self.parser.punctuation(')')?;
            self.parser.restore_operation(previous);
            self.instructions.push(Instruction::Gradient {
                target,
                stops,
                count,
            });
            return Ok(());
        }
        let (from, to, amount) = if head == "mix" && self.parser.consume('(') {
            let color = self.parser.begin_suboperation(start, "mix");
            self.step(start)?;
            let from = self.fixed_color()?;
            self.parser.punctuation(',')?;
            let to = self.fixed_color()?;
            self.parser.punctuation(',')?;
            self.parser.skip_trivia();
            let amount_start = self.parser.offset;
            let amount = self.expression(0)?;
            if amount.dimension != Dimension::Scalar {
                return Err(self
                    .parser
                    .error(amount_start, "mix amount must be a unitless number"));
            }
            self.parser.punctuation(')')?;
            self.parser.restore_operation(color);
            (from, to, amount.operand)
        } else {
            self.parser.offset = start;
            let color = self.fixed_color()?;
            (color, color, Operand::Constant(0.0))
        };
        self.parser.punctuation(')')?;
        self.parser.restore_operation(previous);
        self.instructions.push(Instruction::Color {
            target,
            from,
            to,
            amount,
        });
        Ok(())
    }

    fn fixed_color(&mut self) -> Result<u32, Diagnostic> {
        self.parser.skip_trivia();
        let start = self.parser.offset;
        match self
            .parser
            .named_color(self.globals, |name| self.locals.contains_key(name))?
        {
            BladeColor::FixedSrgb([red, green, blue]) => {
                Ok(u32::from_be_bytes([0, red, green, blue]))
            }
            BladeColor::PlayerColor => Err(self
                .parser
                .error(start, "frame colors must be fixed sRGB colors")),
        }
    }

    fn gradient_operands(&mut self) -> Result<([GradientStopOperand; 4], u8), Diagnostic> {
        self.parser.punctuation('(')?;
        let empty = GradientStopOperand {
            position: Operand::Constant(0.0),
            color: BladeColor::FixedSrgb([0, 0, 0]),
        };
        let mut stops = [empty; 4];
        let mut count = 0usize;
        let mut previous_constant = None;
        loop {
            self.parser.skip_trivia();
            if self.parser.consume(')') {
                break;
            }
            if count == 4 {
                return Err(self
                    .parser
                    .error(self.parser.offset, "`gradient` supports at most 4 stops"));
            }
            let position_start = self.parser.offset;
            let position = self.expression(0)?;
            if position.dimension != Dimension::Scalar {
                return Err(self.parser.error(
                    position_start,
                    "gradient positions must be unitless numbers",
                ));
            }
            if let Some(value) = position.constant() {
                if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                    return Err(self
                        .parser
                        .error(position_start, "gradient positions must be between 0 and 1"));
                }
                if let Some(previous) = previous_constant
                    && value < previous
                {
                    return Err(self
                        .parser
                        .error(position_start, "gradient positions must not decrease"));
                }
                previous_constant = Some(value);
            } else {
                previous_constant = None;
            }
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
            return Err(self
                .parser
                .error(self.parser.offset, "`gradient` requires 2 to 4 stops"));
        }
        Ok((stops, count as u8))
    }

    fn gradient_color(&mut self) -> Result<BladeColor, Diagnostic> {
        self.parser.skip_trivia();
        self.parser
            .named_color(self.globals, |name| self.locals.contains_key(name))
    }

    fn expression(&mut self, depth: usize) -> Result<Number, Diagnostic> {
        self.parser.skip_trivia();
        if depth > MAX_FRAME_DEPTH {
            return Err(self.parser.error(
                self.parser.offset,
                format!("frame expressions support at most {MAX_FRAME_DEPTH} levels of nesting"),
            ));
        }
        let mut value = self.postfix(depth)?;
        loop {
            self.parser.skip_trivia();
            let start = self.parser.offset;
            if !self.parser.consume('/') {
                return Ok(value);
            }
            let previous = self.parser.begin_suboperation(start, "/");
            self.step(start)?;
            self.parser.skip_trivia();
            let divisor_start = self.parser.offset;
            let divisor = self.postfix(depth)?;
            let dimension = value
                .dimension
                .divide_by(divisor.dimension)
                .ok_or_else(|| {
                    self.parser.error(
                        start,
                        format!(
                            "cannot divide {} by {}",
                            value.dimension.label(),
                            divisor.dimension.label()
                        ),
                    )
                })?;
            let divisor = divisor
                .constant()
                .filter(|value| *value > 0.0)
                .ok_or_else(|| {
                    self.parser.error(
                        divisor_start,
                        "division requires a positive constant divisor",
                    )
                })?;
            let operand = match value.operand {
                Operand::Constant(left) => {
                    let result = left / divisor;
                    if !result.is_finite() || (left != 0.0 && result == 0.0) {
                        return Err(self
                            .parser
                            .error(start, "constant division result is unrepresentable"));
                    }
                    Operand::Constant(result)
                }
                Operand::Register(value) => self.register(Instruction::Divide { value, divisor }),
            };
            value = Number { dimension, operand };
            self.parser.restore_operation(previous);
        }
    }

    fn postfix(&mut self, depth: usize) -> Result<Number, Diagnostic> {
        let mut value = self.atom(depth)?;
        loop {
            self.parser.skip_trivia();
            if !self.parser.consume('.') {
                return Ok(value);
            }
            let (method, start) = self.parser.identifier()?;
            let previous = self.parser.begin_suboperation(start, method);
            if method != "clamp" {
                return Err(self
                    .parser
                    .error(start, "expected `clamp` on a frame number"));
            }
            self.step(start)?;
            if value.dimension != Dimension::Scalar {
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
                Operand::Constant(value) => Operand::Constant(value.clamp(min, max)),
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
            .filter(|_| bound.dimension == Dimension::Scalar)
            .ok_or_else(|| {
                self.parser
                    .error(start, "clamp bounds must be unitless constants")
            })
    }

    fn atom(&mut self, depth: usize) -> Result<Number, Diagnostic> {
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
        let (name, _) = self.parser.identifier()?;
        if name == "saber" {
            self.parser.punctuation('.')?;
            self.parser.word("speed")?;
            return Ok(Number {
                dimension: Dimension::Speed,
                operand: self.register(Instruction::Speed),
            });
        }
        if let Some(value) = self.locals.get(name) {
            return Ok(*value);
        }
        if let Some(GlobalValue::Number(binding)) = self.globals.get(name) {
            let dimension = match binding.number.dimension {
                crate::Dimension::Scalar => Some(Dimension::Scalar),
                crate::Dimension::Length => Some(Dimension::Length),
                crate::Dimension::Time => Some(Dimension::Time),
                crate::Dimension::Speed => Some(Dimension::Speed),
                crate::Dimension::Angle => None,
            };
            if let Some(dimension) = dimension {
                return Ok(Number {
                    dimension,
                    operand: Operand::Constant(binding.number.value),
                });
            }
        }
        Err(self
            .parser
            .error(start, format!("unknown frame number `{name}`")))
    }

    fn literal(&mut self, start: usize) -> Result<Number, Diagnostic> {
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
        let (dimension, units_per_base_unit) =
            match self.parser.take_while(|ch| ch.is_ascii_alphabetic()) {
                "" => (Dimension::Scalar, 1.0),
                "m" => (Dimension::Length, 1.0),
                "cm" => (Dimension::Length, 100.0),
                "mm" => (Dimension::Length, 1000.0),
                "s" => (Dimension::Time, 1.0),
                "ms" => (Dimension::Time, 1000.0),
                _ => {
                    return Err(self.parser.error(
                        unit_start,
                        "expected frame number unit `mm`, `cm`, `m`, `ms`, or `s`",
                    ));
                }
            };
        let digits = &self.parser.source[start..unit_start];
        let value = digits
            .parse::<f64>()
            .map_err(|_| self.parser.error(start, "invalid frame number"))?
            / units_per_base_unit;
        if !value.is_finite()
            || (value == 0.0 && digits.bytes().any(|byte| matches!(byte, b'1'..=b'9')))
        {
            return Err(self.parser.error(start, "frame number is unrepresentable"));
        }
        Ok(Number {
            dimension,
            operand: Operand::Constant(value),
        })
    }

    fn step(&mut self, start: usize) -> Result<(), Diagnostic> {
        if self.steps == MAX_FRAME_STEPS {
            return Err(self.parser.error(start, format!("an `on frame` block supports at most {MAX_FRAME_STEPS} expression and statement steps")));
        }
        self.steps += 1;
        Ok(())
    }

    fn register(&mut self, instruction: Instruction) -> Operand {
        self.instructions.push(instruction);
        let register = self.numeric_slots;
        self.numeric_slots += 1;
        Operand::Register(register)
    }
}
