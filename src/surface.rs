use crate::BladeMaterial;

pub(crate) const MAX_LIGHTS: usize = 2;
pub(crate) const MAX_STRIPE_REPEAT: u32 = 256;
pub(crate) const MAX_LIGHT_INTENSITY: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct StaticMaterial {
    pub base: BladeMaterial,
    pub surface: Surface,
}

impl From<BladeMaterial> for StaticMaterial {
    fn from(base: BladeMaterial) -> Self {
        Self {
            base,
            surface: Surface::default(),
        }
    }
}

/// Evaluated surface effects for a mesh, shared by both hands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surface {
    /// The UV stripe pattern or 3D noise applied to the color.
    pub texture: Option<ColorTexture>,
    /// The 3D noise used to perturb the surface normal.
    pub normal_map: Option<NormalMap>,
    /// The view-relative lighting settings.
    pub matcap: Option<MatCap>,
}

impl Surface {
    pub(crate) fn is_empty(&self) -> bool {
        self.texture.is_none() && self.normal_map.is_none() && self.matcap.is_none()
    }
}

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

impl NormalMap {
    pub(crate) fn new(noise: Noise, height: f32) -> Option<Self> {
        (height.is_finite() && height >= f32::MIN_POSITIVE).then_some(Self { noise, height })
    }
}

/// View-relative lighting with a base color and up to two lights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatCap {
    /// The base sRGB color as RGB bytes.
    pub color: [u8; 3],
    lights: [MatCapLight; MAX_LIGHTS],
    light_count: usize,
}

impl Default for MatCap {
    fn default() -> Self {
        Self {
            color: [255; 3],
            lights: [MatCapLight::default(); MAX_LIGHTS],
            light_count: 0,
        }
    }
}

impl MatCap {
    /// Returns the configured lights in source order.
    pub fn lights(&self) -> &[MatCapLight] {
        &self.lights[..self.light_count]
    }

    pub(crate) fn add_light(&mut self, light: MatCapLight) -> bool {
        let Some(slot) = self.lights.get_mut(self.light_count) else {
            return false;
        };
        *slot = light;
        self.light_count += 1;
        true
    }
}

/// Evaluated settings for one view-relative MatCap light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MatCapLight {
    /// A unit direction in view-space XYZ, with +X right, +Y up, and +Z toward the camera.
    pub direction: [f32; 3],
    /// The cosine of the angular width of the light.
    pub cos_width: f32,
    /// The light intensity multiplier, from 0 through 8.
    pub intensity: f32,
    /// The light's sRGB color as RGB bytes.
    pub color: [u8; 3],
}

impl MatCapLight {
    pub(crate) fn from_angles(
        angle: f64,
        tilt: f64,
        width: f64,
        intensity: f32,
        color: [u8; 3],
    ) -> Self {
        let (angle_sin, angle_cos) = angle.to_radians().sin_cos();
        let (tilt_sin, tilt_cos) = tilt.to_radians().sin_cos();
        Self {
            direction: [tilt_sin * angle_cos, tilt_sin * angle_sin, tilt_cos]
                .map(|value| value as f32),
            cos_width: width.to_radians().cos() as f32,
            intensity,
            color,
        }
    }

    pub(crate) fn is_valid(self) -> bool {
        let length_sq: f32 = self.direction.iter().map(|value| value * value).sum();
        self.direction[2] >= 0.0
            && (length_sq - 1.0).abs() <= 1e-5
            && (0.0..1.0).contains(&self.cos_width)
            && (0.0..=MAX_LIGHT_INTENSITY).contains(&self.intensity)
    }
}
