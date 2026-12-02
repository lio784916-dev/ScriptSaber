use serde_json::{Value, json};

use crate::{Camera, Result, SaberSide, Swing, ViewSettings};

use super::Session;

impl Session {
    pub(super) fn camera_command(&mut self, args: &str) -> Result<Value> {
        let fields: Vec<_> = args.split_whitespace().collect();
        let mut view = self.view;
        match fields.as_slice() {
            [] | ["get"] => return Ok(view.camera.json()),
            ["reset"] => view.camera = Camera::default(),
            ["set", yaw, pitch, roll, distance, target @ ..] if matches!(target.len(), 0 | 3) => {
                view.camera.yaw_deg = number(yaw, "yaw in degrees")?;
                view.camera.pitch_deg = number(pitch, "pitch in degrees")?;
                view.camera.roll_deg = number(roll, "roll in degrees")?;
                view.camera.distance_m = number(distance, "distance in meters")?;
                if let [x, y, z] = target {
                    view.camera.target_m = components([x, y, z], "camera target in meters")?;
                }
            }
            _ => {
                return Err(
                    "camera accepts get, reset, or set YAW PITCH ROLL DISTANCE_M [X_M Y_M Z_M]"
                        .into(),
                );
            }
        }
        self.set_view_settings(view)?;
        Ok(view.camera.json())
    }

    pub(super) fn pose_command(&mut self, args: &str) -> Result<Value> {
        let fields: Vec<_> = args.split_whitespace().collect();
        let (side, fields) = saber_args(&fields)?;
        let mut view = self.view;
        let saber = view.saber_mut(side);
        match fields {
            [] | ["get"] => return Ok(saber.json()),
            ["reset"] => {
                let speed_mps = saber.speed_mps;
                *saber = *ViewSettings::default().saber(side);
                saber.speed_mps = speed_mps;
            }
            ["set", visible, x, y, z, rx, ry, rz] => {
                saber.visible = visible
                    .parse()
                    .map_err(|_| "saber visibility must be true or false")?;
                saber.position_m = components([x, y, z], "saber position in meters")?;
                saber.rotation_deg = components([rx, ry, rz], "saber rotation in degrees")?;
            }
            _ => {
                return Err(
                    "pose accepts get, reset, or set VISIBLE X_M Y_M Z_M RX_DEG RY_DEG RZ_DEG"
                        .into(),
                );
            }
        }
        self.set_view_settings(view)?;
        Ok(view.saber(side).json())
    }

    pub(super) fn speed_command(&mut self, args: &str) -> Result<Value> {
        let fields: Vec<_> = args.split_whitespace().collect();
        let (side, fields) = saber_args(&fields)?;
        let mut view = self.view;
        let speed = match fields {
            [] | ["get"] => view.saber(side).speed_mps,
            ["reset"] => ViewSettings::default().saber(side).speed_mps,
            [value] => number(value, "saber speed in m/s")?,
            _ => return Err("speed accepts get, reset, or a speed in m/s".into()),
        };
        view.saber_mut(side).speed_mps = speed;
        self.set_view_settings(view)?;
        Ok(json!({"side": side.as_str(), "speedMps": speed}))
    }

    pub(super) fn frame_command(&mut self, args: &str) -> Result<Value> {
        let mut view = self.view;
        view.frame_enabled = match args.trim() {
            "" | "get" => view.frame_enabled,
            "on" => true,
            "off" | "reset" => false,
            _ => return Err("frame accepts get, on, off, or reset".into()),
        };
        self.set_view_settings(view)?;
        Ok(json!({"enabled": view.frame_enabled}))
    }

    pub(super) fn swing_command(&mut self, args: &str) -> Result<Value> {
        let fields: Vec<_> = args.split_whitespace().collect();
        let mut view = self.view;
        match fields.as_slice() {
            [] | ["get"] => return Ok(view.swing.json()),
            ["on"] => view.swing.enabled = true,
            ["off"] => view.swing.enabled = false,
            ["reset"] => view.swing = Swing::default(),
            ["ebpm", value] => view.swing.ebpm = number(value, "swing eBPM")?,
            ["time", value] => view.swing.time_s = number(value, "swing time in seconds")?,
            _ => {
                return Err("swing accepts get, on, off, reset, ebpm BPM, or time SECONDS".into());
            }
        }
        self.set_view_settings(view)?;
        Ok(view.swing.json())
    }

    pub(super) fn motion_command(&self, args: &str) -> Result<Value> {
        let time_s: f64 = args
            .trim()
            .parse()
            .map_err(|_| "motion requires a time in seconds")?;
        if !time_s.is_finite() {
            return Err("motion time must be finite seconds".into());
        }
        Ok(self.motion(time_s))
    }
}

fn saber_args<'a, 'b>(fields: &'a [&'b str]) -> Result<(SaberSide, &'a [&'b str])> {
    match fields {
        ["left", rest @ ..] => Ok((SaberSide::Left, rest)),
        ["right", rest @ ..] => Ok((SaberSide::Right, rest)),
        _ => Err("expected left or right as the first argument".into()),
    }
}

fn components([x, y, z]: [&str; 3], name: &str) -> Result<[f64; 3]> {
    Ok([number(x, name)?, number(y, name)?, number(z, name)?])
}

fn number<T: std::str::FromStr>(field: &str, name: &str) -> Result<T> {
    field
        .parse()
        .map_err(|_| format!("{name} requires a number").into())
}
