use scriptsaber_authoring::content::{ContentPaint, FrameBindings, SaberTrail};
use scriptsaber_model::{
    BladeColor, ColorTexture, FrameHand, FramePaint, GradientStop, MeshMaterial, TrailColor,
    TrailKind,
};

use crate::{AppError, PreviewMesh};
use scriptsaber_abi::{
    COLOR_FIXED, COLOR_PLAYER, ColorStop, EvaluatedPaint, MaterialInfo, PaintInfo, SaberInfo,
    TEXTURE_NOISE, TEXTURE_STRIPES, TrailInfo,
};

pub(crate) fn rgb(color: [u8; 3]) -> u32 {
    u32::from_le_bytes([color[0], color[1], color[2], 255])
}

fn color_source(color: BladeColor) -> (u32, u32) {
    match color {
        BladeColor::PlayerColor => (COLOR_PLAYER, 0),
        BladeColor::FixedSrgb(color) => (COLOR_FIXED, rgb(color)),
    }
}

pub(crate) fn material_info(material: MeshMaterial) -> MaterialInfo {
    let (color_source, color) = color_source(material.color);
    let mut info = MaterialInfo {
        color_source,
        color,
        emission: material.emission,
        metallic: material.metallic,
        roughness: material.roughness,
        fresnel: material.fresnel,
        bloom: material.bloom,
        unlit: u32::from(material.unlit),
        ..MaterialInfo::default()
    };
    match material.texture {
        Some(ColorTexture::Stripes(stripes)) => {
            info.texture = TEXTURE_STRIPES;
            info.stripe_axis = stripes.axis as u32;
            info.stripe_repeat = stripes.repeat;
            info.stripe_colors = stripes.colors.map(rgb);
        }
        Some(ColorTexture::Noise { noise, range }) => {
            info.texture = TEXTURE_NOISE;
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

fn color_stop(age: f32, source: BladeColor) -> ColorStop {
    let (color_source, color) = color_source(source);
    ColorStop {
        age,
        color_source,
        color,
    }
}

fn frame_paint(paint: FramePaint) -> PaintInfo {
    match paint {
        FramePaint::Solid(color) => solid(BladeColor::FixedSrgb(color)),
        FramePaint::Gradient(stops) => gradient(stops.stops()),
    }
}

fn trail_paint(paint: &TrailColor) -> PaintInfo {
    match paint {
        TrailColor::Solid(color) => solid(*color),
        TrailColor::Gradient(stops) => gradient(stops),
    }
}

fn solid(color: BladeColor) -> PaintInfo {
    let mut paint = PaintInfo {
        stop_count: 1,
        ..PaintInfo::default()
    };
    paint.stops[0] = color_stop(0.0, color);
    paint
}

fn gradient(stops: &[GradientStop]) -> PaintInfo {
    let mut paint = PaintInfo {
        stop_count: stops.len() as u32,
        ..PaintInfo::default()
    };
    for (output, stop) in paint.stops.iter_mut().zip(stops) {
        *output = color_stop(stop.position, stop.color);
    }
    paint
}

pub(crate) fn evaluated(paints: Vec<ContentPaint>) -> Vec<EvaluatedPaint> {
    paints
        .into_iter()
        .map(|(target, index, paint)| EvaluatedPaint {
            target,
            index,
            paint: frame_paint(paint),
        })
        .collect()
}

#[derive(Default, PartialEq)]
pub(crate) struct SaberContent {
    pub meshes: [Vec<PreviewMesh>; 2],
    pub trails: Vec<SaberTrail>,
    pub frame: Option<FrameBindings>,
}

impl SaberContent {
    pub fn info(&self, hand: FrameHand, enabled: bool, mask: u32) -> SaberInfo {
        SaberInfo {
            mesh_count: self.meshes(hand).len() as u32,
            trail_count: self.trails.len() as u32,
            enabled: u32::from(enabled),
            stock_trail: u32::from(self.trails.iter().any(|trail| {
                trail.definition.kind == TrailKind::Stock && trail.definition.visible
            })),
            event_mask: mask,
            reserved: 0,
        }
    }

    pub fn meshes(&self, hand: FrameHand) -> &[PreviewMesh] {
        &self.meshes[hand as usize]
    }

    pub fn trail(&self, index: u32) -> Result<&SaberTrail, AppError> {
        self.trails.get(index as usize).ok_or(AppError::NotFound)
    }
}

pub(crate) fn trail_info(trail: &SaberTrail) -> TrailInfo {
    let definition = &trail.definition;
    TrailInfo {
        kind: definition.kind() as u32,
        visible: u32::from(definition.visible()),
        blend: definition.blend() as u32,
        bottom_m: definition.bottom_m(),
        top_m: definition.top_m(),
        z_m: definition.z_m(),
        width_m: definition.width_m(),
        duration_s: definition.duration_s(),
        opacity: definition.opacity(),
        emission: definition.emission(),
        length_scale: trail.length_scale,
        duration_scale: trail.duration_scale,
        opacity_scale: trail.opacity_scale,
        has_color_override: u32::from(definition.has_color_override()),
        paint: trail_paint(definition.color()),
    }
}
