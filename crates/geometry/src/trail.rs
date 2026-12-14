//! Caller-owned geometry for plane and line trails, in meters and seconds.

use scriptsaber_abi::{TRAIL_LINE, TRAIL_PLANE, TrailFrame, TrailProjection, TrailSection};
use scriptsaber_model::{
    BladeColor, FramePaint, GradientStop, TrailColor, TrailDefinition, TrailSample,
};

mod curve;

use curve::{Curve, Pose, Vec3};

use scriptsaber_abi::MAX_TRAIL_DEPTH as MAX_DEPTH;
pub use scriptsaber_abi::{MAX_TRAIL_SAMPLES, MAX_TRAIL_SECTIONS};

/// Zero-initialize at creation. Set `break_before_next` to 1 after hiding the trail.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrailState {
    pub sample_count: usize,
    pub now: f32,
    pub break_before_next: u32,
}

/// Preserve the first `sample_count` entries across calls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrailHistorySample {
    pose: Pose,
    starts_strip: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TrailSettings {
    /// 1 = plane; 2 = line.
    pub kind: u32,
    pub bottom: f32,
    pub top: f32,
    pub z: f32,
    pub duration: f32,
    pub opacity: f32,
}

impl From<&TrailDefinition> for TrailSettings {
    fn from(trail: &TrailDefinition) -> Self {
        Self {
            kind: trail.kind() as u32,
            bottom: trail.bottom_m(),
            top: trail.top_m(),
            z: trail.z_m(),
            duration: trail.duration_s(),
            opacity: trail.opacity(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailGeometryError {
    InvalidArgument,
    BufferTooSmall { history: usize, sections: usize },
}

/// Records one frame and writes its sections oldest first. A nonfinite timestamp
/// marks a break and publishes no sections; the caller can keep its last mesh.
/// On error, state, history and sections are unchanged. No heap allocation is
/// performed. Reserve the MAX_TRAIL_* capacities to avoid counting sections twice.
pub fn update_trail_geometry(
    state: &mut TrailState,
    history: &mut [TrailHistorySample],
    frame: TrailFrame,
    settings: TrailSettings,
    projection: TrailProjection,
    sections: &mut [TrailSection],
) -> Result<usize, TrailGeometryError> {
    if state.sample_count > history.len().min(MAX_TRAIL_SAMPLES)
        || !state.now.is_finite()
        || state.break_before_next > 1
        || !matches!(settings.kind, TRAIL_PLANE | TRAIL_LINE)
        || ![
            settings.bottom,
            settings.top,
            settings.z,
            settings.duration,
            settings.opacity,
        ]
        .iter()
        .all(|value| value.is_finite())
        || settings.duration <= 0.0
        || !(0.0..=1.0).contains(&settings.opacity)
    {
        return Err(TrailGeometryError::InvalidArgument);
    }
    if !frame.time.is_finite() {
        state.break_before_next = 1;
        return Ok(0);
    }

    // Stage the update so even a failed capacity probe leaves the history intact.
    let mut pending = [TrailHistorySample::default(); MAX_TRAIL_SAMPLES + 1];
    let mut count = if frame.time < state.now {
        0
    } else {
        state.sample_count
    };
    pending[..count].copy_from_slice(&history[..count]);
    let mut starts_strip = state.break_before_next;
    let bottom = Vec3(frame.bottom);
    let axis = Vec3(frame.tip) - bottom;
    if bottom.is_finite() && axis.is_finite() && axis.dot(axis) > 1e-8 {
        let axis = axis.normalized();
        if count > 0 && pending[count - 1].pose.time == frame.time {
            count -= 1;
            starts_strip |= pending[count].starts_strip;
        }
        if count > 0 {
            let prev = pending[count - 1].pose;
            starts_strip |=
                u32::from(frame.time - prev.time >= 0.1 || prev.axis.dot(axis) <= -0.999);
        }
        pending[count] = TrailHistorySample {
            pose: Pose {
                time: frame.time,
                bottom,
                axis,
            },
            starts_strip,
        };
        count += 1;
        starts_strip = 0;
    } else {
        starts_strip = 1;
    }

    let oldest = frame.time - settings.duration;
    let mut expired = 0;
    while expired + 1 < count && pending[expired + 1].pose.time <= oldest {
        expired += 1;
    }
    let samples = &pending[expired.max(count.saturating_sub(MAX_TRAIL_SAMPLES))..count];
    let geometry = Geometry {
        oldest,
        settings,
        projection,
    };
    let upper_bound = if samples.len() < 2 {
        0
    } else {
        1 + (samples.len() - 1) * (1 << MAX_DEPTH)
    };
    if samples.len() > history.len() || upper_bound > sections.len() {
        let required = geometry.build(samples, |_| {});
        if samples.len() > history.len() || required > sections.len() {
            return Err(TrailGeometryError::BufferTooSmall {
                history: samples.len(),
                sections: required,
            });
        }
    }
    let mut written = 0;
    geometry.build(samples, |section| {
        sections[written] = section;
        written += 1;
    });
    history[..samples.len()].copy_from_slice(samples);
    *state = TrailState {
        sample_count: samples.len(),
        now: frame.time,
        break_before_next: starts_strip,
    };
    Ok(written)
}

struct Geometry {
    oldest: f32,
    settings: TrailSettings,
    projection: TrailProjection,
}

impl Geometry {
    fn build(&self, samples: &[TrailHistorySample], mut write: impl FnMut(TrailSection)) -> usize {
        let mut count = 0;
        let mut previous = None;
        let mut push = |mut section: TrailSection, joins| {
            let newness = ((section.time - self.oldest) / self.settings.duration).clamp(0.0, 1.0);
            section.age = 1.0 - newness;
            section.intensity = newness * self.settings.opacity;
            section.joins_previous = u32::from(joins);
            count += 1;
            write(section);
        };
        for (index, pair) in samples.windows(2).enumerate() {
            let [first, next] = [pair[0], pair[1]];
            if next.starts_strip != 0 || next.pose.time <= self.oldest {
                previous = None;
                continue;
            }
            let before = (index > 0 && first.starts_strip == 0).then(|| samples[index - 1].pose);
            let after = samples
                .get(index + 2)
                .filter(|s| s.starts_strip == 0)
                .map(|s| s.pose);
            let curve = Curve::new(before, first.pose, next.pose, after);
            let from =
                ((self.oldest - first.pose.time) / (next.pose.time - first.pose.time)).max(0.0);
            let start = previous.unwrap_or_else(|| {
                let start = self.section_at(&curve, from);
                push(start, false);
                start
            });
            let end = self.section_at(&curve, 1.0);
            self.subdivide(&curve, (from, start), (1.0, end), 0, None, &mut push);
            previous = Some(end);
        }
        count
    }

    fn section_at(&self, curve: &Curve, u: f32) -> TrailSection {
        let pose = curve.evaluate(u);
        let (first, second, direction) = if self.settings.kind == TRAIL_PLANE {
            (
                pose.point_at(self.settings.bottom),
                pose.point_at(self.settings.top),
                Vec3::default(),
            )
        } else {
            let point = pose.point_at(self.settings.z);
            let mut direction = curve.direction_at(u, self.settings.z);
            if direction.dot(direction) <= 1e-10 {
                direction = pose.axis;
            }
            (point, point, direction.normalized())
        };
        TrailSection {
            time: pose.time,
            first: first.0,
            second: second.0,
            direction: direction.0,
            ..TrailSection::default()
        }
    }

    fn subdivide(
        &self,
        curve: &Curve,
        (from, first): (f32, TrailSection),
        (to, last): (f32, TrailSection),
        depth: u32,
        known_middle: Option<TrailSection>,
        push: &mut impl FnMut(TrailSection, bool),
    ) {
        if depth < MAX_DEPTH {
            let halfway = (from + to) * 0.5;
            let middle = known_middle.unwrap_or_else(|| self.section_at(curve, halfway));
            // Quarter points also detect inflections through the chord midpoint.
            let quarter = self.section_at(curve, (from + halfway) * 0.5);
            let three_quarters = self.section_at(curve, (halfway + to) * 0.5);
            if [middle, quarter, three_quarters].iter().any(|sample| {
                exceeds_tolerance(&self.projection, sample.first, first.first, last.first)
                    || (self.settings.kind == TRAIL_PLANE
                        && exceeds_tolerance(
                            &self.projection,
                            sample.second,
                            first.second,
                            last.second,
                        ))
            }) {
                self.subdivide(
                    curve,
                    (from, first),
                    (halfway, middle),
                    depth + 1,
                    Some(quarter),
                    push,
                );
                self.subdivide(
                    curve,
                    (halfway, middle),
                    (to, last),
                    depth + 1,
                    Some(three_quarters),
                    push,
                );
                return;
            }
        }
        push(last, true);
    }
}

/// Project to pixels relative to the viewport center, with +Y pointing up.
pub fn project_centered(projection: &TrailProjection, [x, y, z]: [f32; 3]) -> Option<[f32; 2]> {
    let [cx, cy, cz, w] = projection
        .matrix
        .map(|r| r[0] * x + r[1] * y + r[2] * z + r[3]);
    if w <= 0.0 || cz < -w || cz > w {
        return None;
    }
    let pixel = [
        cx * (projection.width * 0.5) / w,
        cy * (projection.height * 0.5) / w,
    ];
    pixel.iter().all(|value| value.is_finite()).then_some(pixel)
}

fn project(projection: &TrailProjection, point: Vec3) -> Option<Vec3> {
    let [x, y] = project_centered(projection, point.0)?;
    Some(Vec3([x, y, 0.0]))
}

fn exceeds_tolerance(
    projection: &TrailProjection,
    point: [f32; 3],
    first: [f32; 3],
    last: [f32; 3],
) -> bool {
    let (point, first, last) = (Vec3(point), Vec3(first), Vec3(last));
    if projection.width > 0.0
        && projection.height > 0.0
        && let (Some(p), Some(a), Some(b)) = (
            project(projection, point),
            project(projection, first),
            project(projection, last),
        )
    {
        return distance_to_segment_squared(p, a, b) > 0.75 * 0.75;
    }
    distance_to_segment_squared(point, first, last) > 0.001 * 0.001
}

fn distance_to_segment_squared(point: Vec3, first: Vec3, last: Vec3) -> f32 {
    let segment = last - first;
    let length_squared = segment.dot(segment);
    let offset = point - first;
    let along = if length_squared > 0.0 {
        (offset.dot(segment) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let error = offset - segment * along;
    error.dot(error)
}

/// Samples the color at a normalized age. The age is clamped to 0..=1.
/// Equal positions use the later stop.
pub fn sample_trail_color(
    color: &TrailColor,
    age: f32,
    player_color_srgb: [u8; 3],
    emission: f32,
) -> TrailSample {
    match color {
        TrailColor::Solid(color) => resolved_color(*color, player_color_srgb, emission),
        TrailColor::Gradient(stops) => sample_gradient(stops, age, player_color_srgb, emission),
    }
}

/// Samples a compiled frame's fixed-capacity stops without constructing a trail definition.
pub fn sample_frame_color(
    paint: &FramePaint,
    age: f32,
    player_color_srgb: [u8; 3],
    emission: f32,
) -> TrailSample {
    match paint {
        FramePaint::Solid(rgb) => {
            resolved_color(BladeColor::FixedSrgb(*rgb), player_color_srgb, emission)
        }
        FramePaint::Gradient(stops) => {
            sample_gradient(stops.stops(), age, player_color_srgb, emission)
        }
    }
}

fn resolved_color(color: BladeColor, player_color_srgb: [u8; 3], emission: f32) -> TrailSample {
    let (color_srgb, bloom_alpha) = match color {
        BladeColor::PlayerColor => (player_color_srgb, emission.clamp(0.0, 1.0)),
        BladeColor::FixedSrgb(color) => (color, 0.0),
    };
    TrailSample {
        color_srgb,
        bloom_alpha,
    }
}

fn sample_gradient(
    stops: &[GradientStop],
    age: f32,
    player_color_srgb: [u8; 3],
    emission: f32,
) -> TrailSample {
    let age = age.clamp(0.0, 1.0);
    let first = stops.first().expect("validated gradients have stops");
    let last = stops.last().expect("validated gradients have stops");
    if age < first.position {
        return resolved_color(first.color, player_color_srgb, emission);
    }
    if age >= last.position {
        return resolved_color(last.color, player_color_srgb, emission);
    }
    let index = stops
        .iter()
        .rposition(|stop| stop.position <= age)
        .unwrap_or(0);
    let from = stops[index];
    let to = stops[index + 1];
    let amount = f64::from((age - from.position) / (to.position - from.position));
    let from_resolved = resolved_color(from.color, player_color_srgb, emission);
    let to_resolved = resolved_color(to.color, player_color_srgb, emission);
    TrailSample {
        color_srgb: mix_srgb(from_resolved.color_srgb, to_resolved.color_srgb, amount),
        bloom_alpha: mix_alpha(from_resolved.bloom_alpha, to_resolved.bloom_alpha, amount),
    }
}

fn mix_srgb(from: [u8; 3], to: [u8; 3], amount: f64) -> [u8; 3] {
    std::array::from_fn(|index| {
        let from = f64::from(from[index]);
        let to = f64::from(to[index]);
        (from + (to - from) * amount).round() as u8
    })
}

fn mix_alpha(from: f32, to: f32, amount: f64) -> f32 {
    (f64::from(from) + (f64::from(to) - f64::from(from)) * amount) as f32
}
