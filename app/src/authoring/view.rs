use serde_json::{Value, json};

use crate::{authoring::Result, settings::Language};

const POSITION_LIMIT_M: f64 = 1_000_000.0;
const ROTATION_LIMIT_DEG: f64 = 360.0;

/// A rotation of a blade-local point by Euler angles in degrees.
#[derive(Clone, Copy, Debug)]
pub struct Rotation {
    axes: [[f64; 3]; 3],
}

impl Rotation {
    /// Rows of Rz * Ry * Rx: the local point rotates around X, then Y, then Z.
    pub fn new(degrees: [f64; 3]) -> Self {
        let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(|angle| angle.to_radians().sin_cos());
        Self {
            axes: [
                [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
                [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
                [-sy, cy * sx, cy * cx],
            ],
        }
    }

    /// Rotates a point around the saber origin in the same space as the angles.
    pub fn apply(&self, point: [f64; 3]) -> [f64; 3] {
        self.axes
            .map(|axis| axis[0] * point[0] + axis[1] * point[1] + axis[2] * point[2])
    }

    pub(crate) fn with_local_z(self, radians: f64) -> Self {
        let (s, c) = radians.sin_cos();
        Self {
            axes: self
                .axes
                .map(|[x, y, z]| [x * c + y * s, -x * s + y * c, z]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaberSide {
    Left,
    Right,
}

impl SaberSide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaberView {
    pub visible: bool,
    pub position_m: [f64; 3],
    pub rotation_deg: [f64; 3],
    pub speed_mps: f32,
}

impl SaberView {
    fn default_for(side: SaberSide) -> Self {
        let offset = match side {
            SaberSide::Left => 0.12,
            SaberSide::Right => -0.12,
        };
        Self {
            visible: true,
            position_m: [0.0, offset, 0.0],
            rotation_deg: [0.0; 3],
            speed_mps: 0.0,
        }
    }

    pub fn json(self) -> Value {
        json!({
            "visible": self.visible,
            "positionM": self.position_m,
            "rotationDeg": self.rotation_deg,
            "speedMps": self.speed_mps,
        })
    }

    fn validate(self, side: SaberSide) -> Result<()> {
        let side = side.as_str();
        validate_components(
            &format!("{side} saber position in meters"),
            self.position_m,
            POSITION_LIMIT_M,
        )?;
        validate_components(
            &format!("{side} saber rotation in degrees"),
            self.rotation_deg,
            ROTATION_LIMIT_DEG,
        )?;
        if !self.speed_mps.is_finite() || self.speed_mps < 0.0 {
            return Err(format!("{side} saber speed must be finite and nonnegative in m/s").into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Swing {
    #[default]
    Stopped,
    Playing(SwingCycle),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwingCycle {
    bpm: f64,
    phase: f64,
}

const MIN_TEMPO: f64 = 15.0;
const UPRIGHT_PHASE: f64 = 0.25;
pub(crate) const SWING_HALF_ANGLE_DEG: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TempoChange {
    Slower,
    Faster,
}

impl TempoChange {
    pub fn caption(self, language: Language) -> &'static str {
        match self {
            Self::Slower => language.text("Slower", "遅く"),
            Self::Faster => language.text("Faster", "速く"),
        }
    }
}

impl Swing {
    pub fn playing(bpm: f64, phase: f64) -> Result<Self> {
        if !bpm.is_finite() || bpm < MIN_TEMPO {
            return Err("swing BPM must be finite and at least 15".into());
        }
        if !(0.0..1.0).contains(&phase) {
            return Err("swing phase must be in [0, 1)".into());
        }
        Ok(Self::Playing(SwingCycle { bpm, phase }))
    }

    pub(crate) fn advance(&mut self, dt: f64) -> bool {
        let Self::Playing(cycle) = self else {
            return false;
        };
        cycle.phase = cycle.phase_after(dt);
        true
    }

    pub(crate) fn at_time(self, time_s: f64) -> Self {
        match self {
            Self::Stopped => self,
            Self::Playing(cycle) => Self::Playing(SwingCycle {
                phase: cycle.elapsed_cycles(time_s).rem_euclid(1.0).fract(),
                ..cycle
            }),
        }
    }

    pub(crate) fn pose(self, mut saber: SaberView, blade_length: f64) -> SaberView {
        saber.speed_mps = 0.0;
        if let Self::Playing(cycle) = self {
            saber.rotation_deg[0] += cycle.angle_deg(0.0);
            let slope = (std::f64::consts::PI * (2.0 * cycle.phase).fract()).sin();
            let radians_per_beat = SWING_HALF_ANGLE_DEG.to_radians() * std::f64::consts::TAU;
            let angular_speed = (slope.abs() * radians_per_beat / 60.0) * cycle.bpm;
            saber.speed_mps = (blade_length * angular_speed).min(f64::from(f32::MAX)) as f32;
        }
        saber
    }

    pub(crate) fn change_tempo(&mut self, change: TempoChange) {
        *self = match (*self, change) {
            (Self::Stopped, TempoChange::Slower) => Self::Stopped,
            (Self::Stopped, TempoChange::Faster) => Self::Playing(SwingCycle {
                bpm: MIN_TEMPO,
                phase: UPRIGHT_PHASE,
            }),
            (Self::Playing(cycle), TempoChange::Slower) if cycle.bpm == MIN_TEMPO => Self::Stopped,
            (Self::Playing(cycle), change) => {
                let bpm = match change {
                    TempoChange::Slower => (cycle.bpm * 0.5).max(MIN_TEMPO),
                    TempoChange::Faster => (cycle.bpm * 2.0).min(f64::MAX),
                };
                Self::Playing(SwingCycle { bpm, ..cycle })
            }
        };
    }

    pub(crate) fn set_tempo(&mut self, bpm: f64) -> Result<()> {
        let phase = match self {
            Self::Stopped => UPRIGHT_PHASE,
            Self::Playing(cycle) => cycle.phase,
        };
        *self = Self::playing(bpm, phase)?;
        Ok(())
    }

    pub(crate) fn tempo_label(self, language: Language) -> String {
        let Self::Playing(cycle) = self else {
            return language.text("Stopped", "停止").into();
        };
        let value = if cycle.bpm >= 10_000.0 {
            format!("{:.2e}", cycle.bpm)
        } else {
            let decimal = format!("{:.2}", cycle.bpm);
            decimal
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        format!("{value} BPM")
    }

    pub fn json(self) -> Value {
        match self {
            Self::Stopped => Value::Null,
            Self::Playing(cycle) => json!({ "bpm": cycle.bpm, "phase": cycle.phase }),
        }
    }
}

impl SwingCycle {
    pub(crate) fn bpm(self) -> f64 {
        self.bpm
    }

    pub(crate) fn phase(self) -> f64 {
        self.phase
    }

    fn elapsed_cycles(self, time_s: f64) -> f64 {
        // Reduce in seconds first so even large times and tempos give a finite cycle fraction.
        let period = 60.0 / self.bpm;
        (time_s % period) / period
    }

    fn phase_after(self, dt: f64) -> f64 {
        (self.phase + self.elapsed_cycles(dt))
            .rem_euclid(1.0)
            .fract()
    }

    pub(crate) fn angle_deg(self, offset_s: f64) -> f64 {
        let phase = self.phase_after(offset_s);
        SWING_HALF_ANGLE_DEG * (std::f64::consts::TAU * phase).cos()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewSettings {
    pub left: SaberView,
    pub right: SaberView,
    pub swing: Swing,
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            left: SaberView::default_for(SaberSide::Left),
            right: SaberView::default_for(SaberSide::Right),
            swing: Swing::default(),
        }
    }
}

impl ViewSettings {
    pub fn saber(&self, side: SaberSide) -> &SaberView {
        match side {
            SaberSide::Left => &self.left,
            SaberSide::Right => &self.right,
        }
    }

    pub(crate) fn saber_mut(&mut self, side: SaberSide) -> &mut SaberView {
        match side {
            SaberSide::Left => &mut self.left,
            SaberSide::Right => &mut self.right,
        }
    }

    pub fn json(self) -> Value {
        json!({
            "left": self.left.json(),
            "right": self.right.json(),
            "swingPlayback": self.swing.json(),
        })
    }

    pub(crate) fn validate(self) -> Result<()> {
        self.left.validate(SaberSide::Left)?;
        self.right.validate(SaberSide::Right)?;
        Ok(())
    }
}

fn validate_components(name: &str, components: [f64; 3], limit: f64) -> Result<()> {
    if components
        .into_iter()
        .all(|value| (-limit..=limit).contains(&value))
    {
        return Ok(());
    }
    Err(format!("each {name} component must be between -{limit} and {limit}").into())
}
