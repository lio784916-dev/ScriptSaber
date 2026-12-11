use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use crate::{
    BladeColor, Dimension, MeshDefinition, TextureValue,
    surface::{
        ColorTexture, MAX_STRIPE_REPEAT, MeshMaterial, Noise, NormalMap, REMOVED_MATCAP, Stripes,
        TextureAxis,
    },
};

use super::{Diagnostic, GlobalValue, Parser, SceneMaterial, TextureReference};

pub(super) const UNLIT_CONFLICT: &str = "`.unlit()` cannot be combined with `.metallic()`, `.roughness()`, `.fresnel()`, or `.normalMap()` on the same material";

pub(super) struct MaterialBinding {
    pub value: MeshMaterial,
    pub has_explicit_optics: bool,
}

#[derive(Clone, Copy)]
pub(super) struct SurfaceBinding<'a, 'm> {
    pub name: &'a str,
    pub start: usize,
    pub meshes: &'m [MeshDefinition],
}

impl TextureValue {
    fn into_texture(self) -> Option<ColorTexture> {
        match self {
            Self::Noise(noise) => ColorTexture::noise(noise, [0.0, 1.0]),
            Self::Color(texture) => Some(texture),
            Self::Normal(_) => None,
        }
    }
}

impl<'a> Parser<'a> {
    pub(super) fn material_chain(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
        binding: SurfaceBinding<'a, '_>,
    ) -> Result<MaterialBinding, Diagnostic> {
        let start = self.offset;
        let location = self.material_location(start);
        let name = location.map(|_| Arc::<str>::from(binding.name));
        self.word("material")?;
        self.punctuation('(')?;
        self.punctuation(')')?;
        let mut material = MeshMaterial::default();
        let mut has_explicit_optics = false;
        if let Some(name) = &name {
            self.record_material_step(
                location,
                start,
                "material",
                SceneMaterial {
                    name: Arc::clone(name),
                    value: material,
                },
            );
        }
        self.record_scene_meshes(binding.meshes, None);
        let mut seen = HashSet::new();
        let references = self.texture_reference_count();
        let mut end = self.offset;
        self.skip_trivia();
        while self.consume('.') {
            let (method, start) = self.operation_method(None)?;
            let location = self.material_location(start);
            if method == "matcap" {
                return Err(self.error(start, REMOVED_MATCAP));
            }
            if !seen.insert(method) {
                return Err(self.error(start, format!("duplicate material property `{method}`")));
            }
            let optical = matches!(method, "metallic" | "roughness" | "fresnel" | "normalMap");
            if (optical && material.unlit) || (method == "unlit" && has_explicit_optics) {
                return Err(self.error(start, UNLIT_CONFLICT));
            }
            has_explicit_optics |= optical;
            let reference = self.texture_reference_count();
            self.punctuation('(')?;
            match method {
                "color" => material.color = self.named_color(globals, |_| false)?,
                "emission" => material.emission = self.emission()?,
                "unlit" => material.unlit = true,
                "metallic" | "roughness" | "fresnel" => {
                    let value = self.material_scalar(globals, method)?;
                    match method {
                        "metallic" => material.metallic = value,
                        "roughness" => material.roughness = value,
                        _ => material.fresnel = value,
                    }
                }
                "bloom" => material.bloom = self.material_scalar(globals, method)?,
                "texture" => {
                    self.skip_trivia();
                    let start = self.offset;
                    let texture = self
                        .pattern_expression(globals, binding, false)?
                        .into_texture()
                        .ok_or_else(|| {
                            self.error(
                                start,
                                "texture requires a color pattern such as stripes or noise",
                            )
                        })?;
                    material.texture = Some(texture);
                }
                "normalMap" => {
                    self.skip_trivia();
                    let start = self.offset;
                    let TextureValue::Normal(normal) =
                        self.pattern_expression(globals, binding, false)?
                    else {
                        return Err(self.error(
                            start,
                            "normalMap requires noise converted with `toNormal(height = ...)`",
                        ));
                    };
                    material.normal_map = Some(normal);
                }
                _ => {
                    return Err(self.error(
                        start,
                        "expected `color`, `emission`, `unlit`, `metallic`, `roughness`, `fresnel`, `bloom`, `texture`, or `normalMap`",
                    ));
                }
            }
            self.punctuation(')')?;
            end = self.offset;
            if let Some(name) = &name {
                self.record_material_step(
                    location,
                    start,
                    method,
                    SceneMaterial {
                        name: Arc::clone(name),
                        value: material,
                    },
                );
            }
            self.record_scene_meshes(binding.meshes, None);
            if let Some(trace) = &mut self.geometry_trace
                && let Some(texture) = trace.texture_references.get_mut(reference)
            {
                texture.span = start..end;
            }
            self.skip_trivia();
        }
        if let Some(trace) = &mut self.geometry_trace
            && let Some(reference) = trace.texture_references.get(references)
        {
            trace.material_textures.insert(binding.name, references);
            trace.texture_references.push(TextureReference {
                span: binding.start..end,
                ..reference.clone()
            });
        }
        if let Some(name) = name {
            self.record_material_reference(
                binding.start..end,
                SceneMaterial {
                    name,
                    value: material,
                },
            );
        }
        Ok(MaterialBinding {
            value: material,
            has_explicit_optics,
        })
    }

    pub(super) fn pattern_expression(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
        binding: SurfaceBinding<'a, '_>,
        is_binding: bool,
    ) -> Result<TextureValue, Diagnostic> {
        let (name, name_start) = self.identifier()?;
        let mut end = self.offset;
        let mut target = if is_binding { binding.name } else { name };
        let named = match globals.get(name) {
            Some(GlobalValue::Pattern(pattern)) => Some(*pattern),
            _ => None,
        };
        self.skip_trivia();
        let mut pattern = if name == "texture" && self.consume('.') {
            let (member, start) = self.identifier()?;
            let previous = self.begin_suboperation(start, member);
            let result = match (member, named) {
                ("noise", _) => TextureValue::Noise(self.noise_expression()?),
                ("stripes", _) => {
                    TextureValue::Color(ColorTexture::Stripes(self.stripes_expression(globals)?))
                }
                (method, Some(pattern)) => self.pattern_method(pattern, method, start)?,
                ("range" | "toNormal", None) => {
                    return Err(self.error(name_start, "unknown texture pattern `texture`"));
                }
                _ => return Err(self.error(start, "expected `texture.noise` or `texture.stripes`")),
            };
            target = binding.name;
            end = self.offset;
            self.record_texture(start, member, target, result, binding.meshes);
            self.restore_operation(previous);
            result
        } else {
            named.ok_or_else(|| {
                self.error(name_start, format!("unknown texture pattern `{name}`"))
            })?
        };
        self.skip_trivia();
        if self.consume('.') {
            let (method, start) = self.identifier()?;
            pattern = self.pattern_method(pattern, method, start)?;
            target = binding.name;
            end = self.offset;
            self.record_texture(start, method, target, pattern, binding.meshes);
        }
        if let Some(trace) = &mut self.geometry_trace {
            trace.texture_references.push(TextureReference {
                span: (if is_binding {
                    binding.start
                } else {
                    name_start
                })..end,
                name: target.into(),
                value: pattern,
            });
        }
        Ok(pattern)
    }

    fn pattern_method(
        &mut self,
        pattern: TextureValue,
        method: &'a str,
        start: usize,
    ) -> Result<TextureValue, Diagnostic> {
        let previous = self.begin_suboperation(start, method);
        let TextureValue::Noise(noise) = pattern else {
            return Err(self.error(start, "only noise supports `range` and `toNormal`"));
        };
        let result = match method {
            "range" => {
                self.punctuation('(')?;
                let (min_start, min) = self.surface_decimal()?;
                self.punctuation(',')?;
                let (max_start, max) = self.surface_decimal()?;
                self.punctuation(')')?;
                let expected = "noise range values must be between 0 and 1";
                if !(0.0..=1.0).contains(&min) {
                    return Err(self.error(min_start, expected));
                }
                if !(0.0..=1.0).contains(&max) {
                    return Err(self.error(max_start, expected));
                }
                if max < min {
                    return Err(self.error(
                        max_start,
                        "noise range maximum must be at least its minimum",
                    ));
                }
                let range = [min as f32, max as f32];
                TextureValue::Color(
                    ColorTexture::noise(noise, range).expect("validated noise range"),
                )
            }
            "toNormal" => {
                self.punctuation('(')?;
                self.named_argument("height")?;
                self.skip_trivia();
                let start = self.offset;
                let height =
                    self.signed_length(start, "normal height must be representable in meters")?;
                let normal = NormalMap::new(noise, height).ok_or_else(|| {
                    self.error(
                        start,
                        "normal height must be positive and representable in meters",
                    )
                })?;
                self.punctuation(')')?;
                TextureValue::Normal(normal)
            }
            _ => return Err(self.error(start, "expected noise `range` or `toNormal`")),
        };
        self.restore_operation(previous);
        Ok(result)
    }

    fn noise_expression(&mut self) -> Result<Noise, Diagnostic> {
        self.punctuation('(')?;
        self.named_argument("scale")?;
        self.skip_trivia();
        let start = self.offset;
        let scale = self.signed_length(start, "noise scale must be representable in meters")?;
        self.punctuation(',')?;
        self.named_argument("seed")?;
        let (_, seed) = self.surface_integer("noise seed must be an unsigned 32-bit integer")?;
        self.punctuation(')')?;
        Noise::new(scale, seed).ok_or_else(|| {
            self.error(
                start,
                "noise scale must be positive and representable in meters",
            )
        })
    }

    fn stripes_expression(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
    ) -> Result<Stripes, Diagnostic> {
        self.punctuation('(')?;
        self.named_argument("along")?;
        let (axis, start) = self.identifier()?;
        let axis = match axis {
            "u" => TextureAxis::U,
            "v" => TextureAxis::V,
            _ => return Err(self.error(start, "stripe axis must be `u` or `v`")),
        };
        self.punctuation(',')?;
        self.named_argument("repeat")?;
        let (start, repeat) = self.surface_integer("stripe repeat must be an integer")?;
        if !(1..=MAX_STRIPE_REPEAT).contains(&repeat) {
            return Err(self.error(
                start,
                format!("stripe repeat must be between 1 and {MAX_STRIPE_REPEAT}"),
            ));
        }
        self.punctuation(',')?;
        self.named_argument("colors")?;
        self.punctuation('(')?;
        let first = self.surface_color(globals)?;
        self.punctuation(',')?;
        let second = self.surface_color(globals)?;
        self.punctuation(')')?;
        self.punctuation(')')?;
        Ok(Stripes {
            axis,
            repeat,
            colors: [first, second],
        })
    }

    fn material_scalar(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
        property: &str,
    ) -> Result<f32, Diagnostic> {
        let resolve = |name: &str| match globals.get(name) {
            Some(GlobalValue::Number(binding)) => Some(binding),
            _ => None,
        };
        let parsed = self.number_expression(&resolve)?;
        let start = parsed.provenance.expression_span.start;
        if parsed.number.dimension != Dimension::Scalar {
            return Err(self.error(
                start,
                format!("`{property}` requires a unitless expression"),
            ));
        }
        if !(0.0..=1.0).contains(&parsed.number.value) {
            return Err(self.error(start, format!("`{property}` must be between 0 and 1")));
        }
        Ok(parsed.number.value as f32)
    }

    fn surface_color(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
    ) -> Result<[u8; 3], Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let BladeColor::FixedSrgb(color) = self.named_color(globals, |_| false)? else {
            return Err(self.error(start, "surface colors must be fixed sRGB colors"));
        };
        Ok(color)
    }

    fn named_argument(&mut self, name: &str) -> Result<(), Diagnostic> {
        self.word(name)?;
        self.punctuation('=')
    }

    fn surface_decimal(&mut self) -> Result<(usize, f64), Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        if !self.consume('-') {
            self.consume('+');
        }
        self.decimal_digits()
            .ok_or_else(|| self.error(start, "expected a decimal number"))?;
        let value: f64 = self.source[start..self.offset]
            .parse()
            .map_err(|_| self.error(start, "invalid decimal number"))?;
        if !value.is_finite() {
            return Err(self.error(start, "decimal number must be finite"));
        }
        Ok((start, value))
    }

    fn surface_integer(&mut self, expected: &str) -> Result<(usize, u32), Diagnostic> {
        self.skip_trivia();
        let start = self.offset;
        let digits = self.take_while(|ch| ch.is_ascii_digit());
        if !self.rest().starts_with("//")
            && self
                .rest()
                .chars()
                .next()
                .is_some_and(|ch| !ch.is_ascii_whitespace() && !matches!(ch, ',' | ')'))
        {
            return Err(self.error(start, expected));
        }
        let value = digits.parse().map_err(|_| self.error(start, expected))?;
        Ok((start, value))
    }
}
