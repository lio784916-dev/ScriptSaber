//! Unity-independent ScriptSaber parsing, mesh generation, and frame evaluation.
//!
//! Static definitions contain named blade and grip meshes with individual
//! materials, plus trail definitions. Lengths use `mm`, `cm`, or `m`.
//! Whitespace and `//` comments separate tokens.
//!
//! Pass the source bytes to [`open`], then use [`build_mesh`] for each entry
//! in [`SaberDefinition::meshes`]. [`build`] and [`build_handle`] select the
//! first blade and grip mesh, respectively. The caller owns the data.
//! Read each mesh's resolved material through [`MeshDefinition::material`].
//! Read the surviving trails through [`SaberDefinition::trails`].
//! Use [`SaberDefinition::frame_program`] to evaluate color updates for one hand.
//! Use [`SaberDefinition::metadata_json`] to read the original JSON object.

pub mod analysis;
mod extrusion;
mod frame;
mod frame_events;
mod mesh;
mod metadata;
mod surface;
mod syntax;
pub mod trail;

pub use analysis::Dimension;
pub use frame::{
    FRAME_EVENT_COMBO, FRAME_INPUT_EVENTS, FRAME_INPUT_SPEED, FrameEvaluationError, FrameGradient,
    FramePaint, FrameProgram, FrameTarget, FrameUpdate,
};
pub use frame_events::{
    FrameContext, FrameEvent, FrameEventState, FrameHand, FrameHistory, FrameNotification,
    FramePart, SongEventHistory,
};
pub use mesh::{Mesh, build, build_handle, build_mesh, build_sphere, mirror_x};
pub use surface::{
    ColorTexture, MeshMaterial, Noise, NormalMap, Stripes, TextureAxis, TextureValue,
};
pub use syntax::{
    CoordinateProvenance, CoordinateReference, Diagnostic, EditableCoordinate, GeometryChange,
    GeometryHalt, GeometryOperation, GeometryScene, GeometryStep, MaterialReference,
    PartialGeometry, SceneFrameProgram, SceneHandle, SceneMaterial, SceneMesh, SceneSection,
    TextureReference, evaluate_geometry, geometry_scene, geometry_steps, open,
    open_with_parameters,
};
/// Maximum UTF-8 source size in bytes, including a leading BOM.
pub const MAX_SOURCE_BYTES: usize = 65_536;

const MAX_EMISSION: u32 = 8;
const MAX_MESHES: usize = 32;
const MAX_TRAILS: usize = 32;
const MAX_GRADIENT_STOPS: usize = 4;
const MAX_VERTICES: usize = 20_000;
const DEFAULT_TRAIL_DURATION: f32 = 0.15;

/// A validated definition returned by [`open`].
#[derive(Debug, PartialEq)]
pub struct SaberDefinition {
    meshes: Vec<MeshDefinition>,
    trails: Vec<TrailDefinition>,
    frame: Option<FrameProgram>,
    parameters: Vec<ParameterDefinition>,
    parameter_values: Vec<f64>,
    adjustments: SaberAdjustments,
    metadata_json: Option<String>,
}

/// Global mesh and trail adjustments resolved from the source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaberAdjustments {
    pub thickness: f32,
    pub length: f32,
    pub trail_length: f32,
    pub trail_opacity: f32,
    pub trail_color: Option<[u8; 3]>,
    pub show_trail: bool,
}

impl Default for SaberAdjustments {
    fn default() -> Self {
        Self {
            thickness: 1.0,
            length: 1.0,
            trail_length: 1.0,
            trail_opacity: 1.0,
            trail_color: None,
            show_trail: true,
        }
    }
}

impl SaberAdjustments {
    fn mesh_scale(self) -> [f32; 3] {
        [self.thickness, self.thickness, self.length]
    }
}

/// A user-adjustable numeric parameter in canonical units.
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterDefinition {
    pub name: String,
    pub label: String,
    pub dimension: Dimension,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// The source of a trail's rendering.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrailKind {
    /// The game's standard trail for this hand.
    Stock = 0,
    /// A zero-thickness ribbon following the swing plane.
    Plane = 1,
    /// A camera-facing line following a tracked point on the blade.
    Line = 2,
}

/// How a trail's fragments are combined with the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailBlend {
    /// Add the fragment color to the scene and Bloom inputs.
    Additive = 0,
    /// Cover the scene with the fragment color and add its Bloom input.
    Alpha = 1,
}

/// A validated trail binding. Lengths and positions use saber-local meters and
/// durations use seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct TrailDefinition {
    name: String,
    kind: TrailKind,
    bottom: f32,
    top: f32,
    z: f32,
    width: f32,
    duration: f32,
    opacity: f32,
    color: TrailColor,
    emission: f32,
    blend: TrailBlend,
    visible: bool,
    has_color_override: bool,
}

/// A trail color at one age. The color is sRGB and the Bloom alpha is already
/// resolved from the color source and emission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailSample {
    pub color_srgb: [u8; 3],
    pub bloom_alpha: f32,
}

/// A position and color in a trail gradient. Positions use 0 for the newest
/// sample and 1 for the oldest sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    pub position: f32,
    pub color: BladeColor,
}

/// The static color of a trail.
#[derive(Clone, Debug, PartialEq)]
pub enum TrailColor {
    Solid(BladeColor),
    Gradient(Vec<GradientStop>),
}

impl TrailColor {
    /// Samples the color at a normalized age. The age is clamped to 0..=1.
    /// Equal positions use the later stop.
    pub fn sample(&self, age: f32, player_color_srgb: [u8; 3], emission: f32) -> TrailSample {
        match self {
            Self::Solid(color) => resolved_color(*color, player_color_srgb, emission),
            Self::Gradient(stops) => sample_gradient(stops, age, player_color_srgb, emission),
        }
    }
}

fn resolved_color(color: BladeColor, player_color_srgb: [u8; 3], emission: f32) -> TrailSample {
    let (color_srgb, bloom_alpha) = match color {
        BladeColor::PlayerColor => (player_color_srgb, emission.clamp(0.0, 1.0)),
        BladeColor::FixedSrgb(color) => (color, 0.0),
    };
    TrailSample {
        color_srgb,
        bloom_alpha,
    }
}

fn sample_gradient(
    stops: &[GradientStop],
    age: f32,
    player_color_srgb: [u8; 3],
    emission: f32,
) -> TrailSample {
    let age = age.clamp(0.0, 1.0);
    let first = stops.first().expect("validated gradients have stops");
    let last = stops.last().expect("validated gradients have stops");
    if age <= first.position {
        return resolved_color(first.color, player_color_srgb, emission);
    }
    if age >= last.position {
        return resolved_color(last.color, player_color_srgb, emission);
    }
    let index = stops
        .iter()
        .rposition(|stop| stop.position <= age)
        .unwrap_or(0);
    let from = stops[index];
    let to = stops[index + 1];
    let amount = f64::from((age - from.position) / (to.position - from.position));
    let from_resolved = resolved_color(from.color, player_color_srgb, emission);
    let to_resolved = resolved_color(to.color, player_color_srgb, emission);
    TrailSample {
        color_srgb: mix_srgb(from_resolved.color_srgb, to_resolved.color_srgb, amount),
        bloom_alpha: mix_alpha(from_resolved.bloom_alpha, to_resolved.bloom_alpha, amount),
    }
}

fn mix_srgb(from: [u8; 3], to: [u8; 3], amount: f64) -> [u8; 3] {
    std::array::from_fn(|index| {
        let from = f64::from(from[index]);
        let to = f64::from(to[index]);
        (from + (to - from) * amount).round() as u8
    })
}

fn mix_alpha(from: f32, to: f32, amount: f64) -> f32 {
    (f64::from(from) + (f64::from(to) - f64::from(from)) * amount) as f32
}

impl TrailDefinition {
    /// The name declared in the `trail` block.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The kind of trail renderer selected in the source.
    pub fn kind(&self) -> TrailKind {
        self.kind
    }

    /// The lower ribbon edge in blade-local Z meters. Zero for other kinds.
    pub fn bottom_m(&self) -> f32 {
        self.bottom
    }

    /// The upper ribbon edge in blade-local Z meters. Zero for other kinds.
    pub fn top_m(&self) -> f32 {
        self.top
    }

    /// The tracked point in blade-local Z meters. Zero for other kinds.
    pub fn z_m(&self) -> f32 {
        self.z
    }

    /// The constant camera-facing width in meters. Zero for other kinds.
    pub fn width_m(&self) -> f32 {
        self.width
    }

    /// The history window in seconds.
    pub fn duration_s(&self) -> f32 {
        self.duration
    }

    /// The constant opacity, from 0 through 1.
    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    /// The static trail color.
    pub fn color(&self) -> &TrailColor {
        &self.color
    }

    /// Whether the trail is enabled by the source adjustments.
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// Whether a static adjustment color takes precedence over frame updates.
    pub fn has_color_override(&self) -> bool {
        self.has_color_override
    }

    /// The constant emission multiplier, from 0 through 8.
    pub fn emission(&self) -> f32 {
        self.emission
    }

    /// How the trail is blended with the scene and Bloom inputs.
    pub fn blend(&self) -> TrailBlend {
        self.blend
    }
}

/// A validated named mesh in the blade or grip block.
#[derive(Debug, PartialEq)]
pub struct MeshDefinition {
    name: String,
    kind: MeshKind,
    geometry: Geometry,
    material: MeshMaterial,
    translation: [f32; 3],
    rotation: mesh::Rotation,
    scale: [f32; 3],
}

impl MeshDefinition {
    fn new(name: &str, kind: MeshKind, geometry: Geometry, scale: [f32; 3]) -> Self {
        Self {
            name: name.into(),
            kind,
            geometry,
            material: MeshMaterial::default(),
            translation: [0.0; 3],
            rotation: mesh::Rotation::IDENTITY,
            scale,
        }
    }

    /// The name declared in the enclosing block.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The block containing this mesh.
    pub fn kind(&self) -> MeshKind {
        self.kind
    }

    /// The render material after all source-ordered updates.
    pub fn material(&self) -> MeshMaterial {
        self.material
    }
}

/// The block containing a visible mesh.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeshKind {
    Blade = 0,
    Grip = 1,
}
#[derive(Debug, PartialEq)]
enum Geometry {
    Box([f32; 3]),
    Cylinder {
        radius: f32,
        length: f32,
    },
    Cone {
        radius: f32,
        length: f32,
    },
    Torus {
        major_radius: f32,
        tube_radius: f32,
        axial_radius: f32,
    },
    Sphere {
        radius: f32,
    },
    Tube {
        outer_radius: f32,
        inner_radius: f32,
        length: f32,
    },
    Extrusion(extrusion::Extrusion),
}

impl SaberDefinition {
    /// Returns the validated JSON object exactly as written, including braces.
    pub fn metadata_json(&self) -> Option<&str> {
        self.metadata_json.as_deref()
    }

    /// Returns parameter declarations in source order.
    pub fn parameters(&self) -> &[ParameterDefinition] {
        &self.parameters
    }

    /// Returns the resolved parameter values in declaration order and canonical units.
    pub fn parameter_values(&self) -> &[f64] {
        &self.parameter_values
    }

    /// Returns the resolved global mesh and trail adjustments.
    pub fn adjustments(&self) -> SaberAdjustments {
        self.adjustments
    }

    /// Returns surviving meshes in the order in which the source created them.
    pub fn meshes(&self) -> &[MeshDefinition] {
        &self.meshes
    }

    /// Returns surviving trails in the order in which the source created them.
    pub fn trails(&self) -> &[TrailDefinition] {
        &self.trails
    }

    /// Returns the compiled event predicates and object color handlers, when present.
    pub fn frame_program(&self) -> Option<&FrameProgram> {
        self.frame.as_ref()
    }

    fn first(&self, kind: MeshKind) -> Option<&MeshDefinition> {
        self.meshes.iter().find(|mesh| mesh.kind == kind)
    }

    fn primary_blade(&self) -> &MeshDefinition {
        self.first(MeshKind::Blade)
            .expect("validated definitions have a blade mesh")
    }

    /// Returns the material of the first blade mesh.
    pub fn material(&self) -> MeshMaterial {
        self.primary_blade().material()
    }

    /// Returns the material of the first grip mesh if present.
    pub fn handle_material(&self) -> Option<MeshMaterial> {
        self.first(MeshKind::Grip).map(MeshDefinition::material)
    }
}

/// The source of a part's opaque color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BladeColor {
    #[default]
    PlayerColor,
    FixedSrgb([u8; 3]),
}

fn valid_dimension(meters: f32, centered: bool) -> bool {
    meters.is_finite() && meters > 0.0 && (!centered || meters / 2.0 > 0.0)
}
