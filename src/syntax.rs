use std::{collections::HashMap, error::Error, fmt, ops::Range, str};

use crate::{
    BladeColor, BladeMaterial, Geometry, MAX_EMISSION, MeshDefinition, MeshKind, SaberDefinition,
    analysis::Dimension,
    extrusion::{CUBIC_STEPS, MAX_SECTION_POINTS, Section, SectionPoint, append_cubic},
    frame::FrameProgram,
    valid_dimension,
};

mod frame;
mod geometry_scene;
mod geometry_steps;
mod number;
mod static_scene;
mod surface;
pub use geometry_scene::{
    CoordinateProvenance, CoordinateReference, EditableCoordinate, GeometryHalt, GeometryScene,
    PartialGeometry, SceneFrameProgram, SceneHandle, SceneMesh, SceneSection, evaluate_geometry,
    geometry_scene,
};
use geometry_scene::{SceneCapture, ScenePoint};
use geometry_steps::{Bounds, GeometryTrace};
pub use geometry_steps::{GeometryChange, GeometryOperation, GeometryStep, geometry_steps};
use number::ResolveNumber;
use static_scene::{GlobalValue, MeshBudget};

const PROVISIONAL_VERSION: &str = "0.0";

/// The first error found when reading a definition.
#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    /// Zero-based byte offset in the original input.
    pub byte_offset: usize,
    /// One-based line, counting LF, CRLF, and CR as line endings.
    pub line: usize,
    /// One-based column in Unicode scalar values, excluding a leading BOM.
    pub column: usize,
}

impl Diagnostic {
    pub(crate) fn at(prefix: &str, message: String) -> Self {
        let mut location = SourceLocation::new();
        location.advance(prefix.strip_prefix('\u{feff}').unwrap_or(prefix));
        Self {
            message,
            byte_offset: prefix.len(),
            line: location.line,
            column: location.column,
        }
    }
}

struct SourceLocation {
    line: usize,
    column: usize,
    after_cr: bool,
}

impl SourceLocation {
    fn new() -> Self {
        Self {
            line: 1,
            column: 1,
            after_cr: false,
        }
    }

    fn advance(&mut self, source: &str) {
        for ch in source.chars() {
            match ch {
                '\r' => {
                    self.line += 1;
                    self.column = 1;
                }
                '\n' if self.after_cr => {}
                '\n' => {
                    self.line += 1;
                    self.column = 1;
                }
                _ => self.column += 1,
            }
            self.after_cr = ch == '\r';
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl Error for Diagnostic {}

/// Reads and validates a complete UTF-8 definition supplied by the caller.
/// The returned definition owns its data independently of the input bytes.
pub fn open(bytes: &[u8]) -> Result<SaberDefinition, Diagnostic> {
    parser(bytes)?.definition()
}

fn parser(bytes: &[u8]) -> Result<Parser<'_>, Diagnostic> {
    let source = str::from_utf8(bytes).map_err(|error| {
        let prefix = str::from_utf8(&bytes[..error.valid_up_to()]).expect("valid UTF-8 prefix");
        Diagnostic::at(prefix, "input is not valid UTF-8".into())
    })?;
    let offset = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    Ok(Parser {
        source,
        offset,
        geometry_trace: None,
        scene: None,
    })
}

struct Parser<'a> {
    source: &'a str,
    offset: usize,
    geometry_trace: Option<GeometryTrace<'a>>,
    scene: Option<SceneCapture<'a>>,
}

impl<'a> Parser<'a> {
    fn definition(&mut self) -> Result<SaberDefinition, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let has_version = self.take_word() == "saber";
        if has_version {
            self.begin_operation(start, "saber", None);
            self.skip_trivia();
            let version_start = self.offset;
            let version =
                self.take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_'));
            if version != PROVISIONAL_VERSION {
                return Err(self.error(
                    version_start,
                    format!("expected the provisional language version `{PROVISIONAL_VERSION}`"),
                ));
            }
            self.end_operation();
        } else {
            self.offset = start;
        }

        let mut has_blade = false;
        let mut has_grip = false;
        let mut has_trail = false;
        let mut frame = None;
        let mut globals = HashMap::new();
        let mut meshes = Vec::new();
        let mut budget = MeshBudget::default();
        self.skip_trivia();
        while !self.rest().is_empty() {
            let start = self.offset;
            let statement = self.take_word();
            if !statement.is_empty() {
                self.begin_operation(start, statement, None);
            }
            match statement {
                "let" => {
                    let (name, name_start) = self.identifier()?;
                    if globals.contains_key(name) {
                        return Err(self.error(name_start, format!("duplicate name `{name}`")));
                    }
                    self.punctuation('=')?;
                    let value = self.global_value(&globals, name_start..name_start + name.len())?;
                    globals.insert(name, value);
                }
                "blade" if !has_blade => {
                    self.punctuation('{')?;
                    self.skip_trivia();
                    let body_start = self.offset;
                    let named = matches!(self.take_word(), "let" | "delete")
                        || self.source[body_start..].starts_with('}');
                    self.offset = body_start;
                    if named {
                        let before_blade = meshes.len();
                        self.named_block(MeshKind::Blade, &globals, &mut budget, &mut meshes)?;
                        if meshes.len() == before_blade {
                            return Err(self.error(body_start, "blade must contain a visible mesh"));
                        }
                    } else {
                        if !has_version {
                            return Err(
                                self.error(start, "expected `saber 0.0` before a box blade")
                            );
                        }
                        let (mesh, span) = self.box_part("blade", MeshKind::Blade)?;
                        self.reserve_mesh(&mut budget, start, mesh.geometry.vertex_count())?;
                        self.record_new_mesh(span, "box", "blade", &mesh);
                        meshes.push(mesh);
                        self.record_scene_meshes(&meshes, None);
                    }
                    has_blade = true;
                }
                "handle" if !has_grip => {
                    self.punctuation('{')?;
                    let (mesh, span) = self.box_part("handle", MeshKind::Grip)?;
                    self.reserve_mesh(&mut budget, start, mesh.geometry.vertex_count())?;
                    self.record_new_mesh(span, "box", "handle", &mesh);
                    meshes.push(mesh);
                    self.record_scene_meshes(&meshes, None);
                    has_grip = true;
                }
                "grip" if !has_grip => {
                    self.punctuation('{')?;
                    self.named_block(MeshKind::Grip, &globals, &mut budget, &mut meshes)?;
                    has_grip = true;
                }
                "trail" if !has_trail => {
                    self.punctuation('{')?;
                    self.punctuation('}')?;
                    has_trail = true;
                }
                "on" => {
                    self.word("frame")?;
                    if frame.is_some() {
                        return Err(self.error(start, "duplicate `on frame` block"));
                    }
                    let instructions = self.frame_block(&meshes, &globals)?;
                    self.record_scene_frame(&meshes, &instructions);
                    frame = Some(instructions);
                }
                name @ ("blade" | "handle" | "grip" | "trail") => {
                    return Err(self.error(start, format!("duplicate `{name}` block")));
                }
                _ if !has_blade => {
                    return Err(self.error(
                        start,
                        "expected `let`, `blade`, `handle`, `grip`, `trail`, or `on frame`",
                    ));
                }
                _ => return Err(self.error(start, "expected the end of the definition")),
            }
            self.end_operation();
            self.skip_trivia();
        }
        if !has_blade {
            return Err(self.error(self.offset, "expected `blade`"));
        }
        let frame = frame
            .filter(|instructions| {
                instructions
                    .iter()
                    .any(|op| matches!(op, crate::frame::Instruction::Color { .. }))
            })
            .map(|instructions| FrameProgram::compile(meshes.len(), &instructions));
        Ok(SaberDefinition { meshes, frame })
    }

    fn box_part(
        &mut self,
        part_name: &'a str,
        kind: MeshKind,
    ) -> Result<(MeshDefinition, Range<usize>), Diagnostic> {
        let mut size_meters = None;
        let mut material = None;
        let (size_meters, box_span) = loop {
            self.skip_trivia();
            let start = self.offset;
            if self.consume('}') {
                break size_meters.ok_or_else(|| self.error(start, "expected `box`"))?;
            }
            let statement = self.take_word();
            if !statement.is_empty() {
                self.begin_operation(start, statement, Some((kind, part_name)));
            }
            match statement {
                "box" if size_meters.is_none() => {
                    size_meters = Some((self.box_size()?, start..self.offset));
                }
                "material" if material.is_none() => {
                    material = Some(self.material()?);
                }
                name @ ("box" | "material") => {
                    return Err(self.error(start, format!("duplicate {part_name} block `{name}`")));
                }
                _ if size_meters.is_none() => {
                    return Err(self.error(start, "expected `box` or `material`"));
                }
                _ => return Err(self.error(start, "expected `}` or `material`")),
            }
            self.end_operation();
        };
        let mesh = MeshDefinition::new(
            part_name,
            kind,
            Geometry::LegacyBox(size_meters),
            material.unwrap_or_default(),
        );
        self.begin_operation(box_span.start, "box", Some((kind, part_name)));
        Ok((mesh, box_span))
    }

    fn section_path(
        &mut self,
        path_start: usize,
        target: (MeshKind, &'a str),
        meshes: &[MeshDefinition],
        resolve: &ResolveNumber<'_>,
    ) -> Result<Section, Diagnostic> {
        let mut handles = Vec::new();
        let point = self.section_point(resolve)?;
        let mut section = vec![SectionPoint {
            position: point.position_m,
            smooth: false,
        }];
        self.record_scene_section(meshes, &section, false, &mut handles, [("start", point)]);
        let mut bounds = self
            .geometry_trace
            .as_ref()
            .map(|_| Bounds::new(section[0].position));
        if let Some(bounds) = bounds {
            self.record_geometry(path_start, "path2", target, bounds.section(1, false));
        }
        loop {
            self.skip_trivia();
            if !self.consume('.') {
                return Err(self.error(self.offset, "expected `.lineTo`, `.cubicTo`, or `.close`"));
            }
            let (method, start) = self.operation_method(Some(target))?;
            let previous_points = section.len();
            match method {
                "lineTo" if section.len() < MAX_SECTION_POINTS => {
                    let point = self.section_point(resolve)?;
                    section.push(SectionPoint {
                        position: point.position_m,
                        smooth: false,
                    });
                    self.record_scene_section(
                        meshes,
                        &section,
                        false,
                        &mut handles,
                        [("end", point)],
                    );
                }
                "cubicTo" if section.len() + CUBIC_STEPS <= MAX_SECTION_POINTS => {
                    self.punctuation('(')?;
                    let control1 = self.named_section_point("control1", resolve)?;
                    self.punctuation(',')?;
                    let control2 = self.named_section_point("control2", resolve)?;
                    self.punctuation(',')?;
                    let end = self.named_section_point("end", resolve)?;
                    self.punctuation(')')?;
                    append_cubic(
                        &mut section,
                        [control1.position_m, control2.position_m, end.position_m],
                    );
                    self.record_scene_section(
                        meshes,
                        &section,
                        false,
                        &mut handles,
                        [("control1", control1), ("control2", control2), ("end", end)],
                    );
                }
                "close" => {
                    self.punctuation('(')?;
                    self.punctuation(')')?;
                    let section = Section::new(section).ok_or_else(|| {
                        if let Some(trace) = &mut self.geometry_trace {
                            trace.failure_path = Some(target);
                        }
                        self.error(path_start, "path2 must enclose a simple section with nonzero area and representable dimensions")
                    })?;
                    self.record_scene_section(meshes, &section.points, true, &mut handles, []);
                    if bounds.is_some() {
                        let bounds =
                            Bounds::from_points(section.points.iter().map(|point| point.position));
                        self.record_geometry(
                            start,
                            method,
                            target,
                            bounds.section(section.points.len(), true),
                        );
                    }
                    return Ok(section);
                }
                "lineTo" | "cubicTo" => {
                    return Err(self.error(
                        start,
                        format!("path2 supports at most {MAX_SECTION_POINTS} sampled points"),
                    ));
                }
                _ => return Err(self.error(start, "expected `lineTo`, `cubicTo`, or `close`")),
            }
            if let Some(bounds) = &mut bounds {
                bounds.extend(
                    section[previous_points..]
                        .iter()
                        .map(|point| point.position),
                );
                self.record_geometry(start, method, target, bounds.section(section.len(), false));
            }
        }
    }

    fn named_section_point(
        &mut self,
        role: &str,
        resolve: &ResolveNumber<'_>,
    ) -> Result<ScenePoint, Diagnostic> {
        self.word(role)?;
        let role_span = self.offset - role.len()..self.offset;
        self.punctuation('=')?;
        let mut point = self.section_point(resolve)?;
        point.role_span = Some(role_span);
        Ok(point)
    }

    fn section_point(&mut self, resolve: &ResolveNumber<'_>) -> Result<ScenePoint, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        self.punctuation('(')?;
        let (x, x_source) = self.section_coordinate(resolve)?;
        self.punctuation(',')?;
        let (y, y_source) = self.section_coordinate(resolve)?;
        self.punctuation(')')?;
        Ok(ScenePoint {
            position_m: [x, y],
            argument_span: start..self.offset,
            role_span: None,
            provenance: [x_source, y_source],
        })
    }

    fn section_coordinate(
        &mut self,
        resolve: &ResolveNumber<'_>,
    ) -> Result<(f32, CoordinateProvenance), Diagnostic> {
        let parsed = self.number_expression(resolve)?;
        let start = parsed.provenance.expression_span.start;
        if parsed.number.dimension != Dimension::Length {
            return Err(self.error(start, "section coordinate requires a length"));
        }
        let value = parsed.number.value;
        let meters = value as f32;
        if !meters.is_finite() || (meters == 0.0 && value != 0.0) {
            return Err(self.error(start, "section coordinate must be representable in meters"));
        }
        Ok((meters, parsed.provenance))
    }

    fn end_scale(&mut self) -> Result<f32, Diagnostic> {
        let start = self.offset;
        let expected = "expected a unitless decimal endScale";
        let (integer, fraction) = self
            .decimal_digits()
            .ok_or_else(|| self.error(start, expected))?;
        let rest = self.rest();
        if !rest.starts_with("//")
            && rest
                .chars()
                .next()
                .is_some_and(|ch| ch != ')' && !ch.is_ascii_whitespace())
        {
            return Err(self.error(start, expected));
        }
        let out_of_range = || self.error(start, "endScale must be greater than 0 and at most 1");
        match integer.trim_start_matches('0') {
            "" => {}
            "1" if fraction.bytes().all(|byte| byte == b'0') => {}
            _ => return Err(out_of_range()),
        }
        let scale = self.source[start..self.offset]
            .parse::<f32>()
            .map_err(|_| out_of_range())?;
        if scale == 0.0 {
            return Err(out_of_range());
        }
        Ok(scale)
    }

    fn box_size(&mut self) -> Result<[f32; 3], Diagnostic> {
        self.punctuation('{')?;
        self.word("size")?;
        self.punctuation('=')?;
        self.punctuation('(')?;
        let width = self.length('X')?;
        self.punctuation(',')?;
        let depth = self.length('Y')?;
        self.punctuation(',')?;
        let length = self.length('Z')?;
        self.punctuation(')')?;
        self.punctuation('}')?;
        Ok([width, depth, length])
    }

    fn material(&mut self) -> Result<BladeMaterial, Diagnostic> {
        self.punctuation('{')?;
        let mut color = None;
        let mut emission = None;
        loop {
            self.skip_trivia();
            if self.consume('}') {
                break;
            }
            let start = self.offset;
            match self.take_word() {
                "color" if color.is_none() => {
                    self.punctuation('=')?;
                    color = Some(self.color()?);
                }
                "emission" if emission.is_none() => {
                    self.punctuation('=')?;
                    emission = Some(self.emission('}')?);
                }
                name @ ("color" | "emission") => {
                    return Err(self.error(start, format!("duplicate material property `{name}`")));
                }
                _ => return Err(self.error(start, "expected `color`, `emission`, or `}`")),
            }
        }
        let default = BladeMaterial::default();
        Ok(BladeMaterial {
            color: color.unwrap_or(default.color),
            emission: emission.unwrap_or(default.emission),
        })
    }

    fn color(&mut self) -> Result<BladeColor, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        if self.consume('#') {
            let digits = self.take_word();
            if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(self.error(start, "expected an sRGB color in `#RRGGBB` form"));
            }
            let [_, red, green, blue] = u32::from_str_radix(digits, 16)
                .expect("six hexadecimal digits")
                .to_be_bytes();
            return Ok(BladeColor::FixedSrgb([red, green, blue]));
        }

        if self.take_word() != "context" {
            return Err(self.error(start, "expected `context.playerColor` or `#RRGGBB`"));
        }
        self.punctuation('.')?;
        self.word("playerColor")?;
        Ok(BladeColor::PlayerColor)
    }

    fn emission(&mut self, end: char) -> Result<f32, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let expected = "expected a nonnegative decimal emission multiplier";
        let (integer, fraction) = self
            .decimal_digits()
            .ok_or_else(|| self.error(start, expected))?;
        let rest = self.rest();
        if !rest.starts_with("//")
            && rest
                .chars()
                .next()
                .is_some_and(|ch| ch != end && !ch.is_ascii_whitespace())
        {
            return Err(self.error(start, expected));
        }

        // Check the decimal bound before converting to float so rounding cannot admit values above it.
        let out_of_range = || {
            self.error(
                start,
                format!("emission must be between 0 and {MAX_EMISSION}"),
            )
        };
        let integer = integer.parse::<u32>().map_err(|_| out_of_range())?;
        if integer > MAX_EMISSION
            || (integer == MAX_EMISSION && fraction.bytes().any(|byte| byte != b'0'))
        {
            return Err(out_of_range());
        }
        self.source[start..self.offset]
            .parse()
            .map_err(|_| self.error(start, "invalid emission multiplier"))
    }

    fn length(&mut self, axis: char) -> Result<f32, Diagnostic> {
        self.dimension(axis, matches!(axis, 'X' | 'Y'))
    }

    fn dimension(&mut self, axis: char, centered: bool) -> Result<f32, Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let meters = self.meters()? as f32;
        if !valid_dimension(meters, centered) {
            return Err(self.error(
                start,
                format!("{axis} dimension must be positive and representable in meters"),
            ));
        }
        Ok(meters)
    }

    fn meters(&mut self) -> Result<f64, Diagnostic> {
        let start = self.offset;
        if !self.consume('-') {
            self.consume('+');
        }
        if self.decimal_digits().is_none() {
            return Err(self.error(start, "expected a decimal dimension"));
        }
        let unit_start = self.offset;
        let unit = self.take_while(|ch| ch.is_ascii_alphabetic());
        let units_per_meter = match unit {
            "mm" => 1000.0,
            "cm" => 100.0,
            "m" => 1.0,
            _ => return Err(self.error(unit_start, "expected a length unit (`mm`, `cm`, or `m`)")),
        };
        let value = self.source[start..unit_start]
            .parse::<f64>()
            .map_err(|_| self.error(start, "invalid decimal dimension"))?;
        Ok(value / units_per_meter)
    }

    fn signed_length(&mut self, start: usize, message: &str) -> Result<f32, Diagnostic> {
        let value = self.meters()?;
        let meters = value as f32;
        if !meters.is_finite() || (meters == 0.0 && value != 0.0) {
            return Err(self.error(start, message));
        }
        Ok(meters)
    }

    fn decimal_digits(&mut self) -> Option<(&'a str, &'a str)> {
        let integer = self.take_while(|ch| ch.is_ascii_digit());
        if integer.is_empty() {
            return None;
        }
        if self.consume('.') {
            let fraction = self.take_while(|ch| ch.is_ascii_digit());
            return (!fraction.is_empty()).then_some((integer, fraction));
        }
        Some((integer, ""))
    }

    fn identifier(&mut self) -> Result<(&'a str, usize), Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let word = self.take_word();
        if word
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
        {
            Ok((word, start))
        } else {
            Err(self.error(start, "expected an identifier"))
        }
    }

    fn operation_method(
        &mut self,
        target: Option<(MeshKind, &'a str)>,
    ) -> Result<(&'a str, usize), Diagnostic> {
        let dot_end = self.offset;
        self.begin_operation(dot_end, "", target);
        let (method, start) = self.identifier()?;
        self.mark_method(dot_end, start, method, target);
        Ok((method, start))
    }

    fn mark_method(
        &mut self,
        dot_end: usize,
        start: usize,
        method: &'a str,
        target: Option<(MeshKind, &'a str)>,
    ) {
        let starts_statement = if matches!(method, "let" | "delete") {
            let end = self.offset;
            self.skip_trivia();
            let has_name = self
                .rest()
                .as_bytes()
                .first()
                .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_');
            self.offset = end;
            has_name || self.source[dot_end..start].contains(['\r', '\n'])
        } else {
            false
        };
        if method.is_empty() || starts_statement {
            self.begin_operation(dot_end, "", target);
        } else {
            self.begin_operation(start, method, target);
        }
    }

    fn word(&mut self, expected: &str) -> Result<(), Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let word = self.take_word();
        if word == expected {
            Ok(())
        } else {
            Err(self.error(start, format!("expected `{expected}`")))
        }
    }

    fn take_word(&mut self) -> &'a str {
        self.take_while(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    }

    fn punctuation(&mut self, expected: char) -> Result<(), Diagnostic> {
        self.skip_trivia();
        if self.consume(expected) {
            Ok(())
        } else {
            Err(self.error(self.offset, format!("expected `{expected}`")))
        }
    }

    fn skip_trivia(&mut self) {
        loop {
            self.take_while(|ch| ch.is_ascii_whitespace());
            if !self.rest().starts_with("//") {
                break;
            }
            self.offset += self.rest().find(['\r', '\n']).unwrap_or(self.rest().len());
        }
    }

    fn consume(&mut self, ch: char) -> bool {
        if self.rest().starts_with(ch) {
            self.offset += ch.len_utf8();
            true
        } else {
            false
        }
    }

    fn take_while(&mut self, mut predicate: impl FnMut(char) -> bool) -> &'a str {
        let start = self.offset;
        let rest = self.rest();
        self.offset += rest.find(|ch| !predicate(ch)).unwrap_or(rest.len());
        &self.source[start..self.offset]
    }

    fn rest(&self) -> &'a str {
        &self.source[self.offset..]
    }

    fn error(&self, offset: usize, message: impl Into<String>) -> Diagnostic {
        Diagnostic::at(&self.source[..offset], message.into())
    }
}
