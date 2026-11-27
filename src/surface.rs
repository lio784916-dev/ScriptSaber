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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Surface {
    pub texture: Option<ColorTexture>,
    pub normal_map: Option<NormalMap>,
    pub matcap: Option<MatCap>,
}

impl Surface {
    pub fn is_empty(self) -> bool {
        self.texture.is_none() && self.normal_map.is_none() && self.matcap.is_none()
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextureAxis {
    U = 0,
    V = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stripes {
    pub axis: TextureAxis,
    pub repeat: u32,
    pub colors: [[u8; 3]; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Noise {
    pub scale: f32,
    pub seed: u32,
}

impl Noise {
    pub fn new(scale: f32, seed: u32) -> Option<Self> {
        (scale.is_finite() && scale >= f32::MIN_POSITIVE).then_some(Self { scale, seed })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ColorTexture {
    Stripes(Stripes),
    Noise { noise: Noise, range: [f32; 2] },
}

impl ColorTexture {
    pub fn noise(noise: Noise, range: [f32; 2]) -> Option<Self> {
        let [min, max] = range;
        (min >= 0.0 && max <= 1.0 && min <= max).then_some(Self::Noise { noise, range })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NormalMap {
    pub noise: Noise,
    pub height: f32,
}

impl NormalMap {
    pub fn new(noise: Noise, height: f32) -> Option<Self> {
        (height.is_finite() && height >= f32::MIN_POSITIVE).then_some(Self { noise, height })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MatCap {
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
    pub fn lights(&self) -> &[MatCapLight] {
        &self.lights[..self.light_count]
    }

    pub fn add_light(&mut self, light: MatCapLight) -> bool {
        let Some(slot) = self.lights.get_mut(self.light_count) else {
            return false;
        };
        *slot = light;
        self.light_count += 1;
        true
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct MatCapLight {
    pub direction: [f32; 3],
    pub cos_width: f32,
    pub intensity: f32,
    pub color: [u8; 3],
}

impl MatCapLight {
    pub fn from_angles(angle: f64, tilt: f64, width: f64, intensity: f32, color: [u8; 3]) -> Self {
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

    pub fn is_valid(self) -> bool {
        let length_sq: f32 = self.direction.iter().map(|value| value * value).sum();
        self.direction[2] >= 0.0
            && (length_sq - 1.0).abs() <= 1e-5
            && (0.0..1.0).contains(&self.cos_width)
            && (0.0..=MAX_LIGHT_INTENSITY).contains(&self.intensity)
    }
}
