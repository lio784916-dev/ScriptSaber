use crate::BladeColor;

pub(crate) const MAX_STRIPE_REPEAT: u32 = 256;

/// Resolved static mesh material, shared by both hands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshMaterial {
    pub color: BladeColor,
    /// RGB multiplier, from 0 through 8.
    pub emission: f32,
    /// Fraction of the surface treated as metal, from 0 through 1.
    pub metallic: f32,
    /// Highlight spread, from 0 through 1.
    pub roughness: f32,
    /// Normal-incidence reflectance of the dielectric component, from 0 through 1.
    pub fresnel: f32,
    /// Bloom contribution, from 0 through 1.
    pub bloom: f32,
    /// True when an optical property or a normal map was explicitly configured.
    pub lighting_enabled: bool,
    pub texture: Option<ColorTexture>,
    pub normal_map: Option<NormalMap>,
}

impl Default for MeshMaterial {
    fn default() -> Self {
        Self {
            color: BladeColor::PlayerColor,
            emission: 1.0,
            metallic: 0.0,
            roughness: 0.5,
            fresnel: 0.04,
            bloom: 0.0,
            lighting_enabled: false,
            texture: None,
            normal_map: None,
        }
    }
}

pub(crate) const REMOVED_MATCAP: &str =
    "MatCap was removed; use `material()` with `.metallic()`, `.roughness()`, and `.fresnel()`";

/// The mesh UV coordinate along which a stripe pattern varies.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureAxis {
    /// The first UV coordinate.
    U = 0,
    /// The second UV coordinate.
    V = 1,
}

/// A repeating pair of colors in mesh UV space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stripes {
    /// The UV coordinate along which the colors alternate.
    pub axis: TextureAxis,
    /// The number of times the color pair repeats over one UV unit.
    pub repeat: u32,
    /// The two sRGB colors as RGB bytes, in pattern order.
    pub colors: [[u8; 3]; 2],
}

/// Parameters for seeded 3D noise in saber-local coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    /// The noise lattice spacing in meters.
    pub scale: f32,
    /// The seed for the noise pattern.
    pub seed: u32,
}

impl Noise {
    pub(crate) fn new(scale: f32, seed: u32) -> Option<Self> {
        (scale.is_finite() && scale >= f32::MIN_POSITIVE).then_some(Self { scale, seed })
    }
}

/// The pattern applied to the base material color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorTexture {
    /// A pair of colors repeated in mesh UV space.
    Stripes(Stripes),
    /// A color multiplier sampled from seeded 3D noise.
    Noise {
        /// The noise lattice spacing and seed.
        noise: Noise,
        /// The minimum and maximum color multipliers, from 0 through 1.
        range: [f32; 2],
    },
}

impl ColorTexture {
    pub(crate) fn noise(noise: Noise, range: [f32; 2]) -> Option<Self> {
        let [min, max] = range;
        (min >= 0.0 && max <= 1.0 && min <= max).then_some(Self::Noise { noise, range })
    }
}

/// A surface normal perturbation derived from seeded 3D noise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalMap {
    /// The noise lattice spacing and seed.
    pub noise: Noise,
    /// The height of the perturbation in meters.
    pub height: f32,
}

/// A generated texture before it is applied to a material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextureValue {
    Noise(Noise),
    Color(ColorTexture),
    Normal(NormalMap),
}

impl NormalMap {
    pub(crate) fn new(noise: Noise, height: f32) -> Option<Self> {
        (height.is_finite() && height >= f32::MIN_POSITIVE).then_some(Self { noise, height })
    }
}
