use std::ops::{Add, Div, Mul, Neg, Sub};

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Vec3(pub [f32; 3]);

impl Vec3 {
    pub fn dot(self, other: Self) -> f32 {
        self.0[0] * other.0[0] + self.0[1] * other.0[1] + self.0[2] * other.0[2]
    }

    fn magnitude(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn normalized(self) -> Self {
        let magnitude = self.magnitude();
        if magnitude > 1e-5 {
            self / magnitude
        } else {
            Self::default()
        }
    }

    pub fn is_finite(self) -> bool {
        self.0.iter().all(|v| v.is_finite())
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + rhs.0[i]))
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] - rhs.0[i]))
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self(self.0.map(|v| -v))
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        Self(self.0.map(|v| v * rhs))
    }
}

impl Div<f32> for Vec3 {
    type Output = Self;
    fn div(self, rhs: f32) -> Self {
        Self(self.0.map(|v| v / rhs))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pose {
    pub time: f32,
    pub bottom: Vec3,
    pub axis: Vec3,
}

impl Pose {
    pub fn point_at(self, z: f32) -> Vec3 {
        self.bottom + self.axis * z
    }
}

pub(super) struct Curve {
    first: Pose,
    last: Pose,
    bottom_start: Vec3,
    bottom_end: Vec3,
    axis_start: Vec3,
    axis_end: Vec3,
    control1: Vec3,
    control2: Vec3,
}

impl Curve {
    pub fn new(before: Option<Pose>, first: Pose, last: Pose, after: Option<Pose>) -> Self {
        let duration = last.time - first.time;
        let velocity = (last.bottom - first.bottom) / duration;
        let bottom_start = before.map_or(velocity, |before| {
            let elapsed = first.time - before.time;
            tangent(
                (first.bottom - before.bottom) / elapsed,
                velocity,
                elapsed,
                duration,
            )
        });
        let bottom_end = after.map_or(velocity, |after| {
            let elapsed = after.time - last.time;
            tangent(
                velocity,
                (after.bottom - last.bottom) / elapsed,
                duration,
                elapsed,
            )
        });
        let start_velocity = log(first.axis, last.axis) / duration;
        let end_velocity = -log(last.axis, first.axis) / duration;
        let axis_start = before.map_or(start_velocity, |before| {
            let elapsed = first.time - before.time;
            tangent(
                -log(first.axis, before.axis) / elapsed,
                start_velocity,
                elapsed,
                duration,
            )
        }) * duration;
        let axis_end = after.map_or(end_velocity, |after| {
            let elapsed = after.time - last.time;
            tangent(
                end_velocity,
                log(last.axis, after.axis) / elapsed,
                duration,
                elapsed,
            )
        }) * duration;
        Self {
            first,
            last,
            bottom_start,
            bottom_end,
            axis_start,
            axis_end,
            control1: exp(first.axis, axis_start / 3.0),
            control2: exp(last.axis, -axis_end / 3.0),
        }
    }

    pub fn evaluate(&self, u: f32) -> Pose {
        if u <= 0.0 {
            return self.first;
        }
        if u >= 1.0 {
            return self.last;
        }
        let duration = self.last.time - self.first.time;
        let start = self.bottom_start * duration;
        let end = self.bottom_end * duration;
        let displacement = self.last.bottom - self.first.bottom;
        let bottom = self.first.bottom
            + (displacement * (u * (3.0 - 2.0 * u))
                + start * ((1.0 - u) * (1.0 - u))
                + end * (u * (u - 1.0)))
                * u;
        Pose {
            time: self.first.time + duration * u,
            bottom,
            axis: self.axis_at(u),
        }
    }

    fn axis_at(&self, u: f32) -> Vec3 {
        if u <= 0.0 {
            return self.first.axis;
        }
        if u >= 1.0 {
            return self.last.axis;
        }
        let a = slerp(self.first.axis, self.control1, u);
        let b = slerp(self.control1, self.control2, u);
        let c = slerp(self.control2, self.last.axis, u);
        slerp(slerp(a, b, u), slerp(b, c, u), u)
    }

    pub fn direction_at(&self, u: f32, z: f32) -> Vec3 {
        let duration = self.last.time - self.first.time;
        let displacement = self.last.bottom - self.first.bottom;
        let mut direction = displacement * (6.0 * u * (1.0 - u))
            + self.bottom_start * (duration * ((3.0 * u - 4.0) * u + 1.0))
            + self.bottom_end * (duration * ((3.0 * u - 2.0) * u));
        if z != 0.0 {
            direction = direction + self.axis_derivative(u) * z;
        }
        if direction.dot(direction) <= 1e-10 {
            direction = displacement + (self.last.axis - self.first.axis) * z;
        }
        direction.normalized()
    }

    fn axis_derivative(&self, u: f32) -> Vec3 {
        if u <= 0.0 {
            return self.axis_start;
        }
        if u >= 1.0 {
            return self.axis_end;
        }
        let from = (u - 0.02).max(0.0);
        let to = (u + 0.02).min(1.0);
        (self.axis_at(to) - self.axis_at(from)) / (to - from)
    }
}

fn tangent(incoming: Vec3, outgoing: Vec3, incoming_time: f32, outgoing_time: f32) -> Vec3 {
    let in_speed = incoming.magnitude();
    let out_speed = outgoing.magnitude();
    if in_speed < 1e-6 || out_speed < 1e-6 || incoming.dot(outgoing) <= 0.0 {
        return Vec3::default();
    }
    let tangent =
        (incoming * outgoing_time + outgoing * incoming_time) / (incoming_time + outgoing_time);
    let limit = 3.0 * in_speed.min(out_speed);
    let squared = tangent.dot(tangent);
    if squared > limit * limit {
        (tangent / squared.sqrt()) * limit
    } else {
        tangent
    }
}

fn log(origin: Vec3, target: Vec3) -> Vec3 {
    let dot = origin.dot(target).clamp(-1.0, 1.0);
    let perpendicular = target - origin * dot;
    let sine = perpendicular.magnitude();
    if sine < 1e-6 {
        perpendicular
    } else {
        perpendicular * (sine.atan2(dot) / sine)
    }
}

fn exp(origin: Vec3, tangent: Vec3) -> Vec3 {
    let angle = tangent.magnitude();
    if angle < 1e-6 {
        return (origin + tangent).normalized();
    }
    (origin * angle.cos() + tangent * (angle.sin() / angle)).normalized()
}

fn slerp(from: Vec3, to: Vec3, u: f32) -> Vec3 {
    let dot = from.dot(to).clamp(-1.0, 1.0);
    if dot > 0.9995 {
        return (from + (to - from) * u).normalized();
    }
    let angle = dot.acos();
    let inverse_sine = 1.0 / angle.sin();
    (from * (((1.0 - u) * angle).sin() * inverse_sine) + to * ((u * angle).sin() * inverse_sine))
        .normalized()
}
