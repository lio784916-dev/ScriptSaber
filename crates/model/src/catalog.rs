//! 型・次元と DSL の演算・引数に関する共有カタログ。

use crate::{FrameEvent, MAX_EMISSION, MAX_STRIPE_REPEAT};

/// The physical dimension of a numeric value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    Scalar,
    Length,
    Angle,
    Time,
    Speed,
}

/// 十進リテラルの接尾辞と基準量あたりの倍率。許可する次元は各文脈で絞る。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub suffix: &'static str,
    pub dimension: Dimension,
    pub per_base: f64,
}

impl Unit {
    const fn new(suffix: &'static str, dimension: Dimension, per_base: f64) -> Self {
        Self {
            suffix,
            dimension,
            per_base,
        }
    }

    pub const ALL: &[Self] = &[
        Self::new("", Dimension::Scalar, 1.0),
        Self::new("mm", Dimension::Length, 1000.0),
        Self::new("cm", Dimension::Length, 100.0),
        Self::new("m", Dimension::Length, 1.0),
        Self::new("deg", Dimension::Angle, 1.0),
        Self::new("ms", Dimension::Time, 1000.0),
        Self::new("s", Dimension::Time, 1.0),
    ];

    pub fn from_suffix(suffix: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|unit| unit.suffix == suffix)
    }

    /// 字句検査済みの十進表記を換算し、非有限値と非ゼロからの桁落ちを除く。
    pub fn convert(self, digits: &str) -> Option<f64> {
        let value = digits.parse::<f64>().ok()? / self.per_base;
        (value.is_finite() && (value != 0.0 || !digits.bytes().any(|b| matches!(b, b'1'..=b'9'))))
            .then_some(value)
    }
}

impl Dimension {
    pub fn usable_in_frame(self) -> bool {
        self != Self::Angle
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Scalar => "unitless number",
            Self::Length => "length",
            Self::Angle => "angle",
            Self::Time => "time",
            Self::Speed => "speed",
        }
    }

    pub fn multiply(self, rhs: Self) -> Option<Self> {
        match (self, rhs) {
            (Self::Scalar, other) | (other, Self::Scalar) => Some(other),
            _ => None,
        }
    }

    pub fn divide(self, rhs: Self) -> Option<Self> {
        match (self, rhs) {
            (other, Self::Scalar) => Some(other),
            (left, right) if left == right => Some(Self::Scalar),
            (Self::Length, Self::Time) => Some(Self::Speed),
            _ => None,
        }
    }
}

/// A type known at an editing position. `Unknown` defers type-dependent advice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Unknown,
    Path2,
    ClosedPath2,
    Mesh,
    Material,
    Noise,
    Color,
    Bool,
    ColorTexture,
    NormalTexture,
    Number(Dimension),
    TextureNamespace,
    Point2,
    ColorPair,
    Axis,
    BendAxis,
    MirrorAxis,
    Pivot,
    Saber,
    Events,
    Event,
    EventHistory,
    Context,
    FrameMesh,
    FrameTrail,
    Trail,
    Particle,
    FrameParticle,
}

impl ValueType {
    /// 変形で選べる軸。添字は座標成分と同じ順序。
    pub fn transform_axes(self) -> &'static [&'static str] {
        match self {
            Self::BendAxis => &["x", "y"],
            Self::MirrorAxis => &["x", "y", "z"],
            _ => &[],
        }
    }

    /// A short English description used in diagnostics and argument hints.
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "unknown value",
            Self::Path2 => "open path2",
            Self::ClosedPath2 => "closed path2",
            Self::Mesh => "mesh",
            Self::Material => "material",
            Self::Noise => "noise",
            Self::Color => "color",
            Self::Bool => "boolean",
            Self::ColorTexture => "color texture",
            Self::NormalTexture => "normal texture",
            Self::Number(dimension) => dimension.label(),
            Self::TextureNamespace => "texture namespace",
            Self::Point2 => "point with two length coordinates",
            Self::ColorPair => "pair of colors",
            Self::Axis => "UV axis",
            Self::BendAxis => "bend axis",
            Self::MirrorAxis => "mirror axis",
            Self::Pivot => "rotation pivot",
            Self::Saber => "saber input",
            Self::Events => "events",
            Self::Event => "event kind",
            Self::EventHistory => "event history",
            Self::Context => "color context",
            Self::FrameMesh => "frame mesh",
            Self::FrameTrail => "frame trail",
            Self::Trail => "trail",
            Self::Particle => "particle",
            Self::FrameParticle => "frame particle",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterForm {
    Positional,
    PositionalRest,
    PositionalOrNamed,
    Named,
    NamedInAnyOrder,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParameterHint {
    pub name: &'static str,
    pub value_type: ValueType,
    pub alternative_type: Option<ValueType>,
    pub form: ParameterForm,
    pub optional: bool,
    pub range: Option<ValueRange>,
}

impl ParameterHint {
    /// Type of either component when the argument is a two-component tuple.
    pub fn component_type(&self) -> Option<ValueType> {
        match self.value_type {
            ValueType::Point2 => Some(ValueType::Number(Dimension::Length)),
            ValueType::ColorPair => Some(ValueType::Color),
            _ => None,
        }
    }

    pub fn accepts(&self, value_type: ValueType) -> bool {
        self.value_type == value_type || self.alternative_type == Some(value_type)
    }
}

/// Numeric bounds in source units for angles (degrees) and base units otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueRange {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub min_inclusive: bool,
    pub max_inclusive: bool,
}

impl ValueRange {
    pub fn contains(self, number: f64) -> bool {
        self.min
            .is_none_or(|min| number > min || number == min && self.min_inclusive)
            && self
                .max
                .is_none_or(|max| number < max || number == max && self.max_inclusive)
    }
}

pub struct Operation {
    pub receiver: Option<ValueType>,
    pub name: &'static str,
    pub result: ValueType,
    pub parameters: &'static [ParameterHint],
    pub callable: bool,
}

pub fn operation(receiver: Option<ValueType>, name: &str) -> Option<&'static Operation> {
    OPERATIONS
        .iter()
        .find(|operation| operation.receiver == receiver && operation.name == name)
}

pub fn mesh_constructor(name: &str) -> Option<&'static Operation> {
    operation(None, name).filter(|operation| operation.result == ValueType::Mesh)
}

const fn call(
    receiver: Option<ValueType>,
    name: &'static str,
    result: ValueType,
    parameters: &'static [ParameterHint],
) -> Operation {
    Operation {
        receiver,
        name,
        result,
        parameters,
        callable: true,
    }
}

const fn property(receiver: ValueType, name: &'static str, result: ValueType) -> Operation {
    Operation {
        receiver: Some(receiver),
        name,
        result,
        parameters: &[],
        callable: false,
    }
}

const fn positional(name: &'static str, value_type: ValueType) -> ParameterHint {
    ParameterHint {
        name,
        value_type,
        alternative_type: None,
        form: ParameterForm::Positional,
        optional: false,
        range: None,
    }
}

const fn named(name: &'static str, value_type: ValueType) -> ParameterHint {
    ParameterHint {
        form: ParameterForm::Named,
        ..positional(name, value_type)
    }
}

const fn optional_named(name: &'static str, value_type: ValueType) -> ParameterHint {
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..positional(name, value_type)
    }
}

const fn between(parameter: ParameterHint, min: f64, max: f64) -> ParameterHint {
    ParameterHint {
        range: Some(ValueRange {
            min: Some(min),
            max: Some(max),
            min_inclusive: true,
            max_inclusive: true,
        }),
        ..parameter
    }
}

const fn positive(parameter: ParameterHint, max: Option<f64>) -> ParameterHint {
    ParameterHint {
        range: Some(ValueRange {
            min: Some(0.0),
            max,
            min_inclusive: false,
            max_inclusive: max.is_some(),
        }),
        ..parameter
    }
}

const fn non_negative(parameter: ParameterHint) -> ParameterHint {
    ParameterHint {
        range: Some(ValueRange {
            min: Some(0.0),
            max: None,
            min_inclusive: true,
            max_inclusive: false,
        }),
        ..parameter
    }
}

const SCALAR: ValueType = Number(Dimension::Scalar);
const LENGTH: ValueType = Number(Dimension::Length);
const ANGLE: ValueType = Number(Dimension::Angle);
const fn mesh_size(name: &'static str) -> ParameterHint {
    ParameterHint {
        form: ParameterForm::PositionalOrNamed,
        ..positive(positional(name, LENGTH), None)
    }
}

const ROUND_MESH: &[ParameterHint] = &[mesh_size("radius"), mesh_size("length"), ROUND_SEGMENTS];
pub const AXIAL_SEGMENTS: ParameterHint = divisions("segments", 1.0, 64.0);
pub const CUBIC_SEGMENTS: ParameterHint = divisions("segments", 2.0, 64.0);
pub const ROUND_SEGMENTS: ParameterHint = divisions("segments", 3.0, 64.0);
pub const PATTERN_COUNT: ParameterHint = between(positional("count", SCALAR), 2.0, 64.0);
pub const MAX_BEND_DEGREES: f64 = 180.0;
pub const MAX_TWIST_DEGREES: f64 = 3600.0;

/// 補完中だけ極座標の片方が未入力でもよい。
pub fn check_move_axes(has: impl Fn(&str) -> bool, complete: bool) -> Result<(), &'static str> {
    let polar = (has("radius"), has("angle"));
    if (polar.0 || polar.1) && (has("x") || has("y")) {
        Err("move cannot mix radius or angle with x or y")
    } else if complete && polar.0 != polar.1 {
        Err("move requires radius and angle together")
    } else {
        Ok(())
    }
}

const fn divisions(name: &'static str, min: f64, max: f64) -> ParameterHint {
    ParameterHint {
        optional: true,
        ..between(named(name, SCALAR), min, max)
    }
}

impl ParameterHint {
    pub fn is_subdivision(self) -> bool {
        matches!(self.name, "segments" | "rings" | "tubeSegments") || self == PATTERN_COUNT
    }

    pub fn accepts_subdivision(self, number: f64) -> bool {
        let range = self.range.expect("subdivision has integer bounds");
        number.fract() == 0.0 && (range.min.unwrap()..=range.max.unwrap()).contains(&number)
    }
}
const TIME: ValueType = Number(Dimension::Time);
const XY: &[ParameterHint] = &[positional("x", LENGTH), positional("y", LENGTH)];
const EMISSION: &[ParameterHint] = &[between(
    positional("emission", SCALAR),
    0.0,
    MAX_EMISSION as f64,
)];
const COLOR: &[ParameterHint] = &[positional("color", Color)];
pub const MAX_TRAIL_WIDTH_M: f64 = 0.1;
pub const MAX_TRAIL_DURATION_S: f64 = 2.0;

const fn trail_parameters(first: ParameterHint, second: ParameterHint) -> [ParameterHint; 7] {
    [
        ParameterHint {
            form: ParameterForm::NamedInAnyOrder,
            ..first
        },
        ParameterHint {
            form: ParameterForm::NamedInAnyOrder,
            ..second
        },
        positive(optional_named("duration", TIME), Some(MAX_TRAIL_DURATION_S)),
        between(optional_named("opacity", SCALAR), 0.0, 1.0),
        optional_named("color", Color),
        between(optional_named("emission", SCALAR), 0.0, MAX_EMISSION as f64),
        optional_named("blend", ValueType::Unknown),
    ]
}
const TRAIL_PLANE: &[ParameterHint] = &trail_parameters(
    non_negative(named("bottom", LENGTH)),
    non_negative(named("top", LENGTH)),
);
const TRAIL_LINE: &[ParameterHint] = &trail_parameters(
    non_negative(named("z", LENGTH)),
    positive(named("width", LENGTH), Some(MAX_TRAIL_WIDTH_M)),
);

use ValueType::{
    Axis, BendAxis, ClosedPath2, Color, ColorPair, ColorTexture, Context, Event, EventHistory,
    Events, FrameMesh, FrameTrail, Material, Mesh, MirrorAxis, Noise, NormalTexture, Number, Path2,
    Pivot, Point2, Saber, TextureNamespace, Trail,
};

const fn particle_parameters(first: ParameterHint, second: ParameterHint) -> [ParameterHint; 21] {
    use crate::*;
    [
        first,
        second,
        optional_named("x", LENGTH),
        optional_named("y", LENGTH),
        between(optional_named("rate", SCALAR), 0., MAX_PARTICLE_RATE as f64),
        optional_named("seed", SCALAR),
        optional_named("space", ValueType::Unknown),
        positive(
            optional_named("lifetime", TIME),
            Some(MAX_PARTICLE_LIFETIME_S),
        ),
        between(
            optional_named("speed", Number(Dimension::Speed)),
            0.,
            MAX_PARTICLE_SPEED_MPS,
        ),
        between(optional_named("inherit", SCALAR), 0., 1.),
        between(
            optional_named("gravity", SCALAR),
            -MAX_PARTICLE_GRAVITY,
            MAX_PARTICLE_GRAVITY,
        ),
        between(optional_named("drag", SCALAR), 0., MAX_PARTICLE_DRAG),
        optional_named("shape", ValueType::Unknown),
        positive(optional_named("size", LENGTH), Some(MAX_PARTICLE_SIZE_M)),
        between(optional_named("endSize", LENGTH), 0., MAX_PARTICLE_SIZE_M),
        between(optional_named("stretch", SCALAR), 0., MAX_PARTICLE_STRETCH),
        optional_named("color", Color),
        between(optional_named("opacity", SCALAR), 0., 1.),
        between(optional_named("emission", SCALAR), 0., MAX_EMISSION as f64),
        between(optional_named("bloom", SCALAR), 0., 1.),
        optional_named("blend", ValueType::Unknown),
    ]
}
const LINE_PARTICLES: [ParameterHint; 21] = particle_parameters(
    optional_named("bottom", LENGTH),
    optional_named("top", LENGTH),
);
const SPHERE_PARTICLES: [ParameterHint; 21] = particle_parameters(
    positive(
        ParameterHint {
            form: ParameterForm::PositionalOrNamed,
            ..named("radius", LENGTH)
        },
        Some(crate::MAX_PARTICLE_RADIUS_M),
    ),
    optional_named("z", LENGTH),
);
pub const PARTICLE_SOURCES: &[Operation] = &[
    call(
        None,
        "point",
        ValueType::Particle,
        SPHERE_PARTICLES.split_at(1).1,
    ),
    call(None, "line", ValueType::Particle, &LINE_PARTICLES),
    call(None, "sphere", ValueType::Particle, &SPHERE_PARTICLES),
];
pub fn particle_source(name: &str) -> Option<&'static Operation> {
    PARTICLE_SOURCES.iter().find(|o| o.name == name)
}
pub fn valid_particle_integer(value: f64) -> bool {
    value.fract() == 0. && value >= i64::MIN as f64 && value < -(i64::MIN as f64)
}
pub fn particle_choices(name: &str) -> &'static [&'static str] {
    match name {
        "space" => &["world", "local"],
        "shape" => &["soft", "circle", "diamond", "spark", "ring"],
        "blend" => &["additive", "alpha"],
        _ => &[],
    }
}
pub const OPERATIONS: &[Operation] = &[
    call(Some(Events), "latest", Event, &[]),
    property(Events, "combo", SCALAR),
    property(Events, "noteCut", EventHistory),
    property(Events, "wrongDirection", EventHistory),
    property(Events, "wrongHand", EventHistory),
    property(Events, "bombCut", EventHistory),
    property(Events, "fullCombo", EventHistory),
    property(EventHistory, "elapsed", TIME),
    property(EventHistory, "count", SCALAR),
    call(None, "path2", Path2, XY),
    call(None, "copy", Mesh, &[positional("mesh", Mesh)]),
    call(
        None,
        "merge",
        Mesh,
        &[
            positional("first", Mesh),
            positional("second", Mesh),
            ParameterHint {
                form: ParameterForm::PositionalRest,
                optional: true,
                ..positional("more", Mesh)
            },
        ],
    ),
    call(
        None,
        "box",
        Mesh,
        &[
            mesh_size("x"),
            mesh_size("y"),
            mesh_size("z"),
            AXIAL_SEGMENTS,
        ],
    ),
    call(None, "cylinder", Mesh, ROUND_MESH),
    call(None, "cone", Mesh, ROUND_MESH),
    call(
        None,
        "torus",
        Mesh,
        &[
            mesh_size("majorRadius"),
            mesh_size("tubeRadius"),
            ParameterHint {
                optional: true,
                ..mesh_size("axialRadius")
            },
            ROUND_SEGMENTS,
            divisions("tubeSegments", 3.0, 32.0),
        ],
    ),
    call(
        None,
        "sphere",
        Mesh,
        &[
            mesh_size("radius"),
            ROUND_SEGMENTS,
            divisions("rings", 3.0, 32.0),
        ],
    ),
    call(
        None,
        "tube",
        Mesh,
        &[
            mesh_size("outerRadius"),
            mesh_size("innerRadius"),
            mesh_size("length"),
            ROUND_SEGMENTS,
        ],
    ),
    call(None, "material", Material, &[]),
    call(None, "plane", Trail, TRAIL_PLANE),
    call(None, "line", Trail, TRAIL_LINE),
    call(
        None,
        "mix",
        Color,
        &[
            positional("from", Color),
            positional("to", Color),
            positional("amount", SCALAR),
        ],
    ),
    call(Some(Path2), "lineTo", Path2, XY),
    call(
        Some(Path2),
        "cubicTo",
        Path2,
        &[
            named("control1", Point2),
            named("control2", Point2),
            named("end", Point2),
            CUBIC_SEGMENTS,
        ],
    ),
    call(Some(Path2), "close", ClosedPath2, &[]),
    call(Some(Path2), "lathe", Mesh, &[ROUND_SEGMENTS]),
    call(
        Some(ClosedPath2),
        "extrude",
        Mesh,
        &[
            positive(positional("length", LENGTH), None),
            ParameterHint {
                optional: true,
                ..positive(named("endScale", SCALAR), Some(1.0))
            },
            AXIAL_SEGMENTS,
        ],
    ),
    call(
        Some(Mesh),
        "move",
        Mesh,
        &[
            optional_named("x", LENGTH),
            optional_named("y", LENGTH),
            optional_named("z", LENGTH),
            optional_named("radius", LENGTH),
            optional_named("angle", ANGLE),
        ],
    ),
    call(
        Some(Mesh),
        "rotate",
        Mesh,
        &[
            optional_named("x", ANGLE),
            optional_named("y", ANGLE),
            optional_named("z", ANGLE),
            optional_named("pivot", Pivot),
        ],
    ),
    call(
        Some(Mesh),
        "bend",
        Mesh,
        &[
            between(
                positional("angle", ANGLE),
                -MAX_BEND_DEGREES,
                MAX_BEND_DEGREES,
            ),
            ParameterHint {
                optional: true,
                ..named("axis", BendAxis)
            },
        ],
    ),
    call(
        Some(Mesh),
        "twist",
        Mesh,
        &[between(
            positional("angle", ANGLE),
            -MAX_TWIST_DEGREES,
            MAX_TWIST_DEGREES,
        )],
    ),
    call(
        Some(Mesh),
        "inflate",
        Mesh,
        &[positive(positional("distance", LENGTH), None)],
    ),
    call(Some(Mesh), "invert", Mesh, &[]),
    call(Some(Mesh), "flat", Mesh, &[]),
    call(
        Some(Mesh),
        "radial",
        Mesh,
        &[
            PATTERN_COUNT,
            optional_named("step", ANGLE),
            optional_named("start", ANGLE),
        ],
    ),
    call(
        Some(Mesh),
        "linear",
        Mesh,
        &[
            PATTERN_COUNT,
            optional_named("x", LENGTH),
            optional_named("y", LENGTH),
            optional_named("z", LENGTH),
        ],
    ),
    call(
        Some(Mesh),
        "mirror",
        Mesh,
        &[positional("axis", MirrorAxis)],
    ),
    call(
        Some(Mesh),
        "material",
        Mesh,
        &[positional("material", Material)],
    ),
    call(
        Some(Mesh),
        "scale",
        Mesh,
        &[
            ParameterHint {
                optional: true,
                ..positive(positional("factor", SCALAR), None)
            },
            positive(optional_named("x", SCALAR), None),
            positive(optional_named("y", SCALAR), None),
            positive(optional_named("z", SCALAR), None),
        ],
    ),
    call(Some(Mesh), "color", Mesh, COLOR),
    call(Some(Mesh), "emission", Mesh, EMISSION),
    call(Some(Mesh), "unlit", Mesh, &[]),
    call(Some(Material), "color", Material, COLOR),
    call(Some(Material), "emission", Material, EMISSION),
    call(Some(Material), "unlit", Material, &[]),
    call(
        Some(Material),
        "metallic",
        Material,
        &[between(positional("metallic", SCALAR), 0.0, 1.0)],
    ),
    call(
        Some(Material),
        "roughness",
        Material,
        &[between(positional("roughness", SCALAR), 0.0, 1.0)],
    ),
    call(
        Some(Material),
        "fresnel",
        Material,
        &[between(positional("fresnel", SCALAR), 0.0, 1.0)],
    ),
    call(
        Some(Material),
        "bloom",
        Material,
        &[between(positional("bloom", SCALAR), 0.0, 1.0)],
    ),
    call(
        Some(Material),
        "texture",
        Material,
        &[ParameterHint {
            alternative_type: Some(Noise),
            ..positional("pattern", ColorTexture)
        }],
    ),
    call(
        Some(Material),
        "normalMap",
        Material,
        &[positional("normalMap", NormalTexture)],
    ),
    call(
        Some(TextureNamespace),
        "noise",
        Noise,
        &[
            positive(named("scale", LENGTH), None),
            between(named("seed", SCALAR), 0.0, u32::MAX as f64),
        ],
    ),
    call(
        Some(TextureNamespace),
        "stripes",
        ColorTexture,
        &[
            named("along", Axis),
            between(named("repeat", SCALAR), 1.0, MAX_STRIPE_REPEAT as f64),
            named("colors", ColorPair),
        ],
    ),
    call(
        Some(Noise),
        "range",
        ColorTexture,
        &[
            between(positional("min", SCALAR), 0.0, 1.0),
            between(positional("max", SCALAR), 0.0, 1.0),
        ],
    ),
    call(
        Some(Noise),
        "toNormal",
        NormalTexture,
        &[positive(named("height", LENGTH), None)],
    ),
    call(Some(FrameMesh), "color", FrameMesh, COLOR),
    call(Some(FrameTrail), "color", FrameTrail, COLOR),
    call(
        Some(ValueType::FrameParticle),
        "color",
        ValueType::FrameParticle,
        COLOR,
    ),
    call(
        Some(ValueType::FrameParticle),
        "rate",
        ValueType::FrameParticle,
        &[positional("rate", SCALAR)],
    ),
    call(
        Some(ValueType::Particle),
        "burst",
        ValueType::Particle,
        &[
            ParameterHint {
                optional: false,
                ..optional_named("on", ValueType::EventHistory)
            },
            between(
                ParameterHint {
                    optional: false,
                    ..optional_named("count", SCALAR)
                },
                1.,
                crate::MAX_PARTICLE_BURST as f64,
            ),
        ],
    ),
    call(
        Some(SCALAR),
        "clamp",
        SCALAR,
        &[positional("min", SCALAR), positional("max", SCALAR)],
    ),
    property(Saber, "speed", Number(Dimension::Speed)),
    property(Context, "playerColor", Color),
];

pub const REMOVED_MATCAP: &str =
    "MatCap was removed; use `material()` with `.metallic()`, `.roughness()`, and `.fresnel()`";

pub const DEFAULT_ROUND_SEGMENTS: usize = 32;
pub const DEFAULT_ROUND_ROWS: usize = 16;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    Divide,
    Remainder,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
    And,
    Or,
}

impl Binary {
    pub const COMPARISONS: [Self; 6] = [
        Self::Less,
        Self::LessEqual,
        Self::Greater,
        Self::GreaterEqual,
        Self::Equal,
        Self::NotEqual,
    ];

    pub fn at(text: &str) -> Option<Self> {
        [
            Self::Divide,
            Self::Remainder,
            Self::LessEqual,
            Self::GreaterEqual,
            Self::Less,
            Self::Greater,
            Self::Equal,
            Self::NotEqual,
            Self::And,
            Self::Or,
        ]
        .into_iter()
        .find(|op| text.starts_with(op.text()))
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::And => "&&",
            Self::Or => "||",
        }
    }

    pub fn precedence(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::Equal | Self::NotEqual => 3,
            Self::Less | Self::LessEqual | Self::Greater | Self::GreaterEqual => 4,
            Self::Divide | Self::Remainder => 5,
        }
    }

    pub fn is_comparison(self) -> bool {
        Self::COMPARISONS.contains(&self)
    }

    pub fn result_type(self, left: ValueType, right: ValueType) -> Option<ValueType> {
        use ValueType::{Bool, Event, Number};
        match (self, left, right) {
            (Self::Divide, Number(left), Number(right)) => left.divide(right).map(Number),
            (Self::Remainder, Number(Dimension::Scalar), Number(Dimension::Scalar)) => Some(left),
            (Self::And | Self::Or | Self::Equal | Self::NotEqual, Bool, Bool)
            | (Self::Equal | Self::NotEqual, Event, Event) => Some(Bool),
            (operator, Number(left), Number(right))
                if operator.is_comparison() && left == right =>
            {
                Some(Bool)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdjustmentScale {
    Thickness,
    Length,
    TrailLength,
    TrailOpacity,
    TrailEmission,
}

impl AdjustmentScale {
    pub fn range(self) -> [f64; 2] {
        match self {
            Self::Thickness | Self::TrailLength => [0.0, 5.0],
            Self::Length | Self::TrailOpacity | Self::TrailEmission => [0.0, 2.0],
        }
    }

    pub fn field(self, values: &mut crate::SaberAdjustments) -> &mut f32 {
        match self {
            Self::Thickness => &mut values.thickness,
            Self::Length => &mut values.length,
            Self::TrailLength => &mut values.trail_length,
            Self::TrailOpacity => &mut values.trail_opacity,
            Self::TrailEmission => &mut values.trail_emission,
        }
    }

    pub fn value(self, mut values: crate::SaberAdjustments) -> f32 {
        *self.field(&mut values)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdjustmentKey<'a> {
    Scale(AdjustmentScale),
    TrailColor,
    ShowTrail,
    Parameter(&'a str),
}

pub const ADJUSTMENT_FIELDS: &[(&str, AdjustmentKey<'static>)] = &[
    (
        "thickness",
        AdjustmentKey::Scale(AdjustmentScale::Thickness),
    ),
    ("length", AdjustmentKey::Scale(AdjustmentScale::Length)),
    (
        "trailLength",
        AdjustmentKey::Scale(AdjustmentScale::TrailLength),
    ),
    (
        "trailOpacity",
        AdjustmentKey::Scale(AdjustmentScale::TrailOpacity),
    ),
    (
        "trailEmission",
        AdjustmentKey::Scale(AdjustmentScale::TrailEmission),
    ),
    ("trailColor", AdjustmentKey::TrailColor),
    ("showTrail", AdjustmentKey::ShowTrail),
];

impl AdjustmentKey<'_> {
    pub fn value_type(self) -> ValueType {
        match self {
            Self::TrailColor => ValueType::Color,
            Self::ShowTrail => ValueType::Bool,
            Self::Parameter(_) => ValueType::Unknown,
            Self::Scale(_) => ValueType::Number(Dimension::Scalar),
        }
    }
}

pub fn frame_reserved(name: &str) -> bool {
    matches!(
        name,
        "self"
            | "saber"
            | "events"
            | "match"
            | "mix"
            | "context"
            | "if"
            | "else"
            | "true"
            | "false"
    ) || FrameEvent::from_name(name).is_some()
}

#[test]
fn copy_and_shell_signatures() {
    assert_eq!(
        mesh_constructor("copy").unwrap().parameters,
        &[positional("mesh", Mesh)]
    );
    let inflate = operation(Some(Mesh), "inflate").unwrap();
    assert_eq!(
        inflate.parameters,
        &[positive(positional("distance", LENGTH), None)]
    );
    let invert = operation(Some(Mesh), "invert").unwrap();
    assert!(invert.parameters.is_empty());
    assert_eq!(invert.result, Mesh);
}
