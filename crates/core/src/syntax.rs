use std::{collections::HashMap, error::Error, fmt, ops::Range, str};

use scriptsaber_geometry::{Section, SectionPoint, append_cubic};
use scriptsaber_model::{
    BladeColor, Dimension, MAX_EMISSION, MAX_SECTION_POINTS, MeshDefinition, MeshKind,
    SaberAdjustments, SaberDefinition,
    catalog::{CUBIC_SEGMENTS, ParameterHint},
    valid_dimension,
};
mod adjustment;
pub(crate) use adjustment::{
    ADJUSTMENT_FIELDS, ParameterAdjustment, adjusted_parameter_values, recover_adjustment_entry,
};
mod frame;
pub(crate) use frame::frame_reserved;
mod geometry_scene;
mod geometry_steps;
mod number;
mod parameter;
mod static_scene;
mod surface;
mod trail;
use frame::FrameSource;
pub use geometry_scene::{
    CoordinateProvenance, CoordinateReference, EditableCoordinate, GeometryHalt, GeometryScene,
    PartialGeometry, SceneFrameProgram, SceneHandle, SceneMesh, SceneSection, SectionPlane,
    evaluate_geometry, geometry_scene,
};
use geometry_scene::{SceneCapture, ScenePoint};
use geometry_steps::{Bounds, GeometryTrace};
pub use geometry_steps::{
    GeometryChange, GeometryOperation, GeometryStep, MaterialReference, SceneMaterial,
    TextureReference, geometry_steps,
};
use number::ResolveNumber;
pub(crate) use parameter::parameter_at;
use static_scene::{GlobalValue, LocalValue, MeshBudget};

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
    explicit_end: Option<usize>,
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
            explicit_end: None,
        }
    }

    pub(crate) fn with_span(source: &str, range: Range<usize>, message: impl Into<String>) -> Self {
        let mut diagnostic = Self::at(&source[..range.start], message.into());
        diagnostic.explicit_end = Some(range.end);
        diagnostic
    }

    /// The explicitly identified source span, when available.
    pub fn explicit_span(&self) -> Option<Range<usize>> {
        self.explicit_end.map(|end| self.byte_offset..end)
    }
}

#[derive(Clone, Copy)]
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
    open_with_parameters(bytes, &[])
}

/// Opens a definition with positional parameter values.
/// Missing values and NaN use the file adjustment or the declared default.
pub fn open_with_parameters(
    bytes: &[u8],
    overrides: &[f64],
) -> Result<SaberDefinition, Diagnostic> {
    parser(bytes)?.definition_with_parameters(overrides)
}

fn parser(bytes: &[u8]) -> Result<Parser<'_>, Diagnostic> {
    if bytes.len() > scriptsaber_model::MAX_SOURCE_BYTES {
        return Err(Diagnostic::at(
            "",
            format!(
                "source exceeds the {}-byte limit",
                scriptsaber_model::MAX_SOURCE_BYTES
            ),
        ));
    }
    let source = str::from_utf8(bytes).map_err(|error| {
        let prefix = str::from_utf8(&bytes[..error.valid_up_to()]).expect("valid UTF-8 prefix");
        Diagnostic::at(prefix, "input is not valid UTF-8".into())
    })?;
    let offset = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    Ok(Parser::new(source, offset))
}

struct Parser<'a> {
    source: &'a str,
    offset: usize,
    geometry_trace: Option<GeometryTrace<'a>>,
    scene: Option<SceneCapture<'a>>,
    frames: FrameSource<'a>,
    adjustments: SaberAdjustments,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str, offset: usize) -> Self {
        Self {
            source,
            offset,
            geometry_trace: None,
            scene: None,
            frames: FrameSource::default(),
            adjustments: SaberAdjustments::default(),
        }
    }

    fn definition(&mut self) -> Result<SaberDefinition, Diagnostic> {
        self.definition_with_parameters(&[])
    }

    fn definition_with_parameters(
        &mut self,
        overrides: &[f64],
    ) -> Result<SaberDefinition, Diagnostic> {
        let mut parameters = Vec::new();
        let mut parameter_values = Vec::new();
        let prepared = adjustment::prepare_adjustments(self.source);
        let (adjustment_start, block, mut adjustment_error) = match prepared {
            Some((start, Ok(block))) => (Some(start), block, None),
            Some((start, Err(error))) => (
                Some(start),
                adjustment::AdjustmentBlock::default(),
                Some(error),
            ),
            None => (None, adjustment::AdjustmentBlock::default(), None),
        };
        self.adjustments = block.adjustments;
        self.record_scene_adjustments();
        let mut has_adjust = false;
        let mut has_blade = false;
        let mut has_grip = false;
        let mut has_trail = false;
        let mut metadata_json = None;
        let mut globals = HashMap::new();
        let mut meshes = Vec::new();
        let mut trails = Vec::new();
        let mut budget = MeshBudget::default();
        let result = (|| {
            self.skip_trivia();
            while !self.rest().is_empty() {
                let start = self.offset;
                let statement = self.take_word();
                if !statement.is_empty() {
                    self.begin_operation(start, statement, None);
                }
                match statement {
                    "meta" => {
                        if metadata_json.is_some() {
                            return Err(Diagnostic::with_span(
                                self.source,
                                start..start + statement.len(),
                                "duplicate `meta` block",
                            ));
                        }
                        self.skip_trivia();
                        let object_start = self.offset;
                        let length =
                            crate::metadata::object_prefix(self.rest()).map_err(|error| {
                                Diagnostic::with_span(
                                    self.source,
                                    object_start + error.range.start
                                        ..object_start + error.range.end,
                                    error.message,
                                )
                            })?;
                        self.offset += length;
                        metadata_json = Some(self.source[object_start..self.offset].into());
                    }
                    "param" => {
                        let (name, binding, parameter) = self.parameter(
                            &globals,
                            overrides,
                            &block.parameter_values,
                            parameters.len(),
                        )?;
                        parameter_values.push(binding.number.value);
                        globals.insert(name, GlobalValue::Number(binding));
                        parameters.push(parameter);
                    }
                    "adjust" => {
                        if has_adjust {
                            return Err(Diagnostic::with_span(
                                self.source,
                                start..self.offset,
                                "duplicate `adjust` block",
                            ));
                        }
                        if adjustment_start == Some(start) {
                            if let Some(error) = adjustment_error.take() {
                                return Err(error);
                            }
                            self.offset = block.end;
                        } else {
                            self.adjustment_block()?;
                        }
                        has_adjust = true;
                    }
                    "let" => {
                        let (name, name_start) = self.identifier()?;
                        if globals.contains_key(name) {
                            return Err(self.error(name_start, format!("duplicate name `{name}`")));
                        }
                        self.punctuation('=')?;
                        let value =
                            self.global_value(&globals, start, name, name_start, &meshes)?;
                        globals.insert(name, value);
                    }
                    "blade" if !has_blade => {
                        self.punctuation('{')?;
                        self.skip_trivia();
                        let body_start = self.offset;
                        let before_blade = meshes.len();
                        self.named_block(MeshKind::Blade, &globals, &mut budget, &mut meshes)?;
                        if meshes.len() == before_blade {
                            return Err(self.error(body_start, "blade must contain a visible mesh"));
                        }
                        has_blade = true;
                    }
                    "grip" if !has_grip => {
                        self.punctuation('{')?;
                        self.named_block(MeshKind::Grip, &globals, &mut budget, &mut meshes)?;
                        has_grip = true;
                    }
                    "trail" if !has_trail => {
                        self.punctuation('{')?;
                        self.trail_block(&globals, &meshes, &mut trails)?;
                        has_trail = true;
                    }
                    name @ ("blade" | "grip" | "trail") => {
                        return Err(self.error(start, format!("duplicate `{name}` block")));
                    }
                    _ => {
                        return Err(self.error(
                            start,
                            "expected `let`, `param`, `meta`, `adjust`, `blade`, `grip`, or `trail`",
                        ));
                    }
                }
                self.end_operation();
                self.skip_trivia();
            }
            if overrides.len() > parameters.len() {
                return Err(self.error(self.offset, "too many parameter values"));
            }
            if !has_blade {
                return Err(self.error(self.offset, "expected `blade`"));
            }
            if !has_grip {
                return Err(self.error(self.offset, "expected `grip`"));
            }
            if !has_trail {
                return Err(self.error(self.offset, "expected `trail`"));
            }
            Ok(())
        })();
        let frame = std::mem::take(&mut self.frames).compile(&meshes, &trails);
        self.record_scene_frame(&meshes, &trails, frame.as_ref());
        result?;
        Ok(SaberDefinition::from_validated_parts(
            meshes,
            trails,
            frame,
            parameters,
            parameter_values,
            self.adjustments,
            metadata_json,
        ))
    }

    fn section_path(
        &mut self,
        path_start: usize,
        target: (MeshKind, &'a str),
        meshes: &[MeshDefinition],
        resolve: &ResolveNumber<'_>,
    ) -> Result<LocalValue, Diagnostic> {
        let first_step = self.next_scene_step();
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
                self.mark_scene_open_path(first_step);
                return Ok(LocalValue::OpenPath {
                    points: section,
                    handles,
                });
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
                "cubicTo" => {
                    self.punctuation('(')?;
                    let control1 = self.named_section_point("control1", resolve)?;
                    self.punctuation(',')?;
                    let control2 = self.named_section_point("control2", resolve)?;
                    self.punctuation(',')?;
                    let end = self.named_section_point("end", resolve)?;
                    self.skip_trivia();
                    let segments = if self.consume(',') {
                        self.word("segments")?;
                        self.punctuation('=')?;
                        self.subdivision(CUBIC_SEGMENTS, resolve)?
                    } else {
                        24
                    };
                    self.punctuation(')')?;
                    if section.len() + segments > MAX_SECTION_POINTS {
                        return Err(self.error(
                            start,
                            format!("path2 supports at most {MAX_SECTION_POINTS} sampled points"),
                        ));
                    }
                    append_cubic(
                        &mut section,
                        [control1.position_m, control2.position_m, end.position_m],
                        segments,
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
                            trace.failure_paths.push(target);
                        }
                        self.error(path_start, "path2 must enclose a simple section with nonzero area and representable dimensions")
                    })?;
                    self.record_scene_section(meshes, section.points(), true, &mut handles, []);
                    if bounds.is_some() {
                        let bounds = Bounds::from_points(
                            section.points().iter().map(|point| point.position),
                        );
                        self.record_geometry(
                            start,
                            method,
                            target,
                            bounds.section(section.points().len(), true),
                        );
                    }
                    return Ok(LocalValue::ClosedPath(section));
                }
                "lineTo" => {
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
                .is_some_and(|ch| !matches!(ch, ')' | ',') && !ch.is_ascii_whitespace())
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

    fn emission(&mut self) -> Result<f32, Diagnostic> {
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
                .is_some_and(|ch| ch != ')' && !ch.is_ascii_whitespace())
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
        let rest = self.rest();
        self.offset += rest.len() - without_trivia(rest).len();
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

pub(crate) fn without_trivia(mut source: &str) -> &str {
    loop {
        source = source.trim_start_matches(|ch: char| ch.is_ascii_whitespace());
        if !source.starts_with("//") {
            return source;
        }
        source = &source[source.find(['\r', '\n']).unwrap_or(source.len())..];
    }
}

pub(crate) fn subdivision_error(parameter: &ParameterHint) -> String {
    let bounds = parameter.range.expect("subdivision has integer bounds");
    format!(
        "{} must be an integer in {}..={}",
        parameter.name,
        bounds.min.unwrap(),
        bounds.max.unwrap()
    )
}
