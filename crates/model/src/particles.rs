use crate::{FrameEvent, FrameHand, SaberAdjustments, TrailBlend, TrailColor};
pub const MAX_PARTICLE_EMITTERS: usize = 8;
pub const MAX_PARTICLES: usize = 256;
pub const MAX_PARTICLE_RATE: u32 = 256;
pub const MAX_PARTICLE_BURST: u32 = 128;
pub const MAX_PARTICLE_RADIUS_M: f64 = 0.5;
pub const MAX_PARTICLE_SIZE_M: f64 = 0.2;
pub const MAX_PARTICLE_LIFETIME_S: f64 = 2.;
pub const MAX_PARTICLE_SPEED_MPS: f64 = 20.;
pub const MAX_PARTICLE_GRAVITY: f64 = 5.;
pub const MAX_PARTICLE_DRAG: f64 = 20.;
pub const MAX_PARTICLE_STRETCH: f64 = 10.;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParticleSource {
    Point { z: f32 },
    Line { bottom: f32, top: f32 },
    Sphere { z: f32, radius: f32 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleShape {
    Soft,
    Circle,
    Diamond,
    Spark,
    Ring,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSpace {
    World,
    Local,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleEvent {
    BuiltIn(FrameEvent),
    Author(u8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleBurst {
    pub on: ParticleEvent,
    pub count: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ParticleEmitterDefinition {
    pub name: String,
    pub source: ParticleSource,
    pub x: f32,
    pub y: f32,
    pub visible: bool,
    pub rate: f32,
    pub seed: i64,
    pub space: ParticleSpace,
    pub lifetime: f32,
    pub speed: f32,
    pub inherit: f32,
    pub gravity: f32,
    pub drag: f32,
    pub shape: ParticleShape,
    pub size: f32,
    pub end_size: f32,
    pub stretch: f32,
    pub color: TrailColor,
    pub opacity: f32,
    pub emission: f32,
    pub bloom: f32,
    pub blend: TrailBlend,
    pub bursts: Vec<ParticleBurst>,
}
impl ParticleEmitterDefinition {
    pub fn x_for_hand(&self, hand: FrameHand) -> f32 {
        match hand {
            FrameHand::Left => -self.x,
            FrameHand::Right => self.x,
        }
    }
    pub fn apply_adjustments(&mut self, a: SaberAdjustments) -> bool {
        self.visible = a.length != 0. && a.thickness != 0.;
        self.x *= a.thickness;
        self.y *= a.thickness;
        self.size *= a.thickness;
        self.end_size *= a.thickness;
        let valid = match &mut self.source {
            ParticleSource::Point { z } => {
                *z *= a.length;
                z.is_finite()
            }
            ParticleSource::Line { bottom, top } => {
                *bottom *= a.length;
                *top *= a.length;
                bottom.is_finite() && top.is_finite() && (!self.visible || bottom < top)
            }
            ParticleSource::Sphere { z, radius } => {
                *z *= a.length;
                *radius *= a.thickness;
                z.is_finite() && (!self.visible || *radius > 0.)
            }
        };
        valid && self.x.is_finite() && self.y.is_finite() && (!self.visible || self.size > 0.)
    }
}
