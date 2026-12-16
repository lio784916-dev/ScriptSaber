//! Caller-owned geometry for plane and line trails, in meters and seconds.

use scriptsaber_abi::{TRAIL_LINE, TRAIL_PLANE, TrailFrame, TrailProjection, TrailSection};
use scriptsaber_model::{
    BladeColor, FramePaint, GradientStop, TrailColor, TrailDefinition, TrailSample,
};

pub(crate) mod curve;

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
    // The interval ending here owns its tessellation, including both endpoints.
    incoming: [TrailSection; (1 << MAX_DEPTH) + 1],
    len: usize,
    previous: Option<Pose>,
    before: Option<Pose>,
    after: Option<Pose>,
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
/// performed. Keep the settings fixed for the lifetime of the history.
pub fn update_trail_geometry(
    state: &mut TrailState,
    history: &mut [TrailHistorySample],
    frame: TrailFrame,
    settings: TrailSettings,
    projection: TrailProjection,
    sections: &mut [TrailSection],
) -> Result<usize, TrailGeometryError> {
    stage_trail_geometry(state, history, frame, settings, projection, sections, true)
}

/// A size query uses the same staging buffers but never commits observations.
pub fn stage_trail_geometry(
    state: &mut TrailState,
    history: &mut [TrailHistorySample],
    frame: TrailFrame,
    settings: TrailSettings,
    projection: TrailProjection,
    sections: &mut [TrailSection],
    commit: bool,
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
        if commit {
            state.break_before_next = 1;
        }
        return Ok(0);
    }

    let geometry = Geometry {
        oldest: frame.time - settings.duration,
        settings,
        projection,
    };
    let mut retained = if frame.time < state.now {
        0
    } else {
        state.sample_count
    };
    // Stage at most two intervals. D refines B-C once, and C-D is provisional.
    let mut tail = [TrailHistorySample::default(); 2];
    let mut added = 0;
    if let Some(pose) = Pose::read(frame) {
        let replacing = retained > 0 && history[retained - 1].pose.time == frame.time;
        let mut split = state.break_before_next != 0;
        if replacing {
            retained -= 1;
            split |= history[retained].previous.is_none();
        }
        let mut next = TrailHistorySample {
            pose,
            ..Default::default()
        };
        if !split && retained > 0 {
            let last = &history[retained - 1];
            if pose.time - last.pose.time < 0.1
                && let Some(curve) = Curve::new(last.previous, last.pose, pose, None)
            {
                if !replacing && last.previous.is_some() {
                    let mut revised = *last;
                    revised.after = Some(pose);
                    if let Some(final_curve) = revised.curve() {
                        geometry.fill(&mut revised, &final_curve);
                    }
                    retained -= 1;
                    tail[added] = revised;
                    added += 1;
                }
                next.previous = Some(last.pose);
                next.before = last.previous;
                geometry.fill(&mut next, &curve);
            }
        }
        tail[added] = next;
        added += 1;
    }
    let tail = &tail[..added];
    let total = retained + added;
    let sample = |i: usize| {
        if i < retained {
            &history[i]
        } else {
            &tail[i - retained]
        }
    };
    let mut start = total.saturating_sub(MAX_TRAIL_SAMPLES);
    while start + 1 < total && sample(start + 1).pose.time <= geometry.oldest {
        start += 1;
    }
    let count = total - start;
    let mut written = 0;
    // Count first so that a short buffer leaves both history and output intact.
    let mut connected = false;
    for i in start + 1..total {
        let item = sample(i);
        if item.len > 0 {
            written += item.len - item.skip(geometry.oldest) - usize::from(connected);
        }
        connected = item.len > 0;
    }
    if count > history.len() || written > sections.len() {
        return Err(TrailGeometryError::BufferTooSmall {
            history: count,
            sections: written,
        });
    }
    let mut offset = 0;
    connected = false;
    for i in start + 1..total {
        let item = sample(i);
        if item.len > 0 {
            let skip = item.skip(geometry.oldest);
            for j in skip + usize::from(connected)..item.len {
                let mut section = item.incoming[j];
                if j == skip && section.time < geometry.oldest {
                    let from = item.incoming[0].time;
                    let u = (f64::from(geometry.oldest) - f64::from(from))
                        / (f64::from(item.pose.time) - f64::from(from));
                    if let Some(curve) = item.curve() {
                        section = geometry.section_at(&curve, u);
                    }
                } else if j == 0 && sample(i - 1).len > 0 {
                    // Keep the incoming tangent even after its interval expires.
                    let prev = sample(i - 1);
                    section = prev.incoming[prev.len - 1];
                }
                let newness = ((section.time - geometry.oldest) / settings.duration).clamp(0., 1.);
                section.age = 1. - newness;
                section.intensity = newness * settings.opacity;
                section.joins_previous = u32::from(connected);
                sections[offset] = section;
                offset += 1;
                connected = true;
            }
        } else {
            connected = false;
        }
    }
    if commit {
        if start < retained {
            history.copy_within(start..retained, 0);
        }
        history[retained.saturating_sub(start)..count]
            .copy_from_slice(&tail[start.saturating_sub(retained)..]);
        *state = TrailState {
            sample_count: count,
            now: frame.time,
            break_before_next: u32::from(added == 0),
        };
    }
    Ok(written)
}

impl TrailHistorySample {
    fn curve(&self) -> Option<Curve> {
        Curve::new(self.before, self.previous?, self.pose, self.after)
    }

    // Keep one section at the cutoff, replacing it by the precise clipped pose.
    fn skip(&self, oldest: f32) -> usize {
        self.incoming[..self.len]
            .partition_point(|s| s.time <= oldest)
            .saturating_sub(1)
    }
}

struct Geometry {
    oldest: f32,
    settings: TrailSettings,
    projection: TrailProjection,
}

impl Geometry {
    fn fill(&self, item: &mut TrailHistorySample, curve: &Curve) {
        let first = self.section_at(curve, 0.);
        let last = self.section_at(curve, 1.);
        item.incoming[0] = first;
        item.len = 1;
        self.subdivide(curve, (0., first), (1., last), 0, None, &mut |section| {
            item.incoming[item.len] = section;
            item.len += 1;
        });
    }

    fn section_at(&self, curve: &Curve, u: f64) -> TrailSection {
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
                direction = pose.axis();
            }
            (point, point, direction.normalized())
        };
        TrailSection {
            time: pose.time,
            first: first.floats(),
            second: second.floats(),
            direction: direction.floats(),
            ..TrailSection::default()
        }
    }

    fn subdivide(
        &self,
        curve: &Curve,
        (from, first): (f64, TrailSection),
        (to, last): (f64, TrailSection),
        depth: u32,
        known_middle: Option<TrailSection>,
        push: &mut impl FnMut(TrailSection),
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
        push(last);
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
    let [x, y] = project_centered(projection, point.floats())?;
    Some(Vec3([x, y, 0.0].map(f64::from)))
}

fn exceeds_tolerance(
    projection: &TrailProjection,
    point: [f32; 3],
    first: [f32; 3],
    last: [f32; 3],
) -> bool {
    let [point, first, last] = [point, first, last].map(|v| Vec3(v.map(f64::from)));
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

fn distance_to_segment_squared(point: Vec3, first: Vec3, last: Vec3) -> f64 {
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
        FramePaint::Rate(_) => unreachable!("particle rate in color update"),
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
