use std::panic::catch_unwind;

use crate::MeshDefinition;
use crate::surface::{
    ColorTexture, MAX_LIGHTS, MAX_STRIPE_REPEAT, MatCap, MatCapLight, Noise, NormalMap, Stripes,
    Surface, TextureAxis,
};

use super::{Status, decode_definition, input_bytes, valid_buffer};

const STRIPES: u32 = 1;
const NOISE: u32 = 2;
const NORMAL: u32 = 4;
const MATCAP: u32 = 8;
const VALID_FLAGS: u32 = STRIPES | NOISE | NORMAL | MATCAP;
pub(super) const SURFACE_BYTES: usize = 104;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct SurfaceResult {
    flags: u32,
    stripe_axis: u32,
    stripe_repeat: u32,
    stripe_a_srgb: u32,
    stripe_b_srgb: u32,
    color_noise_seed: u32,
    normal_seed: u32,
    matcap_srgb: u32,
    light_count: u32,
    color_noise_scale: f32,
    noise_range_min: f32,
    noise_range_max: f32,
    normal_scale: f32,
    normal_height: f32,
    light0: SurfaceLight,
    light1: SurfaceLight,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct SurfaceLight {
    dir_x: f32,
    dir_y: f32,
    dir_z: f32,
    cos_width: f32,
    intensity: f32,
    color_srgb: u32,
}

const _: () = assert!(std::mem::size_of::<SurfaceResult>() == SURFACE_BYTES);

impl From<&Surface> for SurfaceResult {
    fn from(surface: &Surface) -> Self {
        let mut result = Self::default();
        match surface.texture {
            Some(ColorTexture::Stripes(stripes)) => {
                result.flags |= STRIPES;
                result.stripe_axis = stripes.axis as u32;
                result.stripe_repeat = stripes.repeat;
                [result.stripe_a_srgb, result.stripe_b_srgb] = stripes.colors.map(pack_rgb);
            }
            Some(ColorTexture::Noise { noise, range }) => {
                result.flags |= NOISE;
                result.color_noise_seed = noise.seed;
                result.color_noise_scale = noise.scale;
                [result.noise_range_min, result.noise_range_max] = range;
            }
            None => {}
        }
        if let Some(normal) = surface.normal_map {
            result.flags |= NORMAL;
            result.normal_seed = normal.noise.seed;
            result.normal_scale = normal.noise.scale;
            result.normal_height = normal.height;
        }
        if let Some(matcap) = surface.matcap {
            result.flags |= MATCAP;
            result.matcap_srgb = pack_rgb(matcap.color);
            result.light_count = matcap.lights().len() as u32;
            let mut packed = [SurfaceLight::default(); MAX_LIGHTS];
            for (slot, light) in packed.iter_mut().zip(matcap.lights()) {
                let [dir_x, dir_y, dir_z] = light.direction;
                *slot = SurfaceLight {
                    dir_x,
                    dir_y,
                    dir_z,
                    cos_width: light.cos_width,
                    intensity: light.intensity,
                    color_srgb: pack_rgb(light.color),
                };
            }
            [result.light0, result.light1] = packed;
        }
        result
    }
}

impl SurfaceResult {
    fn validated(self) -> Option<Surface> {
        if self.flags & !VALID_FLAGS != 0 {
            return None;
        }
        let texture = match self.flags & (STRIPES | NOISE) {
            0 => None,
            STRIPES => {
                let axis = match self.stripe_axis {
                    0 => TextureAxis::U,
                    1 => TextureAxis::V,
                    _ => return None,
                };
                if !(1..=MAX_STRIPE_REPEAT).contains(&self.stripe_repeat) {
                    return None;
                }
                Some(ColorTexture::Stripes(Stripes {
                    axis,
                    repeat: self.stripe_repeat,
                    colors: [
                        unpack_rgb(self.stripe_a_srgb)?,
                        unpack_rgb(self.stripe_b_srgb)?,
                    ],
                }))
            }
            NOISE => Some(ColorTexture::noise(
                Noise::new(self.color_noise_scale, self.color_noise_seed)?,
                [self.noise_range_min, self.noise_range_max],
            )?),
            _ => return None,
        };
        let mut normal_map = None;
        if self.flags & NORMAL != 0 {
            normal_map = Some(NormalMap::new(
                Noise::new(self.normal_scale, self.normal_seed)?,
                self.normal_height,
            )?);
        }
        let mut matcap = None;
        if self.flags & MATCAP != 0 {
            if self.light_count > MAX_LIGHTS as u32 {
                return None;
            }
            let mut result = MatCap::default();
            result.color = unpack_rgb(self.matcap_srgb)?;
            for packed in [self.light0, self.light1]
                .into_iter()
                .take(self.light_count as usize)
            {
                let light = MatCapLight {
                    direction: [packed.dir_x, packed.dir_y, packed.dir_z],
                    cos_width: packed.cos_width,
                    intensity: packed.intensity,
                    color: unpack_rgb(packed.color_srgb)?,
                };
                if !light.is_valid() {
                    return None;
                }
                result.add_light(light);
            }
            matcap = Some(result);
        }
        let surface = Surface {
            texture,
            normal_map,
            matcap,
        };
        // Unused fields must carry their zero defaults.
        (Self::from(&surface) == self).then_some(surface)
    }
}

impl SurfaceLight {
    fn words(self) -> [u32; 6] {
        [
            self.dir_x.to_bits(),
            self.dir_y.to_bits(),
            self.dir_z.to_bits(),
            self.cos_width.to_bits(),
            self.intensity.to_bits(),
            self.color_srgb,
        ]
    }

    fn from_words([dir_x, dir_y, dir_z, cos_width, intensity, color_srgb]: [u32; 6]) -> Self {
        Self {
            dir_x: f32::from_bits(dir_x),
            dir_y: f32::from_bits(dir_y),
            dir_z: f32::from_bits(dir_z),
            cos_width: f32::from_bits(cos_width),
            intensity: f32::from_bits(intensity),
            color_srgb,
        }
    }
}

fn pack_rgb([red, green, blue]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, red, green, blue])
}

fn unpack_rgb(packed: u32) -> Option<[u8; 3]> {
    let [alpha, red, green, blue] = packed.to_be_bytes();
    (alpha == 0).then_some([red, green, blue])
}

pub(super) fn encode_surface(bytes: &mut Vec<u8>, surface: &Surface) {
    let result = SurfaceResult::from(surface);
    let fields = [
        result.flags,
        result.stripe_axis,
        result.stripe_repeat,
        result.stripe_a_srgb,
        result.stripe_b_srgb,
        result.color_noise_seed,
        result.normal_seed,
        result.matcap_srgb,
        result.light_count,
        result.color_noise_scale.to_bits(),
        result.noise_range_min.to_bits(),
        result.noise_range_max.to_bits(),
        result.normal_scale.to_bits(),
        result.normal_height.to_bits(),
    ];
    for word in fields
        .into_iter()
        .chain(result.light0.words())
        .chain(result.light1.words())
    {
        bytes.extend(word.to_le_bytes());
    }
}

pub(super) fn decode_surface(bytes: &[u8; SURFACE_BYTES]) -> Option<Surface> {
    let mut words = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes);
    let header = std::array::from_fn(|_| words.next().expect("surface header word"));
    let [
        flags,
        stripe_axis,
        stripe_repeat,
        stripe_a_srgb,
        stripe_b_srgb,
        color_noise_seed,
        normal_seed,
        matcap_srgb,
        light_count,
        color_noise_scale,
        noise_range_min,
        noise_range_max,
        normal_scale,
        normal_height,
    ] = header;
    let light0 = SurfaceLight::from_words(std::array::from_fn(|_| {
        words.next().expect("first light word")
    }));
    let light1 = SurfaceLight::from_words(std::array::from_fn(|_| {
        words.next().expect("second light word")
    }));
    SurfaceResult {
        flags,
        stripe_axis,
        stripe_repeat,
        stripe_a_srgb,
        stripe_b_srgb,
        color_noise_seed,
        normal_seed,
        matcap_srgb,
        light_count,
        color_noise_scale: f32::from_bits(color_noise_scale),
        noise_range_min: f32::from_bits(noise_range_min),
        noise_range_max: f32::from_bits(noise_range_max),
        normal_scale: f32::from_bits(normal_scale),
        normal_height: f32::from_bits(normal_height),
        light0,
        light1,
    }
    .validated()
}

/// Reads the surface effects of one mesh in source order.
///
/// # Safety
/// The input must be initialized and live in a single allocation for the call.
/// The result must be disjoint and exclusively writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn scriptsaber_mesh_surface_v1(
    definition: *const u8,
    definition_len: usize,
    index: u32,
    result: *mut SurfaceResult,
) -> Status {
    if !valid_buffer(result, 1) {
        return Status::InvalidArgument;
    }
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(SurfaceResult::default()) };
    if !valid_buffer(definition, definition_len) {
        return Status::InvalidArgument;
    }

    // SAFETY: The input range has been checked and the caller guarantees its contents.
    let bytes = unsafe { input_bytes(definition, definition_len) };
    let value = match catch_unwind(|| decode_definition(bytes)) {
        Ok(Some(value)) => value,
        Ok(None) => return Status::InvalidDefinition,
        Err(_) => return Status::InternalError,
    };
    let Some(surface) = value
        .meshes()
        .get(index as usize)
        .and_then(MeshDefinition::surface)
    else {
        return Status::PartMissing;
    };
    // SAFETY: The caller provides a writable result record.
    unsafe { result.write(surface.into()) };
    Status::Ok
}

#[cfg(test)]
mod tests {
    use crate::{BladeColor, FrameColor, build_mesh, native::encode_definition, open};

    use super::*;

    const FULL: &[u8] = include_bytes!("../../examples/design/etched-saber.scriptsaber");
    const MOTION: &[u8] = include_bytes!("../../examples/etched-saber-motion.scriptsaber");

    #[test]
    fn opens_the_full_design_with_surface_snapshots_and_motion() {
        let definition = open(FULL).unwrap();
        let encoded = encode_definition(&definition);
        assert_eq!(&encoded[..4], b"SSB\x09");
        let round_trip = decode_definition(&encoded).unwrap();
        assert_eq!(round_trip, definition);
        let names: Vec<_> = definition.meshes().iter().map(|mesh| mesh.name()).collect();
        assert_eq!(names, ["body", "rib", "handle", "collar"]);

        let motion = open(MOTION).unwrap();
        for (full, motion) in definition.meshes().iter().zip(motion.meshes()) {
            assert_eq!(build_mesh(full), build_mesh(motion));
        }
        let [body, rib, handle, collar] = definition.meshes() else {
            panic!("expected four meshes");
        };
        for (index, mesh) in definition.meshes().iter().enumerate() {
            let rust_surface = mesh.surface().unwrap();
            assert_eq!(
                surface(&encoded, index as u32, Status::Ok),
                SurfaceResult::from(rust_surface),
                "surface of {}",
                mesh.name(),
            );
        }
        for (mesh, rgb, emission) in [
            (body, [0x28, 0x63, 0xAD], 1.0),
            (rib, [0x27, 0x5D, 0x88], 1.5),
            (handle, [0x46, 0x53, 0x69], 1.0),
            (collar, [0xC7, 0xA6, 0x7A], 1.0),
        ] {
            assert_eq!(mesh.material().color, BladeColor::FixedSrgb(rgb));
            assert_eq!(mesh.material().emission, emission);
        }

        let steel = surface(&encoded, 0, Status::Ok);
        assert_eq!(surface(&encoded, 1, Status::Ok), steel);
        assert_eq!(surface(&encoded, 3, Status::Ok), steel);
        assert_eq!(steel.flags, NOISE | NORMAL | MATCAP);
        assert_eq!((steel.color_noise_seed, steel.normal_seed), (7, 7));
        assert_eq!(
            (
                steel.color_noise_scale,
                steel.normal_scale,
                steel.normal_height
            ),
            (0.0015, 0.0015, 0.00008)
        );
        assert_eq!((steel.noise_range_min, steel.noise_range_max), (0.82, 1.0));
        assert_eq!((steel.matcap_srgb, steel.light_count), (0xC6C6C6, 2));
        for (light, expected, intensity, rgb) in [
            (
                steel.light0,
                [-0.405580, 0.405580, 0.819152, 0.978148],
                1.0,
                0xFFFFFF,
            ),
            (
                steel.light1,
                [0.526541, -0.627507, 0.573576, 0.906308],
                0.4,
                0xA3CFFF,
            ),
        ] {
            let values = [light.dir_x, light.dir_y, light.dir_z, light.cos_width];
            for (actual, expected) in values.into_iter().zip(expected) {
                assert!((actual - expected).abs() < 1e-6);
            }
            assert_eq!((light.intensity, light.color_srgb), (intensity, rgb));
        }
        let grip = surface(&encoded, 2, Status::Ok);
        assert_eq!(
            grip,
            SurfaceResult {
                flags: STRIPES,
                stripe_axis: 1,
                stripe_repeat: 12,
                stripe_a_srgb: 0xFFFFFF,
                stripe_b_srgb: 0x808080,
                ..SurfaceResult::default()
            }
        );

        let frame = round_trip.frame_program().unwrap();
        let mut updates = [FrameColor::default(); 2];
        assert_eq!(frame.evaluate(4.0, &mut updates), Ok(2));
        assert_eq!(
            updates,
            [
                FrameColor {
                    mesh_index: 0,
                    color_srgb: [0x3D, 0xAC, 0xD6],
                },
                FrameColor {
                    mesh_index: 1,
                    color_srgb: [0x54, 0xA3, 0xBD],
                },
            ]
        );
        assert_eq!(surface(&encoded, 1, Status::Ok), steel);
    }

    #[test]
    fn copies_named_patterns_by_value_and_keeps_disabled_records_empty() {
        let source = br#"
            let black = #010203
            let texture = texture.noise(scale = 1cm, seed = 4294967295)
            let grain = texture.range(0.25, 0.5)
            let normal = texture.toNormal(height = 1mm)
            let first = texture.stripes(along = u, repeat = 256, colors = (black, #FFFFFF))
            let paint = material().normalMap(normal).texture(first)
            let plain = material().emission(2)
            let grainPaint = material().texture(grain)
            blade {
                let b = box(1mm, 1mm, 1mm).material(paint).color(black)
                let c = box(1mm, 1mm, 1mm).material(paint).material(plain)
                let d = box(1mm, 1mm, 1mm).material(grainPaint)
            }
            grip {}
            trail {}
            on frame {}
        "#;
        let definition = open(source).unwrap();
        let encoded = encode_definition(&definition);
        assert_eq!(&encoded[..4], b"SSB\x09");
        let decoded = decode_definition(&encoded).unwrap();
        assert_eq!(decoded, definition);
        assert!(decoded.frame.is_none());
        assert!(definition.meshes()[1].surface().is_none());
        let first = surface(&encoded, 0, Status::Ok);
        assert_eq!(
            first,
            SurfaceResult {
                flags: STRIPES | NORMAL,
                stripe_axis: 0,
                stripe_repeat: 256,
                stripe_a_srgb: 0x010203,
                stripe_b_srgb: 0xFFFFFF,
                normal_seed: u32::MAX,
                normal_scale: 0.01,
                normal_height: 0.001,
                ..SurfaceResult::default()
            }
        );
        assert_eq!(
            surface(&encoded, 1, Status::PartMissing),
            SurfaceResult::default()
        );
        assert_eq!(
            surface(&encoded, 2, Status::Ok),
            SurfaceResult {
                flags: NOISE,
                color_noise_seed: u32::MAX,
                color_noise_scale: 0.01,
                noise_range_min: 0.25,
                noise_range_max: 0.5,
                ..SurfaceResult::default()
            }
        );
        assert_eq!(
            surface(&encoded, 3, Status::PartMissing),
            SurfaceResult::default()
        );
        let motion = encode_definition(&open(MOTION).unwrap());
        assert_eq!(
            surface(&motion, 1, Status::PartMissing),
            SurfaceResult::default()
        );
    }

    #[test]
    fn rejects_malformed_surface_records_and_incomplete_sections() {
        let encoded = encode_definition(&open(FULL).unwrap());
        let mesh_length = u64::from_le_bytes(encoded[4..12].try_into().unwrap()) as usize;
        let first = 28 + mesh_length;
        let handle = first + 2 * SURFACE_BYTES;
        let frame = first + 4 * SURFACE_BYTES;
        for damaged_len in [
            4,
            12,
            19,
            first - 1,
            first,
            frame - 1,
            frame,
            encoded.len() - 1,
        ] {
            assert_eq!(
                surface(&encoded[..damaged_len], 0, Status::InvalidDefinition),
                SurfaceResult::default()
            );
        }
        for (field, value) in [
            (first, 0x40),
            (first, STRIPES | NOISE),
            (first + 4, 1),
            (first + 28, 0x01FFFFFF),
            (first + 32, 3),
            (first + 36, f32::MIN_POSITIVE.to_bits() - 1),
            (first + 40, f32::NAN.to_bits()),
            (first + 44, 0.5f32.to_bits()),
            (first + 52, 0),
            (first + 56, 0),
            (first + 68, 1.0f32.to_bits()),
            (handle + 4, 2),
            (handle + 8, 0),
            (handle + 16, 0x01000000),
        ] {
            let mut corrupted = encoded.clone();
            corrupted[field..field + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(
                surface(&corrupted, 0, Status::InvalidDefinition),
                SurfaceResult::default(),
                "corrupt field at {field}"
            );
        }
        let mut extended = encoded;
        extended.push(0);
        assert_eq!(
            surface(&extended, 0, Status::InvalidDefinition),
            SurfaceResult::default()
        );
    }

    fn surface(encoded: &[u8], index: u32, expected: Status) -> SurfaceResult {
        let mut result = SurfaceResult {
            flags: u32::MAX,
            ..SurfaceResult::default()
        };
        // SAFETY: The initialized input and writable record are live and disjoint.
        let status = unsafe {
            scriptsaber_mesh_surface_v1(encoded.as_ptr(), encoded.len(), index, &mut result)
        };
        assert_eq!(status as i32, expected as i32);
        result
    }
}
