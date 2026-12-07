use scriptsaber_core::{
    BladeColor, ColorTexture, FramePaint, GradientStop, MeshMaterial, TrailColor,
};

pub(crate) fn rgb(color: [u8; 3]) -> u32 {
    u32::from_le_bytes([color[0], color[1], color[2], 255])
}

fn color_source(color: BladeColor) -> (u32, u32) {
    match color {
        BladeColor::PlayerColor => (1, 0),
        BladeColor::FixedSrgb(color) => (0, rgb(color)),
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MaterialInfo {
    pub color_source: u32,
    pub color: u32,
    pub emission: f32,
    pub metallic: f32,
    pub roughness: f32,
    pub fresnel: f32,
    pub bloom: f32,
    pub lighting: u32,
    pub texture: u32,
    pub stripe_axis: u32,
    pub stripe_repeat: u32,
    pub stripe_colors: [u32; 2],
    pub noise_scale: f32,
    pub noise_seed: u32,
    pub noise_range: [f32; 2],
    pub normal_map: u32,
    pub normal_scale: f32,
    pub normal_seed: u32,
    pub normal_height: f32,
}

impl From<MeshMaterial> for MaterialInfo {
    fn from(material: MeshMaterial) -> Self {
        let (color_source, color) = color_source(material.color);
        let mut info = Self {
            color_source,
            color,
            emission: material.emission,
            metallic: material.metallic,
            roughness: material.roughness,
            fresnel: material.fresnel,
            bloom: material.bloom,
            lighting: u32::from(material.lighting_enabled),
            ..Self::default()
        };
        match material.texture {
            Some(ColorTexture::Stripes(stripes)) => {
                info.texture = 1;
                info.stripe_axis = stripes.axis as u32;
                info.stripe_repeat = stripes.repeat;
                info.stripe_colors = stripes.colors.map(rgb);
            }
            Some(ColorTexture::Noise { noise, range }) => {
                info.texture = 2;
                info.noise_scale = noise.scale;
                info.noise_seed = noise.seed;
                info.noise_range = range;
            }
            None => {}
        }
        if let Some(map) = material.normal_map {
            info.normal_map = 1;
            info.normal_scale = map.noise.scale;
            info.normal_seed = map.noise.seed;
            info.normal_height = map.height;
        }
        info
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColorStop {
    pub age: f32,
    pub color_source: u32,
    pub color: u32,
}

impl ColorStop {
    fn from_source(age: f32, source: BladeColor) -> Self {
        let (color_source, color) = color_source(source);
        Self {
            age,
            color_source,
            color,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PaintInfo {
    pub stop_count: u32,
    pub stops: [ColorStop; 4],
}

impl PaintInfo {
    pub fn from_paint(paint: FramePaint) -> Self {
        match paint {
            FramePaint::Solid(color) => Self::solid(BladeColor::FixedSrgb(color)),
            FramePaint::Gradient(gradient) => Self::gradient(gradient.stops()),
        }
    }

    pub fn from_trail(paint: &TrailColor) -> Self {
        match paint {
            TrailColor::Solid(color) => Self::solid(*color),
            TrailColor::Gradient(stops) => Self::gradient(stops),
        }
    }

    fn solid(color: BladeColor) -> Self {
        let mut paint = Self {
            stop_count: 1,
            ..Self::default()
        };
        paint.stops[0] = ColorStop::from_source(0.0, color);
        paint
    }

    fn gradient(stops: &[GradientStop]) -> Self {
        let mut paint = Self {
            stop_count: stops.len() as u32,
            ..Self::default()
        };
        for (output, stop) in paint.stops.iter_mut().zip(stops) {
            *output = ColorStop::from_source(stop.position, stop.color);
        }
        paint
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SaberInfo {
    pub mesh_count: u32,
    pub trail_count: u32,
    pub stock_body: u32,
    pub stock_trail: u32,
    pub stock_body_length_scale: f32,
    pub stock_body_thickness_scale: f32,
    pub event_mask: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrailInfo {
    pub kind: u32,
    pub blend: u32,
    pub visible: u32,
    pub bottom_m: f32,
    pub top_m: f32,
    pub z_m: f32,
    pub width_m: f32,
    pub duration_s: f32,
    pub opacity: f32,
    pub emission: f32,
    pub length_scale: f32,
    pub duration_scale: f32,
    pub opacity_scale: f32,
    pub has_color_override: u32,
    pub paint: PaintInfo,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EvaluatedPaint {
    pub target: u32,
    pub index: u32,
    pub paint: PaintInfo,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrailColorSample {
    pub color: u32,
    pub bloom_alpha: f32,
}
