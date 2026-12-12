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
}

impl ValueType {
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

const fn axis(name: &'static str, value_type: ValueType) -> ParameterHint {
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
const DURATION: ParameterHint = ParameterHint {
    range: Some(ValueRange {
        min: Some(0.0),
        max: Some(2.0),
        min_inclusive: false,
        max_inclusive: true,
    }),
    ..named("duration", TIME)
};
const TRAIL_PLANE: &[ParameterHint] = &[
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        ..non_negative(named("bottom", LENGTH))
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        ..non_negative(named("top", LENGTH))
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..DURATION
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..between(named("opacity", SCALAR), 0.0, 1.0)
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..named("color", Color)
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..between(named("emission", SCALAR), 0.0, MAX_EMISSION as f64)
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..named("blend", ValueType::Unknown)
    },
];
const TRAIL_LINE: &[ParameterHint] = &[
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        ..non_negative(named("z", LENGTH))
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        ..positive(named("width", LENGTH), Some(0.1))
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..DURATION
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..between(named("opacity", SCALAR), 0.0, 1.0)
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..named("color", Color)
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..between(named("emission", SCALAR), 0.0, MAX_EMISSION as f64)
    },
    ParameterHint {
        form: ParameterForm::NamedInAnyOrder,
        optional: true,
        ..named("blend", ValueType::Unknown)
    },
];

use ValueType::{
    Axis, BendAxis, ClosedPath2, Color, ColorPair, ColorTexture, Context, Event, EventHistory,
    Events, FrameMesh, FrameTrail, Material, Mesh, MirrorAxis, Noise, NormalTexture, Number, Path2,
    Pivot, Point2, Saber, TextureNamespace, Trail,
};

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
            axis("x", LENGTH),
            axis("y", LENGTH),
            axis("z", LENGTH),
            axis("radius", LENGTH),
            axis("angle", ANGLE),
        ],
    ),
    call(
        Some(Mesh),
        "rotate",
        Mesh,
        &[
            axis("x", ANGLE),
            axis("y", ANGLE),
            axis("z", ANGLE),
            axis("pivot", Pivot),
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
    call(Some(Mesh), "flat", Mesh, &[]),
    call(
        Some(Mesh),
        "radial",
        Mesh,
        &[PATTERN_COUNT, axis("step", ANGLE), axis("start", ANGLE)],
    ),
    call(
        Some(Mesh),
        "linear",
        Mesh,
        &[
            PATTERN_COUNT,
            axis("x", LENGTH),
            axis("y", LENGTH),
            axis("z", LENGTH),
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
            positive(axis("x", SCALAR), None),
            positive(axis("y", SCALAR), None),
            positive(axis("z", SCALAR), None),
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
pub enum AdjustmentKey<'a> {
    Thickness,
    Length,
    TrailLength,
    TrailOpacity,
    TrailColor,
    ShowTrail,
    Parameter(&'a str),
}

pub const ADJUSTMENT_FIELDS: &[(&str, AdjustmentKey<'static>)] = &[
    ("thickness", AdjustmentKey::Thickness),
    ("length", AdjustmentKey::Length),
    ("trailLength", AdjustmentKey::TrailLength),
    ("trailOpacity", AdjustmentKey::TrailOpacity),
    ("trailColor", AdjustmentKey::TrailColor),
    ("showTrail", AdjustmentKey::ShowTrail),
];

impl AdjustmentKey<'_> {
    pub fn value_type(self) -> ValueType {
        match self {
            Self::TrailColor => ValueType::Color,
            Self::ShowTrail => ValueType::Bool,
            Self::Parameter(_) => ValueType::Unknown,
            _ => ValueType::Number(Dimension::Scalar),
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
