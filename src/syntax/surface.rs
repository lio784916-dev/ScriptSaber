use std::collections::HashMap;

use crate::{
    BladeColor,
    surface::{
        ColorTexture, MAX_LIGHT_INTENSITY, MAX_LIGHTS, MAX_STRIPE_REPEAT, MatCap, MatCapLight,
        Noise, NormalMap, StaticMaterial, Stripes, TextureAxis,
    },
};

use super::{Diagnostic, GlobalValue, Parser};

#[derive(Clone, Copy)]
pub(super) enum Pattern {
    Noise(Noise),
    Color(ColorTexture),
    Normal(NormalMap),
}

impl Pattern {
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
    ) -> Result<StaticMaterial, Diagnostic> {
        self.word("material")?;
        self.punctuation('(')?;
        self.punctuation(')')?;
        let mut material = StaticMaterial::default();
        let mut has_color = false;
        let mut has_emission = false;
        self.skip_trivia();
        while self.consume('.') {
            let (method, start) = self.operation_method(None)?;
            self.punctuation('(')?;
            match method {
                "color" if !has_color => {
                    material.base.color = self.named_color(globals, |_| false)?;
                    has_color = true;
                }
                "emission" if !has_emission => {
                    material.base.emission = self.emission()?;
                    has_emission = true;
                }
                "matcap" if material.surface.matcap.is_none() => {
                    let (name, start) = self.identifier()?;
                    let Some(GlobalValue::MatCap(matcap)) = globals.get(name) else {
                        return Err(self.error(start, format!("unknown MatCap `{name}`")));
                    };
                    material.surface.matcap = Some(*matcap);
                }
                "texture" if material.surface.texture.is_none() => {
                    self.skip_trivia();
                    let start = self.offset;
                    let texture = self
                        .pattern_expression(globals)?
                        .into_texture()
                        .ok_or_else(|| {
                            self.error(
                                start,
                                "texture requires a color pattern such as stripes or noise",
                            )
                        })?;
                    material.surface.texture = Some(texture);
                }
                "normalMap" if material.surface.normal_map.is_none() => {
                    self.skip_trivia();
                    let start = self.offset;
                    let Pattern::Normal(normal) = self.pattern_expression(globals)? else {
                        return Err(self.error(
                            start,
                            "normalMap requires noise converted with `toNormal(height = ...)`",
                        ));
                    };
                    material.surface.normal_map = Some(normal);
                }
                "color" | "emission" | "matcap" | "texture" | "normalMap" => {
                    return Err(
                        self.error(start, format!("duplicate material property `{method}`"))
                    );
                }
                _ => {
                    return Err(self.error(
                        start,
                        "expected `color`, `emission`, `matcap`, `texture`, or `normalMap`",
                    ));
                }
            }
            self.punctuation(')')?;
            self.skip_trivia();
        }
        Ok(material)
    }

    pub(super) fn pattern_expression(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
    ) -> Result<Pattern, Diagnostic> {
        let (name, name_start) = self.identifier()?;
        let named = match globals.get(name) {
            Some(GlobalValue::Pattern(pattern)) => Some(*pattern),
            _ => None,
        };
        self.skip_trivia();
        let pattern = if name == "texture" && self.consume('.') {
            let (member, start) = self.identifier()?;
            let previous = self.begin_suboperation(start, member);
            let result = match (member, named) {
                ("noise", _) => Pattern::Noise(self.noise_expression()?),
                ("stripes", _) => {
                    Pattern::Color(ColorTexture::Stripes(self.stripes_expression(globals)?))
                }
                (method, Some(pattern)) => {
                    let result = self.pattern_method(pattern, method, start)?;
                    self.restore_operation(previous);
                    return Ok(result);
                }
                ("range" | "toNormal", None) => {
                    return Err(self.error(name_start, "unknown texture pattern `texture`"));
                }
                _ => return Err(self.error(start, "expected `texture.noise` or `texture.stripes`")),
            };
            self.restore_operation(previous);
            result
        } else {
            named.ok_or_else(|| {
                self.error(name_start, format!("unknown texture pattern `{name}`"))
            })?
        };
        self.skip_trivia();
        if !self.consume('.') {
            return Ok(pattern);
        }
        let (method, start) = self.identifier()?;
        self.pattern_method(pattern, method, start)
    }

    fn pattern_method(
        &mut self,
        pattern: Pattern,
        method: &'a str,
        start: usize,
    ) -> Result<Pattern, Diagnostic> {
        let previous = self.begin_suboperation(start, method);
        let Pattern::Noise(noise) = pattern else {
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
                Pattern::Color(ColorTexture::noise(noise, range).expect("validated noise range"))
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
                Pattern::Normal(normal)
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

    pub(super) fn matcap_expression(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
    ) -> Result<MatCap, Diagnostic> {
        self.word("matcap")?;
        self.punctuation('(')?;
        self.punctuation(')')?;
        let mut matcap = MatCap::default();
        let mut has_color = false;
        self.skip_trivia();
        while self.consume('.') {
            let (method, start) = self.operation_method(None)?;
            match method {
                "color" if !has_color => {
                    self.punctuation('(')?;
                    matcap.color = self.surface_color(globals)?;
                    has_color = true;
                    self.punctuation(')')?;
                }
                "color" => return Err(self.error(start, "duplicate MatCap color")),
                "light" if matcap.lights().len() < MAX_LIGHTS => {
                    let light = self.matcap_light(globals)?;
                    matcap.add_light(light);
                }
                "light" => {
                    return Err(self.error(
                        start,
                        format!("a MatCap supports at most {MAX_LIGHTS} lights"),
                    ));
                }
                _ => return Err(self.error(start, "expected MatCap `color` or `light`")),
            }
            self.skip_trivia();
        }
        Ok(matcap)
    }

    fn matcap_light(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
    ) -> Result<MatCapLight, Diagnostic> {
        self.punctuation('(')?;
        self.named_argument("angle")?;
        let (start, angle) = self.degrees(globals)?;
        if !(0.0..=360.0).contains(&angle) {
            return Err(self.error(start, "light angle must be between 0 and 360 degrees"));
        }
        self.punctuation(',')?;
        self.named_argument("tilt")?;
        let (start, tilt) = self.degrees(globals)?;
        if !(0.0..=90.0).contains(&tilt) {
            return Err(self.error(start, "light tilt must be between 0 and 90 degrees"));
        }
        self.punctuation(',')?;
        self.named_argument("intensity")?;
        let (start, intensity) = self.surface_decimal()?;
        if !(0.0..=f64::from(MAX_LIGHT_INTENSITY)).contains(&intensity) {
            return Err(self.error(
                start,
                format!("light intensity must be between 0 and {MAX_LIGHT_INTENSITY}"),
            ));
        }
        self.punctuation(',')?;
        self.named_argument("color")?;
        let color = self.surface_color(globals)?;
        self.punctuation(',')?;
        self.named_argument("width")?;
        let (start, width) = self.degrees(globals)?;
        if !(width > 0.0 && width <= 90.0) {
            return Err(self.error(
                start,
                "light width must be greater than 0 and at most 90 degrees",
            ));
        }
        self.punctuation(')')?;
        let light = MatCapLight::from_angles(angle, tilt, width, intensity as f32, color);
        if !light.is_valid() {
            return Err(self.error(start, "light width is too narrow to represent"));
        }
        Ok(light)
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

    fn degrees(
        &mut self,
        globals: &HashMap<&str, GlobalValue>,
    ) -> Result<(usize, f64), Diagnostic> {
        self.skip_trivia();
        if self
            .rest()
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_' || ch == '(')
        {
            let start = self.offset;
            let resolve = |name: &str| match globals.get(name) {
                Some(GlobalValue::Number(binding)) => Some(binding),
                _ => None,
            };
            let number = self.number_expression(&resolve)?.number;
            if number.dimension != crate::Dimension::Angle || !number.value.is_finite() {
                return Err(self.error(start, "expected an angle"));
            }
            return Ok((start, number.value));
        }
        let value = self.surface_decimal()?;
        let unit_start = self.offset;
        if self.take_while(|ch| ch.is_ascii_alphabetic()) != "deg" {
            return Err(self.error(unit_start, "expected angle unit `deg`"));
        }
        Ok(value)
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
