use serde_json::{Value, json};

use crate::Result;

const POSITION_LIMIT_M: f64 = 1_000_000.0;
const MIN_CAMERA_DISTANCE_M: f64 = 0.01;
const ROTATION_LIMIT_DEG: f64 = 360.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target_m: [f64; 3],
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub roll_deg: f64,
    pub distance_m: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target_m: [0.0, 0.0, 0.30],
            yaw_deg: 18.434_948_822_922_01,
            pitch_deg: 26.565_051_177_077_99,
            roll_deg: 0.0,
            distance_m: 1.0,
        }
    }
}

impl Camera {
    pub fn json(self) -> Value {
        json!({
            "targetM": self.target_m,
            "yawDeg": self.yaw_deg,
            "pitchDeg": self.pitch_deg,
            "rollDeg": self.roll_deg,
            "distanceM": self.distance_m,
        })
    }

    fn validate(self) -> Result<()> {
        validate_components("camera target in meters", self.target_m, POSITION_LIMIT_M)?;
        validate_components(
            "camera yaw, pitch, and roll in degrees",
            [self.yaw_deg, self.pitch_deg, self.roll_deg],
            ROTATION_LIMIT_DEG,
        )?;
        if !(MIN_CAMERA_DISTANCE_M..=POSITION_LIMIT_M).contains(&self.distance_m) {
            return Err(format!(
                "camera distance must be between {MIN_CAMERA_DISTANCE_M} and {POSITION_LIMIT_M} meters"
            )
            .into());
        }
        Ok(())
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewSettings {
    pub camera: Camera,
    pub left: SaberView,
    pub right: SaberView,
    pub frame_enabled: bool,
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            left: SaberView::default_for(SaberSide::Left),
            right: SaberView::default_for(SaberSide::Right),
            frame_enabled: false,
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
            "camera": self.camera.json(),
            "left": self.left.json(),
            "right": self.right.json(),
            "frameEnabled": self.frame_enabled,
        })
    }

    pub(crate) fn validate(self) -> Result<()> {
        self.camera.validate()?;
        self.left.validate(SaberSide::Left)?;
        self.right.validate(SaberSide::Right)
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
