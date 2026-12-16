use crate::trail::{
    curve::{Pose, Vec3},
    sample_frame_color, sample_trail_color,
};
use scriptsaber_abi::{ParticleCamera, ParticleCounts, ParticleVertex, TrailFrame};
use scriptsaber_model::{
    FrameHand, FramePaint, FrameTarget, FrameUpdate, MAX_PARTICLE_EMITTERS as M,
    MAX_PARTICLE_LIFETIME_S, MAX_PARTICLES as N, ParticleEmitterDefinition as Emitter,
    ParticleSource, ParticleSpace, TrailBlend,
};

#[derive(Clone, Copy, Default)]
struct Grain {
    birth: f64,
    emitter: usize,
    origin: Vec3,
    velocity: Vec3,
}
#[derive(Clone, Copy, Default)]
struct Clock {
    start: f64,
    rate: f64,
    phase: f64,
    emitted: f64,
    serial: u32,
    bursts: u64,
}
impl Clock {
    fn birth_time(&self, seq: f64) -> f64 {
        self.start + (seq - self.phase) / self.rate
    }

    fn birth(&self, left: usize) -> f64 {
        self.birth_time(self.emitted - (left - 1) as f64)
    }
}
const EMPTY: usize = N;
// Allow for rounding in the host's f32 frame time.
const TIME_EPS: f64 = 1e-7;

#[derive(Clone, Copy)]
struct Slot {
    grain: Grain,
    older: usize,
    newer: usize,
    earlier: usize,
    later: usize,
}

#[derive(Clone)]
struct Ring {
    slots: [Option<Slot>; N],
    free: [usize; N],
    len: usize,
    oldest: usize,
    newest: usize,
    first_expiry: [usize; M],
    last_expiry: [usize; M],
}
impl Ring {
    fn empty(head: usize) -> Self {
        Self {
            slots: [None; N],
            free: std::array::from_fn(|i| (head + i) % N),
            len: 0,
            oldest: EMPTY,
            newest: EMPTY,
            first_expiry: [EMPTY; M],
            last_expiry: [EMPTY; M],
        }
    }

    fn remove(&mut self, i: usize) {
        let slot = self.slots[i].take().unwrap();
        let emitter = slot.grain.emitter;
        if slot.earlier == EMPTY {
            self.first_expiry[emitter] = slot.later;
        } else {
            self.slots[slot.earlier].as_mut().unwrap().later = slot.later;
        }
        if slot.later == EMPTY {
            self.last_expiry[emitter] = slot.earlier;
        } else {
            self.slots[slot.later].as_mut().unwrap().earlier = slot.earlier;
        }
        if slot.older == EMPTY {
            self.oldest = slot.newer;
        } else {
            self.slots[slot.older].as_mut().unwrap().newer = slot.newer;
        }
        if slot.newer == EMPTY {
            self.newest = slot.older;
        } else {
            self.slots[slot.newer].as_mut().unwrap().older = slot.older;
        }
        self.len -= 1;
        self.free[self.len] = i;
    }

    fn push(&mut self, grain: Grain) {
        if self.len == N {
            self.remove(self.oldest);
        }
        let i = self.free[self.len];
        self.len += 1;
        let emitter = grain.emitter;
        // Keep the expiry chain ordered by birth time.
        let mut earlier = self.last_expiry[emitter];
        let mut later = EMPTY;
        while let Some(slot) = self.slots.get(earlier).copied().flatten() {
            if slot.grain.birth <= grain.birth {
                break;
            }
            later = earlier;
            earlier = slot.earlier;
        }
        if earlier == EMPTY {
            self.first_expiry[emitter] = i;
        } else {
            self.slots[earlier].as_mut().unwrap().later = i;
        }
        if later == EMPTY {
            self.last_expiry[emitter] = i;
        } else {
            self.slots[later].as_mut().unwrap().earlier = i;
        }
        if self.newest == EMPTY {
            self.oldest = i;
        } else {
            self.slots[self.newest].as_mut().unwrap().newer = i;
        }
        self.slots[i] = Some(Slot {
            grain,
            older: self.newest,
            newer: EMPTY,
            earlier,
            later,
        });
        self.newest = i;
    }

    fn expire(&mut self, emitters: &[Emitter], time: f64) {
        for (emitter, e) in emitters.iter().enumerate() {
            while let Some(slot) = self
                .slots
                .get(self.first_expiry[emitter])
                .copied()
                .flatten()
            {
                if time - slot.grain.birth < f64::from(e.lifetime) {
                    break;
                }
                self.remove(self.first_expiry[emitter]);
            }
        }
    }

    fn iter(&self) -> impl Iterator<Item = (usize, Grain)> + '_ {
        let mut i = self.oldest;
        std::iter::from_fn(move || {
            let slot = self.slots.get(i)?.as_ref()?;
            let entry = (i, slot.grain);
            i = slot.newer;
            Some(entry)
        })
    }
}

#[derive(Clone)]
pub struct Particles {
    ring: Ring,
    head: usize,
    previous: Option<Pose>,
    clocks: [Clock; M],
}
impl Default for Particles {
    fn default() -> Self {
        Self {
            ring: Ring::empty(0),
            head: 0,
            previous: None,
            clocks: [Clock::default(); M],
        }
    }
}

pub struct Sample<'a> {
    pub emitters: &'a [Emitter],
    pub hand: FrameHand,
    pub pose: TrailFrame,
    pub camera: ParticleCamera,
    pub player: [u8; 3],
    pub updates: &'a [FrameUpdate],
    /// Cumulative number of particles requested by all bursts per emitter.
    pub bursts: [u64; M],
}

struct Random(u32);
impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b9);
        let mut x = self.0;
        x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
        x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
        f64::from(x ^ (x >> 16)) / 4294967296.
    }
    fn direction(&mut self) -> Vec3 {
        let z = 2. * self.next() - 1.;
        let r = (1. - z * z).sqrt();
        let (s, c) = (std::f64::consts::TAU * self.next()).sin_cos();
        Vec3([r * c, r * s, z])
    }
}

struct Motion {
    old: Pose,
    now: Pose,
    dt: f64,
    hand: FrameHand,
}
impl Motion {
    fn spawn(&self, e: &Emitter, serial: u32, birth: f64, emitter: usize) -> Grain {
        let mut rng = Random(
            (e.seed as u32 ^ (e.seed >> 32) as u32).wrapping_add(serial.wrapping_mul(0x85ebca6b)),
        );
        let mut p = Vec3([e.x.into(), e.y.into(), 0.]);
        match e.source {
            ParticleSource::Point { z } => p.0[2] = z.into(),
            ParticleSource::Line { bottom, top } => {
                p.0[2] = f64::from(bottom) + rng.next() * (f64::from(top) - f64::from(bottom))
            }
            ParticleSource::Sphere { z, radius } => {
                p.0[2] = z.into();
                p = p + rng.direction() * (rng.next().cbrt() * f64::from(radius));
            }
        }
        let mut v = rng.direction() * f64::from(e.speed);
        if self.hand == FrameHand::Left {
            p.0[0] *= -1.;
            v.0[0] *= -1.;
        }
        if e.space == ParticleSpace::World {
            let delta = self.now.transform(p) - self.old.transform(p);
            let f = if self.dt > 0. {
                (birth - f64::from(self.old.time)) / self.dt
            } else {
                1.
            };
            p = self.old.transform(p) + delta * f;
            v = self.old.rotate(v) * (1. - f) + self.now.rotate(v) * f;
            if self.dt > 0. {
                v = v + delta * (f64::from(e.inherit) / self.dt);
            }
        }
        Grain {
            birth,
            emitter,
            origin: p,
            velocity: v,
        }
    }
}

impl Grain {
    fn evaluate(self, e: &Emitter, u: f64, pose: Pose) -> (Vec3, Vec3) {
        let u = u.max(0.);
        let g = Vec3([0., -9.81 * f64::from(e.gravity), 0.]);
        let d = f64::from(e.drag);
        let (a, b) = if d == 0. {
            (u, u * u / 2.)
        } else {
            let a = -(-d * u).exp_m1() / d;
            (
                a,
                if d * u < 1e-6 {
                    u * u * (0.5 - d * u / 6.)
                } else {
                    (u - a) / d
                },
            )
        };
        let p = self.origin + self.velocity * a + g * b;
        let v = self.velocity * (-d * u).exp() + g * a;
        if e.space == ParticleSpace::World {
            (p, v)
        } else {
            (pose.transform(p), pose.rotate(v))
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Schedule {
    next: f64,
    left: usize,
}
impl Particles {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    fn push(&mut self, grain: Grain) {
        self.ring.push(grain);
        self.head = (self.head + 1) % N;
    }
    fn skip(&mut self, count: usize) {
        self.head = (self.head + count) % N;
        self.ring = Ring::empty(self.head);
    }
    fn advance(&mut self, s: &Sample, now: Pose, rates: [f64; M]) {
        let t = f64::from(now.time);
        if self.previous.is_some_and(|p| p.time > now.time) {
            self.reset();
            self.baseline(s.bursts);
        }
        let old = self.previous.replace(now).unwrap_or(now);
        let dt = t - f64::from(old.time);
        let motion = Motion {
            old,
            now,
            dt,
            hand: s.hand,
        };
        let mut queue = [Schedule::default(); M];
        let mut skipped = 0;
        let emission_cutoff = t + TIME_EPS;
        let cutoff = t - MAX_PARTICLE_LIFETIME_S;
        let discard_history = f64::from(old.time) <= cutoff
            && self
                .ring
                .iter()
                .all(|(_, grain)| t - grain.birth >= f64::from(s.emitters[grain.emitter].lifetime));
        for (i, e) in s.emitters.iter().enumerate() {
            let c = &mut self.clocks[i];
            let rate = if e.visible { rates[i] } else { 0. };
            // Carry only the fractional progress across rate changes.
            if c.rate != rate {
                let start = f64::from(old.time);
                c.phase += (start - c.start) * c.rate - c.emitted;
                c.start = start;
                c.rate = rate;
                c.emitted = 0.;
            }
            if rate == 0. {
                continue;
            }
            // Estimate the last sequence number, then check its birth against the shared time.
            let candidate = (c.phase + (emission_cutoff - c.start) * rate).ceil();
            let due = if c.birth_time(candidate) <= emission_cutoff {
                candidate
            } else {
                candidate - 1.
            }
            .max(c.emitted);
            let count = due - c.emitted;
            // Older births cannot survive to t or evict a younger grain before it is born.
            // Round the cutoff conservatively so boundary births are handled by the merge.
            let before_cutoff = (c.phase + (cutoff - c.start) * rate).ceil() - 1.;
            let omitted = if discard_history {
                (before_cutoff - c.emitted).clamp(0., count)
            } else {
                0.
            };
            let left = (count - omitted) as usize;
            skipped += (omitted % N as f64) as usize;
            c.serial = c.serial.wrapping_add((omitted % 4294967296.) as u32);
            c.emitted = due;
            if left > 0 {
                queue[i] = Schedule {
                    next: c.birth(left),
                    left,
                };
            }
        }
        if discard_history {
            self.skip(skipped);
        }
        // Merge the emitters in birth order, including ties in definition order.
        while let Some(i) = (0..s.emitters.len())
            .filter(|&i| queue[i].left > 0)
            .min_by(|&i, &j| queue[i].next.total_cmp(&queue[j].next).then(i.cmp(&j)))
        {
            let q = &mut queue[i];
            if self.ring.len == N {
                self.ring.expire(s.emitters, q.next);
            }
            let serial = self.clocks[i].serial;
            let e = &s.emitters[i];
            let grain = if t - q.next < f64::from(e.lifetime) {
                motion.spawn(e, serial, q.next, i)
            } else {
                // Keep the birth and lifetime in the ring until expiry or eviction.
                Grain {
                    birth: q.next,
                    emitter: i,
                    ..Grain::default()
                }
            };
            self.push(grain);
            self.clocks[i].serial = serial.wrapping_add(1);
            q.left -= 1;
            if q.left > 0 {
                q.next = self.clocks[i].birth(q.left);
            }
        }
        self.ring.expire(s.emitters, t);
        for (i, e) in s.emitters.iter().enumerate() {
            let n = s.bursts[i].saturating_sub(self.clocks[i].bursts);
            self.clocks[i].bursts = s.bursts[i];
            if !e.visible {
                continue;
            }
            let end = self.clocks[i].serial.wrapping_add(n as u32);
            if n > N as u64 {
                self.skip((n % N as u64) as usize);
            }
            for k in (1..=n.min(N as u64)).rev() {
                self.push(motion.spawn(e, end.wrapping_sub(k as u32), t, i));
            }
            self.clocks[i].serial = end;
        }
    }
    pub fn baseline(&mut self, counts: [u64; M]) {
        for (c, n) in self.clocks.iter_mut().zip(counts) {
            c.bursts = n;
        }
    }

    /// Commit only if both buffers fit. Host probes pass commit=false.
    pub fn render(
        &mut self,
        s: Sample,
        vertices: &mut [ParticleVertex],
        indices: &mut [u32],
        commit: bool,
    ) -> Option<ParticleCounts> {
        let pose = Pose::read(s.pose)?;
        let vec = |a: [f32; 3]| Vec3(a.map(f64::from));
        let eye = vec(s.camera.position);
        let [right, up, forward] =
            [s.camera.right, s.camera.up, s.camera.forward].map(|v| vec(v).normalized());
        if !pose.time.is_finite()
            || !eye.is_finite()
            || s.emitters.len() > M
            || [right, up, forward]
                .iter()
                .any(|v| !v.is_finite() || v.dot(*v) < 0.99)
            || right.dot(up).abs() > 0.001
            || right.dot(forward).abs() > 0.001
            || up.dot(forward).abs() > 0.001
        {
            return None;
        }
        let mut colors = [None; M];
        let mut rates = [0.; M];
        for (i, e) in s.emitters.iter().enumerate() {
            rates[i] = f64::from(e.rate);
        }
        for update in s.updates {
            if let FrameTarget::Particle(i) = update.target {
                if i >= s.emitters.len() {
                    return None;
                }
                match update.paint {
                    FramePaint::Rate(r) if r.is_finite() => {
                        rates[i] =
                            f64::from(r.clamp(0., scriptsaber_model::MAX_PARTICLE_RATE as f32))
                    }
                    FramePaint::Rate(_) => return None,
                    paint => colors[i] = Some(paint),
                }
            }
        }
        let mut stage = self.clone();
        stage.advance(&s, pose, rates);
        let mut order = [(0usize, 0f64); N];
        let mut additive = 0;
        for (i, (j, grain)) in stage.ring.iter().enumerate() {
            let e = &s.emitters[grain.emitter];
            if e.blend == TrailBlend::Alpha {
                let d = grain
                    .evaluate(e, f64::from(pose.time) - grain.birth, pose)
                    .0
                    - eye;
                order[stage.ring.len - 1 - (i - additive)] = (j, d.dot(d));
            } else {
                order[additive] = (j, 0.);
                additive += 1;
            }
        }
        let counts = ParticleCounts {
            additive: additive as u32,
            alpha: (stage.ring.len - additive) as u32,
        };
        if !commit || vertices.len() < 4 * stage.ring.len || indices.len() < 6 * stage.ring.len {
            return Some(counts);
        }
        order[additive..stage.ring.len].sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        for (k, &(j, _)) in order[..stage.ring.len].iter().enumerate() {
            let grain = stage.ring.slots[j].unwrap().grain;
            let e = &s.emitters[grain.emitter];
            let u = f64::from(pose.time) - grain.birth;
            let age = (u / f64::from(e.lifetime)).clamp(0., 1.) as f32;
            let (p, v) = grain.evaluate(e, u, pose);
            let diameter = f64::from(e.size + (e.end_size - e.size) * age);
            let (x, y) = (right.dot(v), up.dot(v));
            let speed = x.hypot(y);
            let (a, b) = if e.stretch > 0. && speed > 1e-10 {
                let length = (1. + f64::from(e.stretch) * speed / diameter.max(1e-4)).min(16.);
                (
                    (right * x + up * y) * (length / speed),
                    (up * x - right * y) / speed,
                )
            } else {
                (right, up)
            };
            let color = match colors[grain.emitter] {
                Some(paint) => sample_frame_color(&paint, age, s.player, 1.),
                None => sample_trail_color(&e.color, age, s.player, 1.),
            };
            let rgb = color.color_srgb.map(|byte| {
                let c = f32::from(byte) / 255.;
                let linear = if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                };
                linear * e.emission
            });
            for (n, [x, y]) in [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]
                .into_iter()
                .enumerate()
            {
                vertices[4 * k + n] = ParticleVertex {
                    position: (p + (a * x + b * y) * (diameter / 2.)).floats(),
                    uv: [x as f32, y as f32],
                    rgb,
                    intensity: (1. - age) * e.opacity,
                    bloom: e.bloom,
                    shape: e.shape as u32,
                };
            }
            indices[6 * k..6 * k + 6]
                .copy_from_slice(&[0, 1, 2, 0, 2, 3].map(|n| 4 * k as u32 + n));
        }
        *self = stage;
        Some(counts)
    }
}
