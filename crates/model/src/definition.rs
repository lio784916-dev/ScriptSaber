use crate::{Dimension, FrameProgram, MeshMaterial};

/// A validated definition returned by the language parser.
#[derive(Debug, PartialEq)]
pub struct SaberDefinition {
    meshes: Vec<MeshDefinition>,
    trails: Vec<TrailDefinition>,
    particles: Vec<crate::ParticleEmitterDefinition>,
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
    pub trail_emission: f32,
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
            trail_emission: 1.0,
            trail_color: None,
            show_trail: true,
        }
    }
}

impl SaberAdjustments {
    pub fn mesh_scale(self) -> [f32; 3] {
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
    Stock = scriptsaber_abi::TRAIL_STOCK,
    /// A zero-thickness ribbon following the swing plane.
    Plane = scriptsaber_abi::TRAIL_PLANE,
    /// A camera-facing line following a tracked point on the blade.
    Line = scriptsaber_abi::TRAIL_LINE,
}

/// How a trail's fragments are combined with the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailBlend {
    /// Add the fragment color to the scene and Bloom inputs.
    Additive = scriptsaber_abi::BLEND_ADDITIVE as isize,
    /// Cover the scene with the fragment color and add its Bloom input.
    Alpha = scriptsaber_abi::BLEND_ALPHA as isize,
}

/// A validated trail binding. Lengths and positions use saber-local meters and
/// durations use seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct TrailDefinition {
    pub name: String,
    pub kind: TrailKind,
    pub bottom: f32,
    pub top: f32,
    pub z: f32,
    pub width: f32,
    pub duration: f32,
    pub opacity: f32,
    pub color: TrailColor,
    pub emission: f32,
    pub blend: TrailBlend,
    pub visible: bool,
    pub has_color_override: bool,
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
#[derive(Clone, Debug, PartialEq)]
pub struct MeshDefinition {
    pub name: String,
    kind: MeshKind,
    pub mesh: EvaluatedMesh,
    /// Leaf meshes consumed by `merge`, in source order.
    pub sources: Vec<MeshSource>,
    pub material: MeshMaterial,
    pub material_has_explicit_optics: bool,
    pub adjust_scale: [f32; 3],
}

impl MeshDefinition {
    pub fn new(name: &str, kind: MeshKind, mesh: EvaluatedMesh, adjust_scale: [f32; 3]) -> Self {
        Self {
            name: name.into(),
            kind,
            mesh,
            sources: Vec::new(),
            material: MeshMaterial::default(),
            material_has_explicit_optics: false,
            adjust_scale,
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

/// A leaf mesh's contribution to the vertex count of a merged mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshSource {
    /// The qualified name when the leaf was merged, such as `grip.ring`.
    pub name: String,
    pub vertices: usize,
    pub flat_vertices: usize,
}

/// The block containing a visible mesh.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeshKind {
    Blade = scriptsaber_abi::MESH_BLADE,
    Grip = scriptsaber_abi::MESH_GRIP,
}

impl SaberDefinition {
    pub fn particles(&self) -> &[crate::ParticleEmitterDefinition] {
        &self.particles
    }
    /// ソースの検証を終えた要素から定義を組み立てる。クレートの不変条件を満たすこと。
    #[allow(clippy::too_many_arguments)]
    pub fn from_validated_parts(
        meshes: Vec<MeshDefinition>,
        trails: Vec<TrailDefinition>,
        particles: Vec<crate::ParticleEmitterDefinition>,
        frame: Option<FrameProgram>,
        parameters: Vec<ParameterDefinition>,
        parameter_values: Vec<f64>,
        adjustments: SaberAdjustments,
        metadata_json: Option<String>,
    ) -> Self {
        Self {
            meshes,
            trails,
            particles,
            frame,
            parameters,
            parameter_values,
            adjustments,
            metadata_json,
        }
    }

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

    pub fn first(&self, kind: MeshKind) -> Option<&MeshDefinition> {
        self.meshes.iter().find(|mesh| mesh.kind == kind)
    }

    pub fn primary_blade(&self) -> &MeshDefinition {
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

/// A triangle mesh in saber-local meters. Its front faces use Unity's clockwise
/// winding. Normals point outward, and UV coordinates are in the 0–1 range.
#[derive(Debug, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// 結合・配列化の前の立体。頂点列とインデックス列を同じ順序で区切る。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshPart {
    pub vertices: usize,
    pub indices: usize,
    pub inverted: bool,
}

/// Evaluated source geometry, before the final adjustment multipliers.
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluatedMesh {
    pub parts: Vec<MeshPart>,
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl EvaluatedMesh {
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }
}
