use std::ops::{Add, Div, Mul, Neg, Sub};

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Vec3(pub [f64; 3]);

impl Vec3 {
    pub fn dot(self, other: Self) -> f64 {
        self.0[0] * other.0[0] + self.0[1] * other.0[1] + self.0[2] * other.0[2]
    }

    fn magnitude(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn normalized(self) -> Self {
        let magnitude = self.magnitude();
        if magnitude > 1e-12 {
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

impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        Self(self.0.map(|v| v * rhs))
    }
}

impl Div<f64> for Vec3 {
    type Output = Self;
    fn div(self, rhs: f64) -> Self {
        Self(self.0.map(|v| v / rhs))
    }
}

impl Vec3 {
    fn cross(self, rhs: Self) -> Self {
        let [x, y, z] = self.0;
        let [a, b, c] = rhs.0;
        Self([y * c - z * b, z * a - x * c, x * b - y * a])
    }

    pub fn floats(self) -> [f32; 3] {
        self.0.map(|x| x as f32)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Rotation(Vec3, f64);

impl Rotation {
    fn inverse(self) -> Self {
        Self(-self.0, self.1)
    }

    fn compose(self, rhs: Self) -> Self {
        Self(
            self.0 * rhs.1 + rhs.0 * self.1 + self.0.cross(rhs.0),
            self.1 * rhs.1 - self.0.dot(rhs.0),
        )
    }

    fn apply(self, v: Vec3) -> Vec3 {
        v + self.0.cross(v * self.1 + self.0.cross(v)) * 2.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pose {
    pub time: f32,
    bottom: Vec3,
    rotation: Rotation,
}

impl Pose {
    pub(crate) fn rotate(self, v: Vec3) -> Vec3 {
        self.rotation.apply(v)
    }
    pub(crate) fn transform(self, v: Vec3) -> Vec3 {
        self.bottom + self.rotate(v)
    }
    pub fn read(frame: scriptsaber_abi::TrailFrame) -> Option<Self> {
        let [x, y, z, w] = frame.rotation.map(f64::from);
        let v = Vec3([x, y, z]);
        let norm = (v.dot(v) + w * w).sqrt();
        let bottom = Vec3(frame.bottom.map(f64::from));
        (bottom.is_finite() && norm.is_finite() && norm > 1e-6).then(|| Self {
            time: frame.time,
            bottom,
            rotation: Rotation(v / norm, w / norm),
        })
    }

    pub fn axis(self) -> Vec3 {
        self.rotation.apply(Vec3([0., 0., 1.]))
    }

    pub fn point_at(self, z: f32) -> Vec3 {
        self.bottom + self.axis() * f64::from(z)
    }

    // SE(3) logarithm in the origin's coordinates. At a half turn the
    // shortest rotation has no unique sign, even for equivalent q and -q.
    fn log(self, target: Self) -> Option<Twist> {
        let inverse = self.rotation.inverse();
        let Rotation(v, w) = inverse.compose(target.rotation);
        if w.abs() < 1e-5 {
            return None;
        }
        let sine = v.magnitude();
        let theta = 2.0 * sine.atan2(w.abs());
        let omega = v * (w.signum() * if sine < 1e-8 { 2.0 } else { theta / sine });
        let t = inverse.apply(target.bottom - self.bottom);
        let k = if theta < 1e-4 {
            1. / 12. + theta * theta / 720.
        } else {
            (1. - 0.5 * theta * w.abs() / sine) / (theta * theta)
        };
        let cross = omega.cross(t);
        Some(Twist {
            omega,
            velocity: t - cross * 0.5 + omega.cross(cross) * k,
        })
    }

    fn exp(self, twist: Twist, time: f32) -> Self {
        let Twist { omega, velocity } = twist;
        let theta = omega.magnitude();
        let (sin, cos) = (theta * 0.5).sin_cos();
        // Left Jacobian of SO(3), with series near zero to avoid cancellation.
        let (scale, a, b) = if theta < 1e-4 {
            let t2 = theta * theta;
            (0.5 - t2 / 48., 0.5 - t2 / 24., 1. / 6. - t2 / 120.)
        } else {
            let scale = sin / theta;
            (
                scale,
                2. * scale * scale,
                (1. - 2. * scale * cos) / (theta * theta),
            )
        };
        let cross = omega.cross(velocity);
        Self {
            time,
            bottom: self.bottom
                + self
                    .rotation
                    .apply(velocity + cross * a + omega.cross(cross) * b),
            rotation: self.rotation.compose(Rotation(omega * scale, cos)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Twist {
    omega: Vec3,
    velocity: Vec3,
}

impl Twist {
    fn scaled(self, factor: f64) -> Self {
        Self {
            omega: self.omega * factor,
            velocity: self.velocity * factor,
        }
    }
}

pub(super) struct Curve {
    first: Pose,
    last: Pose,
    center: Pose,
    nodes: [(f64, Twist); 4],
    count: usize,
}

impl Curve {
    pub fn new(before: Option<Pose>, first: Pose, last: Pose, after: Option<Pose>) -> Option<Self> {
        let half = first.log(last)?.scaled(0.5);
        let center = first.exp(half, first.time);
        // B and C are exactly opposite in the midpoint chart. Exclude an
        // outer observation if its log would cross the chart's branch cut.
        let mut nodes = [(0., Twist::default()); 4];
        nodes[0] = (0., half.scaled(-1.));
        nodes[1] = (1., half);
        let mut count = 2;
        for (pose, neighbor) in [(before, nodes[0].1), (after, nodes[1].1)] {
            if let Some(pose) = pose
                && let Some(twist) = center.log(pose)
                && (twist.omega - neighbor.omega).magnitude() < std::f64::consts::PI
            {
                nodes[count] = (
                    (f64::from(pose.time) - f64::from(first.time))
                        / (f64::from(last.time) - f64::from(first.time)),
                    twist,
                );
                count += 1;
            }
        }
        Some(Self {
            first,
            last,
            center,
            nodes,
            count,
        })
    }

    pub fn evaluate(&self, u: f64) -> Pose {
        if u <= 0. {
            return self.first;
        }
        if u >= 1. {
            return self.last;
        }
        let nodes = &self.nodes[..self.count];
        let mut result = Twist::default();
        for &(x, value) in nodes {
            let mut weight = 1.;
            for &(y, _) in nodes {
                if x != y {
                    weight *= (u - y) / (x - y);
                }
            }
            result.omega = result.omega + value.omega * weight;
            result.velocity = result.velocity + value.velocity * weight;
        }
        let time = f64::from(self.first.time) * (1. - u) + f64::from(self.last.time) * u;
        self.center.exp(result, time as f32)
    }

    pub fn direction_at(&self, u: f64, z: f32) -> Vec3 {
        let delta = 1e-5;
        let from = self.evaluate(u - delta).point_at(z);
        let to = self.evaluate(u + delta).point_at(z);
        (to - from).normalized()
    }
}
