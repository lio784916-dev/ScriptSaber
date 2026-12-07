use scriptsaber_core::{ColorTexture, NormalMap, Stripes, TextureAxis, TextureValue};

use crate::{
    editor::{LABEL_LIMIT, single_line},
    render_data::rgb,
    settings::Language,
    ui::{Painter, Rect, ellipsize},
};

use super::screen::{BUTTON_PADDING, HEADING_SIZE, MUTED, heading, text};

const CAPTION_HEIGHT: f32 = 23.0;
const GAP: f32 = 8.0;
const CELL_SIZE: f32 = 3.0;
const MAX_CELLS: usize = 96;
// Keep the combined normal preview below the same vertex budget as one full image.
const NORMAL_CELLS: usize = 84;
const SPHERE_CELLS: usize = 44;
const NOISE_RADIUS: f32 = 20.0;
const FRONT: [f32; 3] = [0.0, -1.0, 0.0];

#[derive(Clone, Copy, PartialEq)]
enum Image {
    Slice(TextureValue),
    Sphere(NormalMap),
}

#[derive(Default)]
pub(super) struct TexturePreview {
    pub pointer: Option<[f32; 2]>,
    slice: Raster,
    sphere: Raster,
}

impl TexturePreview {
    pub fn draw(
        &mut self,
        painter: &mut Painter<'_>,
        panel: Rect,
        texture: Option<(&str, TextureValue)>,
        language: Language,
    ) {
        let row = |n: f32| {
            Rect::new(
                panel.left(),
                panel.top() + n * CAPTION_HEIGHT,
                panel.right(),
                panel.top() + (n + 1.0) * CAPTION_HEIGHT,
            )
            .intersect(panel)
        };
        let Some((name, value)) = texture else {
            text(
                painter,
                row(0.0),
                language.text("No textures", "テクスチャはありません"),
                MUTED,
            );
            return;
        };
        let (kind, scale) = match value {
            TextureValue::Color(ColorTexture::Stripes(_)) => ("stripes", None),
            TextureValue::Noise(noise) | TextureValue::Color(ColorTexture::Noise { noise, .. }) => {
                ("noise", Some(noise.scale))
            }
            TextureValue::Normal(map) => ("normal", Some(map.noise.scale)),
        };
        let area = Rect::new(
            panel.left(),
            row(1.0).bottom(),
            panel.right(),
            panel.bottom(),
        )
        .inset(GAP);
        let preview = if let TextureValue::Normal(map) = value {
            let ratio = SPHERE_CELLS as f32 / NORMAL_CELLS as f32;
            let side = area.height().min((area.width() - GAP) / (1.0 + ratio));
            let small_side = side * ratio;
            let left = area.left() + (area.width() - side - GAP - small_side) * 0.5;
            let center_y = (area.top() + area.bottom()) * 0.5;
            let slice = square([left + side * 0.5, center_y], side);
            let sphere = square(
                [slice.right() + GAP + small_side * 0.5, center_y],
                small_side,
            );
            self.slice
                .draw(
                    painter,
                    slice,
                    Image::Slice(value),
                    NORMAL_CELLS,
                    self.pointer,
                )
                .or(self.sphere.draw(
                    painter,
                    sphere,
                    Image::Sphere(map),
                    SPHERE_CELLS,
                    self.pointer,
                ))
        } else {
            let center = [
                (area.left() + area.right()) * 0.5,
                (area.top() + area.bottom()) * 0.5,
            ];
            let side = area.width().min(area.height());
            self.slice.draw(
                painter,
                square(center, side),
                Image::Slice(value),
                MAX_CELLS,
                self.pointer,
            )
        };
        let name = single_line(name, LABEL_LIMIT);
        let mut suffix = match scale {
            Some(scale) => format!(
                " · {kind} · {} mm",
                measurement(2000.0 * f64::from(NOISE_RADIUS) * f64::from(scale))
            ),
            None => format!(" · {kind}"),
        };
        if matches!(value, TextureValue::Normal(_)) {
            suffix.push_str(&format!(" · ×{}", measurement(self.slice.normal_gain)));
        }
        let name_width =
            panel.width() - 2.0 * BUTTON_PADDING - painter.atlas.measure(&suffix, HEADING_SIZE);
        let name = ellipsize(painter.atlas, &name, name_width, HEADING_SIZE);
        let title = format!("{name}{suffix}");
        heading(painter, row(0.0), &title, false);

        if let Some((uv, [r, g, b])) = preview {
            let place = if let Some(scale) = scale {
                let [x, z] =
                    lattice_xz(uv).map(|n| measurement(f64::from(n) * f64::from(scale) * 1000.0));
                format!("x {x} z {z} mm")
            } else {
                format!("u {:.4} v {:.4}", uv[0], uv[1])
            };
            painter.label(
                &format!("{place} · RGB {r},{g},{b}"),
                row(1.0),
                BUTTON_PADDING,
                16.0,
                MUTED,
            );
        }
    }
}

fn square([x, y]: [f32; 2], side: f32) -> Rect {
    let half = side.max(0.0) * 0.5;
    Rect::new(x - half, y - half, x + half, y + half)
}

fn measurement(value: f64) -> String {
    if value != 0.0 && !(0.001..1_000_000.0).contains(&value.abs()) {
        format!("{value:.3e}")
    } else {
        format!("{value:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

#[derive(Default)]
struct Raster {
    key: Option<(Image, usize)>,
    pixels: Vec<Option<[u8; 3]>>,
    normal_gain: f64,
}

impl Raster {
    fn draw(
        &mut self,
        painter: &mut Painter<'_>,
        rect: Rect,
        image: Image,
        max: usize,
        pointer: Option<[f32; 2]>,
    ) -> Option<([f32; 2], [u8; 3])> {
        let size = ((rect.width() / CELL_SIZE) as usize).min(max);
        if size == 0 {
            self.key = None;
            self.normal_gain = 0.0;
            return None;
        }
        let center = |column: usize, row: usize| {
            [
                (column as f32 + 0.5) / size as f32,
                1.0 - (row as f32 + 0.5) / size as f32,
            ]
        };
        let normal_slice = matches!(image, Image::Slice(TextureValue::Normal(_)));
        let footprint = 1.0 / size as f32;
        if self.key != Some((image, size)) {
            let samples = (0..size * size).map(|index| center(index % size, index / size));
            self.pixels.clear();
            if let Image::Slice(TextureValue::Normal(map)) = image {
                let deltas: Vec<_> = samples
                    .map(|uv| {
                        let n = slice_normal(map, uv);
                        std::array::from_fn(|axis| n[axis] - FRONT[axis])
                    })
                    .collect();
                let (gain, colors) = highlight_normals(&deltas);
                self.normal_gain = gain;
                self.pixels.extend(colors.map(Some));
            } else {
                self.pixels
                    .extend(samples.map(|uv| pixel(image, uv, footprint)));
            }
            self.key = Some((image, size));
        }
        let cell = rect.width() / size as f32;
        for (index, color) in self.pixels.iter().enumerate() {
            if let Some(color) = color {
                let x = (index % size) as f32;
                let y = (index / size) as f32;
                painter.fill(
                    Rect::new(
                        rect.left() + x * cell,
                        rect.top() + y * cell,
                        rect.left() + (x + 1.0) * cell,
                        rect.top() + (y + 1.0) * cell,
                    ),
                    rgb(*color),
                );
            }
        }
        let [x, y] = pointer.filter(|&point| rect.contains(point))?;
        let column = (((x - rect.left()) / cell) as usize).min(size - 1);
        let row = (((y - rect.top()) / cell) as usize).min(size - 1);
        let uv = center(column, row);
        let color = if normal_slice {
            pixel(image, uv, footprint)
        } else {
            self.pixels[row * size + column]
        };
        color.map(|color| (uv, color))
    }
}

pub(super) fn highlight_normals(deltas: &[[f32; 3]]) -> (f64, impl Iterator<Item = [u8; 3]> + '_) {
    let peak = deltas
        .iter()
        .flatten()
        .map(|axis| axis.abs())
        .fold(0.0, f32::max);
    let (divisor, gain) = if peak == 0.0 {
        (1.0, 0.0)
    } else {
        (peak, f64::from(peak).recip())
    };
    let colors = deltas
        .iter()
        .map(move |delta| delta.map(|axis| byte((axis / divisor) * 0.5 + 0.5)));
    (gain, colors)
}

fn slice_normal(map: NormalMap, uv: [f32; 2]) -> [f32; 3] {
    let [x, z] = lattice_xz(uv);
    perturb(FRONT, sample_noise([x, 0.0, z], map.noise.seed).1, map)
}

fn pixel(image: Image, uv: [f32; 2], footprint: f32) -> Option<[u8; 3]> {
    let [x, z] = lattice_xz(uv);
    let plane = [x, 0.0, z];
    Some(match image {
        Image::Slice(TextureValue::Color(ColorTexture::Stripes(stripes))) => {
            stripe(stripes, uv, footprint).map(linear_byte)
        }
        Image::Slice(TextureValue::Noise(noise)) => {
            [linear_byte(sample_noise(plane, noise.seed).0); 3]
        }
        Image::Slice(TextureValue::Color(ColorTexture::Noise {
            noise,
            range: [min, max],
        })) => [linear_byte(lerp(min, max, sample_noise(plane, noise.seed).0)); 3],
        Image::Slice(TextureValue::Normal(map)) => {
            slice_normal(map, uv).map(|axis| byte(axis * 0.5 + 0.5))
        }
        Image::Sphere(map) => {
            let x = x / NOISE_RADIUS;
            let z = z / NOISE_RADIUS;
            let depth_sq = 1.0 - x * x - z * z;
            if depth_sq < 0.0 {
                return None;
            }
            let n = [x, -depth_sq.sqrt(), z];
            let gradient = sample_noise(n.map(|axis| axis * NOISE_RADIUS), map.noise.seed).1;
            let n = perturb(n, gradient, map);
            let light = normalize([-0.35, -0.75, 0.65]);
            [linear_byte(0.16 + 0.84 * dot(n, light).max(0.0)); 3]
        }
    })
}

fn lattice_xz(uv: [f32; 2]) -> [f32; 2] {
    // Both images are defined in multiples of scale, so position / scale
    // simplifies to this expression, even for extreme representable scales.
    uv.map(|axis| (2.0 * axis - 1.0) * NOISE_RADIUS)
}

// Surface.shader, renderer.cpp and shaders.js integrate each stripe over
// the sample's footprint and mix the source colors in linear RGB.
fn stripe(stripes: Stripes, uv: [f32; 2], footprint: f32) -> [f32; 3] {
    let repeat = stripes.repeat as f32;
    let coordinate = uv[match stripes.axis {
        TextureAxis::U => 0,
        TextureAxis::V => 1,
    }];
    let phase = coordinate * repeat;
    let footprint = footprint * repeat;
    let coverage = if footprint < 1024.0 && phase.abs() < 4194304.0 {
        let phase = fract(phase);
        let width = footprint.max(0.001);
        let integral = |p: f32| 0.5 * p.floor() + (fract(p) - 0.5).max(0.0);
        ((integral(phase + 0.5 * width) - integral(phase - 0.5 * width)) / width).clamp(0.0, 1.0)
    } else {
        0.5
    };
    std::array::from_fn(|axis| {
        lerp(
            srgb_linear(stripes.colors[0][axis]),
            srgb_linear(stripes.colors[1][axis]),
            coverage,
        )
    })
}

fn sample_noise(p: [f32; 3], seed: u32) -> (f32, [f32; 3]) {
    if !p.iter().all(|v| v.abs() < 4194304.0) {
        return (0.5, [0.0; 3]);
    }
    let [x, y, z] = p.map(|v| v.floor() as i32);
    let fraction = p.map(fract);
    let [bx, by, bz] = fraction.map(|f| f * f * (3.0 - 2.0 * f));
    let slope = fraction.map(|f| 6.0 * f * (1.0 - f));
    let [a, b, c, d, e, f, g, h] = std::array::from_fn(|corner| {
        lattice_value(
            [
                x + (corner & 1) as i32,
                y + ((corner >> 1) & 1) as i32,
                z + (corner >> 2) as i32,
            ],
            seed,
        )
    });
    let (ab, cd, ef, gh) = (
        lerp(a, b, bx),
        lerp(c, d, bx),
        lerp(e, f, bx),
        lerp(g, h, bx),
    );
    let (bottom, top) = (lerp(ab, cd, by), lerp(ef, gh, by));
    let gradient = [
        lerp(lerp(b - a, d - c, by), lerp(f - e, h - g, by), bz),
        lerp(cd - ab, gh - ef, bz),
        top - bottom,
    ];
    (
        lerp(bottom, top, bz),
        std::array::from_fn(|axis| gradient[axis] * slope[axis]),
    )
}

fn lattice_value([x, y, z]: [i32; 3], seed: u32) -> f32 {
    let mut hash = seed
        ^ (x as u32).wrapping_mul(0x8da6b343)
        ^ (y as u32).wrapping_mul(0xd8163841)
        ^ (z as u32).wrapping_mul(0xcb1ab31f);
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x85ebca6b);
    hash = (hash ^ (hash >> 13)).wrapping_mul(0xc2b2ae35);
    ((hash ^ (hash >> 16)) >> 8) as f32 * (1.0 / 16777215.0)
}

fn perturb(n: [f32; 3], gradient: [f32; 3], map: NormalMap) -> [f32; 3] {
    let scale = map.noise.scale;
    let divisor = scale.max(map.height);
    let projection = dot(n, gradient);
    let shifted = std::array::from_fn(|axis| {
        let tangent = gradient[axis] - n[axis] * projection;
        n[axis] * (scale / divisor) - tangent * (map.height / divisor)
    });
    if dot(shifted, shifted) > 1e-30 {
        normalize(shifted)
    } else {
        n
    }
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = dot(v, v).sqrt();
    v.map(|component| component / len)
}

fn srgb_linear(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_byte(value: f32) -> u8 {
    byte(if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    })
}

fn byte(value: f32) -> u8 {
    (255.0 * value.clamp(0.0, 1.0)).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, ui::UiMesh};
    use scriptsaber_core::{GeometryChange, geometry_steps};

    fn etched_textures() -> [TextureValue; 4] {
        let source = include_bytes!("../../../examples/etched-saber.scriptsaber");
        geometry_steps(source)
            .unwrap()
            .into_iter()
            .filter_map(|step| match step.change {
                GeometryChange::Texture(value) => Some(value),
                _ => None,
            })
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    }

    #[test]
    fn etched_texture_pixels_match_shader_reference_values() {
        let [raw, ranged, normal, stripes] = etched_textures();
        // At v=0.125 the footprint straddles the boundary at phase 1.5.
        // The two sRGB literals contribute equal linear-light weights.
        assert_eq!(
            pixel(Image::Slice(stripes), [0.25, 0.125], 1.0 / 96.0),
            Some([205; 3])
        );
        assert_eq!(
            pixel(Image::Slice(stripes), [0.25, 0.1], 1.0 / 96.0),
            Some([255; 3])
        );

        // At (-6.25, 0, 3.75) in lattice coordinates, the reference
        // interpolation gives 0.3134094 and gradient (-0.5601364, 0, 0.1352857).
        let uv = [0.34375, 0.59375];
        assert_eq!(pixel(Image::Slice(raw), uv, 1.0 / 96.0), Some([152; 3]));
        assert_eq!(pixel(Image::Slice(ranged), uv, 1.0 / 96.0), Some([241; 3]));
        assert_eq!(
            pixel(Image::Slice(normal), uv, 1.0 / 96.0),
            Some([131, 0, 127])
        );
    }

    #[test]
    fn texture_quads_fit_the_panel_and_share_a_vertex_budget() {
        let [_, _, normal, stripes] = etched_textures();
        let mut app = App::new().unwrap();
        let mut preview = TexturePreview::default();
        let mut draw = |value, clip| {
            let mut painter = Painter {
                mesh: UiMesh::default(),
                atlas: &mut app.atlas,
                clip,
            };
            preview.draw(&mut painter, clip, Some(("texture", value)), Language::En);
            painter
                .mesh
                .vertices
                .iter()
                .filter(|vertex| vertex.kind == crate::ui::UI_SOLID)
                .count()
        };
        let large = Rect::new(0.0, 0.0, 1000.0, 800.0);
        assert_eq!(draw(stripes, large), 4 * 96 * 96);
        let both = draw(normal, large);
        assert!(both > 4 * NORMAL_CELLS * NORMAL_CELLS);
        assert!(both <= 4 * 96 * 96);
        let small = draw(stripes, Rect::new(0.0, 0.0, 100.0, 800.0));
        assert_eq!(small, 4 * 28 * 28);
    }
}
