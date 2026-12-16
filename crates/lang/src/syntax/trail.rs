use scriptsaber_abi::MAX_GRADIENT_STOPS;
use std::collections::HashMap;

use scriptsaber_model::catalog::{MAX_TRAIL_DURATION_S, MAX_TRAIL_WIDTH_M};
use scriptsaber_model::{
    BladeColor, Dimension, FramePart, GradientStop, MAX_EMISSION, MAX_TRAILS, MeshDefinition,
    TrailBlend, TrailColor, TrailDefinition, TrailKind,
};

use super::{
    Diagnostic, GeometryChange, Parser,
    number::{Number, ResolveNumber},
    static_scene::GlobalValue,
};

/// 定数位置は描画用の単精度に丸める前に比較する。
pub fn check_gradient_position(previous: Option<f64>, value: f64) -> Result<(), &'static str> {
    if !(0.0..=1.0).contains(&value) {
        Err("gradient positions must be between 0 and 1")
    } else if previous.is_some_and(|previous| value < previous) {
        Err("gradient positions must not decrease")
    } else {
        Ok(())
    }
}

const DEFAULT_TRAIL_DURATION: f32 = 0.15;

/// The named trail parameters before defaults and validation are applied.
#[derive(Default)]
struct TrailArguments {
    bottom: Option<f32>,
    top: Option<f32>,
    z: Option<f32>,
    width: Option<f32>,
}

#[derive(Default)]
struct SharedArguments {
    duration: Option<f32>,
    opacity: Option<f32>,
    color: Option<TrailColor>,
    emission: Option<f32>,
    blend: Option<TrailBlend>,
}

impl<'a> Parser<'a> {
    pub(super) fn trail_block(
        &mut self,
        globals: &HashMap<&'a str, GlobalValue>,
        meshes: &[MeshDefinition],
        trails: &mut Vec<TrailDefinition>,
    ) -> Result<(), Diagnostic> {
        let mut live: HashMap<&'a str, TrailKind> = HashMap::new();
        let mut has_stock = false;
        loop {
            self.skip_trivia();
            if self.consume('}') {
                return Ok(());
            }
            let start = self.offset;
            self.end_operation();
            match self.take_word() {
                "event" => self.event_declaration(
                    FramePart::Trail,
                    globals,
                    None,
                    |name| live.contains_key(name),
                    start,
                )?,
                "let" => {
                    self.begin_operation(start, "let", None);
                    let (name, name_start) = self.identifier()?;
                    if live.contains_key(name) || self.frames.has_event(FramePart::Trail, name) {
                        return Err(self.error(name_start, format!("duplicate name `{name}`")));
                    }
                    self.punctuation('=')?;
                    let mut trail = self.trail_value(name, globals)?;
                    if trail.kind() == TrailKind::Stock && has_stock {
                        return Err(
                            self.error(name_start, "a hand can bind only one `stock` trail")
                        );
                    }
                    if trails.len() == MAX_TRAILS {
                        return Err(self.error(
                            name_start,
                            format!("a saber supports at most {MAX_TRAILS} live trails"),
                        ));
                    }
                    self.adjust_trail(&mut trail, name_start)?;
                    let value_end = self.offset;
                    self.skip_trivia();
                    if self.consume('.') {
                        let (method, at) = self.identifier()?;
                        if method != "onFrame" {
                            return Err(self.error(at, "expected `.onFrame`"));
                        }
                        self.frame_handler(FramePart::Trail, name, globals, None, at)?;
                    } else {
                        self.offset = value_end;
                    }
                    has_stock |= trail.kind() == TrailKind::Stock;
                    let change = GeometryChange::Trail {
                        kind: trail.kind(),
                        duration_s: trail.duration_s(),
                        opacity: trail.opacity(),
                    };
                    live.insert(name, trail.kind());
                    trails.push(trail);
                    self.record_trail(start, "let", name, change, meshes, trails);
                    self.end_operation();
                }
                "delete" => {
                    self.begin_operation(start, "delete", None);
                    let (name, name_start) = self.identifier()?;
                    let Some(kind) = live.remove(name) else {
                        return Err(self.error(name_start, format!("unknown trail `{name}`")));
                    };
                    has_stock &= kind != TrailKind::Stock;
                    let index = trails
                        .iter()
                        .position(|trail| trail.name() == name)
                        .expect("live trail binding refers to a live trail");
                    trails.remove(index);
                    self.frames.delete_handler(FramePart::Trail, name);
                    self.record_trail(
                        start,
                        "delete",
                        name,
                        GeometryChange::TrailDeleted,
                        meshes,
                        trails,
                    );
                    self.end_operation();
                }
                _ => return Err(self.error(start, "expected `event`, `let`, `delete`, or `}`")),
            }
        }
    }

    fn adjust_trail(&self, trail: &mut TrailDefinition, at: usize) -> Result<(), Diagnostic> {
        let adjust = self.adjustments;
        let collapsed = adjust.length == 0.0
            || adjust.trail_length == 0.0
            || (trail.kind == TrailKind::Line && adjust.thickness == 0.0);
        trail.emission = (trail.emission * adjust.trail_emission).min(MAX_EMISSION as f32);
        trail.visible = adjust.show_trail
            && !collapsed
            && adjust.trail_opacity != 0.0
            && !(trail.blend == TrailBlend::Additive && trail.emission == 0.0);
        if let Some(color) = adjust.trail_color {
            trail.color = TrailColor::Solid(BladeColor::FixedSrgb(color));
            trail.has_color_override = true;
        }
        if trail.kind != TrailKind::Stock {
            trail.bottom *= adjust.length;
            trail.top *= adjust.length;
            trail.z *= adjust.length;
            trail.width = (trail.width * adjust.thickness).min(MAX_TRAIL_WIDTH_M as f32);
            trail.duration =
                (trail.duration * adjust.trail_length).min(MAX_TRAIL_DURATION_S as f32);
            trail.opacity = (trail.opacity * adjust.trail_opacity).min(1.0);
            if ![
                trail.bottom,
                trail.top,
                trail.z,
                trail.width,
                trail.duration,
            ]
            .into_iter()
            .all(f32::is_finite)
                || (!collapsed
                    && (trail.kind == TrailKind::Plane && trail.bottom >= trail.top
                        || trail.kind == TrailKind::Line && trail.width == 0.0
                        || trail.duration == 0.0))
            {
                return Err(self.error(at, "adjust makes the trail unrepresentable"));
            }
        }
        Ok(())
    }

    fn trail_value(
        &mut self,
        name: &'a str,
        globals: &HashMap<&'a str, GlobalValue>,
    ) -> Result<TrailDefinition, Diagnostic> {
        let (constructor, start) = self.identifier()?;
        let value_end = self.offset;
        self.skip_trivia();
        if constructor == "stock" {
            if self.rest().starts_with('.') {
                return Err(self.error(start, "`stock` is a constant and cannot be chained"));
            }
            if self.rest().starts_with('(') {
                return Err(self.error(start, "`stock` takes no arguments"));
            }
            self.offset = value_end;
            return Ok(TrailDefinition {
                name: name.into(),
                kind: TrailKind::Stock,
                bottom: 0.0,
                top: 0.0,
                z: 0.0,
                width: 0.0,
                duration: DEFAULT_TRAIL_DURATION,
                opacity: 1.0,
                color: TrailColor::Solid(BladeColor::PlayerColor),
                emission: 1.0,
                blend: TrailBlend::Additive,
                visible: true,
                has_color_override: false,
            });
        }
        let resolve = |name: &str| match globals.get(name) {
            Some(GlobalValue::Number(binding)) => Some(binding),
            _ => None,
        };
        if !self.rest().starts_with('(') {
            return Err(self.error(start, "expected `stock`, `plane(...)`, or `line(...)`"));
        }
        match constructor {
            "plane" => {
                let (arguments, shared) =
                    self.trail_arguments(TrailKind::Plane, &resolve, globals)?;
                let bottom = arguments.bottom.expect("plane validation requires bottom");
                let top = arguments.top.expect("plane validation requires top");
                if top <= bottom {
                    return Err(self.error(start, "`plane` requires `top > bottom`"));
                }
                Ok(TrailDefinition {
                    name: name.into(),
                    kind: TrailKind::Plane,
                    bottom,
                    top,
                    z: 0.0,
                    width: 0.0,
                    duration: shared.duration.unwrap_or(DEFAULT_TRAIL_DURATION),
                    opacity: shared.opacity.unwrap_or(1.0),
                    color: shared
                        .color
                        .unwrap_or(TrailColor::Solid(BladeColor::PlayerColor)),
                    emission: shared.emission.unwrap_or(1.0),
                    blend: shared.blend.unwrap_or(TrailBlend::Additive),
                    visible: true,
                    has_color_override: false,
                })
            }
            "line" => {
                let (arguments, shared) =
                    self.trail_arguments(TrailKind::Line, &resolve, globals)?;
                let z = arguments.z.expect("line validation requires z");
                let width = arguments.width.expect("line validation requires width");
                Ok(TrailDefinition {
                    name: name.into(),
                    kind: TrailKind::Line,
                    bottom: 0.0,
                    top: 0.0,
                    z,
                    width,
                    duration: shared.duration.unwrap_or(DEFAULT_TRAIL_DURATION),
                    opacity: shared.opacity.unwrap_or(1.0),
                    color: shared
                        .color
                        .unwrap_or(TrailColor::Solid(BladeColor::PlayerColor)),
                    emission: shared.emission.unwrap_or(1.0),
                    blend: shared.blend.unwrap_or(TrailBlend::Additive),
                    visible: true,
                    has_color_override: false,
                })
            }
            _ => Err(self.error(start, "expected `stock`, `plane(...)`, or `line(...)`")),
        }
    }

    fn trail_arguments(
        &mut self,
        kind: TrailKind,
        resolve: &ResolveNumber<'_>,
        globals: &HashMap<&'a str, GlobalValue>,
    ) -> Result<(TrailArguments, SharedArguments), Diagnostic> {
        let mut arguments = TrailArguments::default();
        let mut shared = SharedArguments::default();
        let mut seen: Vec<&'a str> = Vec::new();
        self.punctuation('(')?;
        self.skip_trivia();
        if self.consume(')') {
            return Err(self.error(self.offset, "missing required trail arguments"));
        }
        loop {
            let (argument, start) = self.identifier()?;
            if seen.contains(&argument) {
                return Err(self.error(start, format!("duplicate argument `{argument}`")));
            }
            seen.push(argument);
            self.punctuation('=')?;
            self.skip_trivia();
            let value_start = self.offset;
            if argument == "color" {
                let head = self.take_word();
                self.skip_trivia();
                if head == "gradient" && self.rest().starts_with('(') {
                    shared.color =
                        Some(TrailColor::Gradient(self.gradient_stops(resolve, globals)?));
                } else {
                    self.offset = value_start;
                    shared.color = Some(TrailColor::Solid(self.named_color(globals, |_| false)?));
                }
            } else if argument == "blend" {
                let value = self.take_word();
                shared.blend = Some(match value {
                    "additive" => TrailBlend::Additive,
                    "alpha" => TrailBlend::Alpha,
                    _ => {
                        return Err(
                            self.error(value_start, "`blend` must be `additive` or `alpha`")
                        );
                    }
                });
            } else {
                let number = self.number_expression(resolve)?.number;
                match argument {
                    "bottom" if kind == TrailKind::Plane => {
                        let bottom =
                            self.trail_scalar(number, value_start, "bottom", Dimension::Length)?;
                        if number.value < 0.0 || bottom < 0.0 {
                            return Err(self.error(value_start, "`bottom` must be at least 0"));
                        }
                        arguments.bottom = Some(bottom);
                    }
                    "top" if kind == TrailKind::Plane => {
                        arguments.top = Some(self.trail_scalar(
                            number,
                            value_start,
                            "top",
                            Dimension::Length,
                        )?)
                    }
                    "z" if kind == TrailKind::Line => {
                        let z = self.trail_scalar(number, value_start, "z", Dimension::Length)?;
                        if number.value < 0.0 || z < 0.0 {
                            return Err(self.error(value_start, "`z` must be at least 0"));
                        }
                        arguments.z = Some(z);
                    }
                    "width" if kind == TrailKind::Line => {
                        let width =
                            self.trail_scalar(number, value_start, "width", Dimension::Length)?;
                        if !(number.value > 0.0
                            && number.value <= MAX_TRAIL_WIDTH_M
                            && width > 0.0
                            && width <= MAX_TRAIL_WIDTH_M as f32)
                        {
                            return Err(self.error(
                                value_start,
                                format!(
                                    "`width` must be greater than 0 and at most {}mm",
                                    MAX_TRAIL_WIDTH_M * 1000.0
                                ),
                            ));
                        }
                        arguments.width = Some(width);
                    }
                    "duration" => {
                        let duration =
                            self.trail_scalar(number, value_start, "duration", Dimension::Time)?;
                        if !(number.value > 0.0
                            && number.value <= MAX_TRAIL_DURATION_S
                            && duration > 0.0
                            && duration <= MAX_TRAIL_DURATION_S as f32)
                        {
                            return Err(self.error(
                                value_start,
                                format!("`duration` must be greater than 0 and at most {MAX_TRAIL_DURATION_S}s"),
                            ));
                        }
                        shared.duration = Some(duration);
                    }
                    "opacity" => {
                        let opacity =
                            self.trail_scalar(number, value_start, "opacity", Dimension::Scalar)?;
                        if !(0.0..=1.0).contains(&number.value) || !(0.0..=1.0).contains(&opacity) {
                            return Err(
                                self.error(value_start, "`opacity` must be between 0 and 1")
                            );
                        }
                        shared.opacity = Some(opacity);
                    }
                    "emission" => {
                        let emission =
                            self.trail_scalar(number, value_start, "emission", Dimension::Scalar)?;
                        if !(0.0..=f64::from(MAX_EMISSION)).contains(&number.value)
                            || !(0.0..=MAX_EMISSION as f32).contains(&emission)
                        {
                            return Err(self.error(
                                value_start,
                                format!("`emission` must be between 0 and {MAX_EMISSION}"),
                            ));
                        }
                        shared.emission = Some(emission);
                    }
                    _ => {
                        return Err(self.error(
                            start,
                            format!("unknown or unsupported trail argument `{argument}`"),
                        ));
                    }
                }
            }
            self.skip_trivia();
            if self.consume(',') {
                self.skip_trivia();
                continue;
            }
            self.punctuation(')')?;
            break;
        }
        match kind {
            TrailKind::Plane => {
                if arguments.bottom.is_none() || arguments.top.is_none() {
                    return Err(self.error(self.offset, "`plane` requires `bottom` and `top`"));
                }
            }
            TrailKind::Line => {
                if arguments.z.is_none() || arguments.width.is_none() {
                    return Err(self.error(self.offset, "`line` requires `z` and `width`"));
                }
            }
            TrailKind::Stock => {}
        }
        Ok((arguments, shared))
    }

    pub(super) fn gradient_stops(
        &mut self,
        resolve: &ResolveNumber<'_>,
        globals: &HashMap<&'a str, GlobalValue>,
    ) -> Result<Vec<GradientStop>, Diagnostic> {
        self.punctuation('(')?;
        let mut stops = Vec::new();
        let mut previous = None;
        loop {
            self.skip_trivia();
            if self.consume(')') {
                break;
            }
            if stops.len() == MAX_GRADIENT_STOPS {
                return Err(self.error(
                    self.offset,
                    format!("`gradient` supports at most {MAX_GRADIENT_STOPS} stops"),
                ));
            }
            let start = self.offset;
            let number = self.number_expression(resolve)?.number;
            if number.dimension != Dimension::Scalar {
                return Err(self.error(start, "gradient positions must be unitless numbers"));
            }
            check_gradient_position(previous, number.value)
                .map_err(|message| self.error(start, message))?;
            previous = Some(number.value);
            let position = number.value as f32;
            self.skip_trivia();
            let color = self.named_color(globals, |_| false)?;
            stops.push(GradientStop { position, color });
            self.skip_trivia();
            if self.consume(',') {
                continue;
            }
            self.punctuation(')')?;
            break;
        }
        if stops.len() < 2 {
            return Err(self.error(
                self.offset,
                format!("`gradient` requires 2 to {MAX_GRADIENT_STOPS} stops"),
            ));
        }
        Ok(stops)
    }

    pub(super) fn trail_scalar(
        &self,
        number: Number,
        start: usize,
        name: &str,
        dimension: Dimension,
    ) -> Result<f32, Diagnostic> {
        if number.dimension != dimension {
            return Err(self.error(start, format!("`{name}` requires a {}", dimension.label())));
        }
        let value = number.value as f32;
        if !value.is_finite() || (value == 0.0 && number.value != 0.0) {
            return Err(self.error(start, format!("`{name}` is unrepresentable")));
        }
        Ok(value)
    }
}
