use super::{Diagnostic, Parser, static_scene::GlobalValue};
use scriptsaber_model::{
    catalog::{operation, particle_choices, particle_source},
    *,
};
use std::collections::HashMap;
type Globals<'a> = HashMap<&'a str, GlobalValue>;
const PART: FramePart = FramePart::Particles;
impl<'a> Parser<'a> {
    pub(super) fn particle_block(
        &mut self,
        g: &Globals<'a>,
        live: &mut Vec<ParticleEmitterDefinition>,
        meshes: &[MeshDefinition],
    ) -> Result<(), Diagnostic> {
        let mut ordinal = 0;
        loop {
            self.skip_trivia();
            self.end_operation();
            if self.consume('}') {
                return Ok(());
            }
            let start = self.offset;
            let action = self.take_word();
            if action == "event" {
                self.event_declaration(PART, g, None, |n| live.iter().any(|p| p.name == n), start)?;
                continue;
            }
            if !matches!(action, "let" | "delete") {
                return Err(self.error(start, "expected event, let, delete or }"));
            }
            self.begin_operation(start, action, None);
            let (name, at) = self.identifier()?;
            let index = live.iter().position(|p| p.name == name);
            if action == "delete" {
                let i = index.ok_or_else(|| self.error(at, "unknown particle emitter"))?;
                live.remove(i);
                self.frames.delete_handler(PART, name);
                self.record_particle(
                    start,
                    action,
                    name,
                    meshes,
                    super::GeometryChange::ParticleDeleted,
                );
                continue;
            }
            if index.is_some() || self.frames.has_event(PART, name) {
                return Err(self.error(at, "duplicate particle name"));
            }
            if live.len() >= MAX_PARTICLE_EMITTERS {
                return Err(
                    self.error(at, format!("at most {MAX_PARTICLE_EMITTERS} live emitters"))
                );
            }
            self.punctuation('=')?;
            let mut p = self.emitter(name, g, ordinal)?;
            ordinal += 1;
            if !p.apply_adjustments(self.adjustments) {
                return Err(self.error(at, "adjust makes emitter unrepresentable"));
            }
            loop {
                let end = self.offset;
                self.skip_trivia();
                if !self.consume('.') {
                    self.offset = end;
                    break;
                }
                let (method, pos) = self.identifier()?;
                match method {
                    "burst" => p.bursts.push(self.burst(g)?),
                    "onFrame" => {
                        self.frame_handler(PART, name, g, None, pos)?;
                        break;
                    }
                    _ => return Err(self.error(pos, "expected burst or onFrame")),
                }
            }
            live.push(p);
            self.record_particle(start, action, name, meshes, super::GeometryChange::Particle);
        }
    }
    fn emitter(
        &mut self,
        name: &str,
        g: &Globals<'a>,
        ordinal: i64,
    ) -> Result<ParticleEmitterDefinition, Diagnostic> {
        let (kind, at) = self.identifier()?;
        let op = particle_source(kind)
            .ok_or_else(|| self.error(at, "expected point, line or sphere"))?;
        let mut numbers = HashMap::new();
        let mut seen = Vec::new();
        let resolve = |n: &str| match g.get(n) {
            Some(GlobalValue::Number(b)) => Some(b),
            _ => None,
        };
        let mut color = TrailColor::Solid(BladeColor::PlayerColor);
        let mut choices = HashMap::new();
        self.punctuation('(')?;
        self.skip_trivia();
        if !self.consume(')') {
            loop {
                let start = self.offset;
                let (key, pos) = if kind == "sphere" && seen.is_empty() {
                    self.skip_trivia();
                    let word = self.take_word();
                    self.skip_trivia();
                    if self.consume('=') {
                        (word, start)
                    } else {
                        self.offset = start;
                        ("radius", start)
                    }
                } else {
                    let key = self.identifier()?;
                    self.punctuation('=')?;
                    key
                };
                let hint = op
                    .parameters
                    .iter()
                    .find(|p| p.name == key)
                    .ok_or_else(|| self.error(pos, format!("unknown particle argument `{key}`")))?;
                if seen.contains(&key) {
                    return Err(self.error(pos, "duplicate particle argument"));
                }
                seen.push(key);
                self.skip_trivia();
                let value_at = self.offset;
                if key == "color" {
                    let head = self.take_word();
                    self.skip_trivia();
                    color = if head == "gradient" && self.rest().starts_with('(') {
                        TrailColor::Gradient(self.gradient_stops(&resolve, g)?)
                    } else {
                        self.offset = value_at;
                        TrailColor::Solid(self.named_color(g, |_| false)?)
                    };
                } else if let ValueType::Number(dim) = hint.value_type {
                    let n = self.number_expression(&resolve)?.number;
                    self.trail_scalar(n, value_at, key, dim)?;
                    if hint.range.is_some_and(|range| !range.contains(n.value))
                        || key == "seed" && !catalog::valid_particle_integer(n.value)
                    {
                        return Err(self.error(value_at, format!("invalid particle `{key}`")));
                    }
                    numbers.insert(key, n.value);
                } else {
                    let (value, pos) = self.identifier()?;
                    if !particle_choices(key).contains(&value) {
                        return Err(self.error(pos, format!("invalid `{key}`")));
                    }
                    choices.insert(key, value);
                }
                self.skip_trivia();
                if self.consume(')') {
                    break;
                }
                self.punctuation(',')?;
            }
        }
        let num = |k: &str, d: f32| numbers.get(k).map_or(d, |&v| v as f32);
        let source = match kind {
            "line" => {
                let bottom = num("bottom", 0.);
                let top = num("top", 1.);
                if bottom >= top {
                    return Err(self.error(at, "line requires bottom < top"));
                }
                ParticleSource::Line { bottom, top }
            }
            "sphere" => {
                if !numbers.contains_key("radius") {
                    return Err(self.error(at, "sphere requires radius"));
                }
                ParticleSource::Sphere {
                    radius: num("radius", 0.),
                    z: num("z", 0.),
                }
            }
            _ => ParticleSource::Point { z: num("z", 1.) },
        };
        let shape = match choices.get("shape").copied() {
            Some("spark") => ParticleShape::Spark,
            Some("diamond") => ParticleShape::Diamond,
            Some("ring") => ParticleShape::Ring,
            Some("circle") => ParticleShape::Circle,
            _ => ParticleShape::Soft,
        };
        Ok(ParticleEmitterDefinition {
            name: name.into(),
            source,
            x: num("x", 0.),
            y: num("y", 0.),
            visible: true,
            rate: num("rate", 24.),
            seed: numbers.get("seed").map_or(ordinal, |&n| n as i64),
            space: if choices.get("space") == Some(&"local") {
                ParticleSpace::Local
            } else {
                ParticleSpace::World
            },
            lifetime: num("lifetime", 0.4),
            speed: num("speed", 0.4),
            inherit: num("inherit", 0.25),
            gravity: num("gravity", 0.),
            drag: num("drag", 1.5),
            shape,
            size: num("size", 0.014),
            end_size: num("endSize", 0.),
            stretch: num(
                "stretch",
                if shape == ParticleShape::Spark {
                    1.
                } else {
                    0.
                },
            ),
            color,
            opacity: num("opacity", 0.8),
            emission: num("emission", 1.5),
            bloom: num("bloom", 0.),
            blend: if choices.get("blend") == Some(&"alpha") {
                TrailBlend::Alpha
            } else {
                TrailBlend::Additive
            },
            bursts: vec![],
        })
    }
    fn burst(&mut self, g: &Globals<'a>) -> Result<ParticleBurst, Diagnostic> {
        self.punctuation('(')?;
        let mut on = None;
        let mut count = None;
        let op = operation(Some(ValueType::Particle), "burst").unwrap();
        loop {
            let (key, at) = self.identifier()?;
            self.punctuation('=')?;
            match key {
                "on" if on.is_none() => {
                    let (name, pos) = self.identifier()?;
                    on = Some(if name == "events" {
                        self.punctuation('.')?;
                        let (kind, k) = self.identifier()?;
                        ParticleEvent::BuiltIn(
                            FrameEvent::from_name(kind)
                                .filter(|e| *e != FrameEvent::None)
                                .ok_or_else(|| self.error(k, "expected a built-in event"))?,
                        )
                    } else {
                        ParticleEvent::Author(
                            self.frames
                                .particle_event(name)
                                .ok_or_else(|| self.error(pos, "unknown particle event"))?,
                        )
                    })
                }
                "count" if count.is_none() => {
                    let n = self
                        .number_expression(&|name| match g.get(name) {
                            Some(GlobalValue::Number(b)) => Some(b),
                            _ => None,
                        })?
                        .number;
                    if n.dimension != Dimension::Scalar
                        || !catalog::valid_particle_integer(n.value)
                        || !op.parameters[1].range.unwrap().contains(n.value)
                    {
                        return Err(self.error(at, "invalid burst count"));
                    }
                    count = Some(n.value as u32)
                }
                _ => return Err(self.error(at, "unknown or duplicate burst argument")),
            }
            self.skip_trivia();
            if self.consume(')') {
                break;
            }
            self.punctuation(',')?;
        }
        match (on, count) {
            (Some(on), Some(count)) => Ok(ParticleBurst { on, count }),
            _ => Err(self.error(self.offset, "burst requires on and count")),
        }
    }
}
