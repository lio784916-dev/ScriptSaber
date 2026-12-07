use serde_json::{Value, json};

use crate::authoring::{Result, SaberSide, TempoChange, ViewSettings};

use super::Session;

impl Session {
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
            [] | ["get"] => {
                return Ok(json!({"side": side.as_str(), "speedMps": view.saber(side).speed_mps}));
            }
            ["reset"] => ViewSettings::default().saber(side).speed_mps,
            [value] => number(value, "saber speed in m/s")?,
            _ => return Err("speed accepts get, reset, or a speed in m/s".into()),
        };
        view.saber_mut(side).speed_mps = speed;
        self.set_view_settings(view)?;
        Ok(json!({"side": side.as_str(), "speedMps": speed}))
    }

    pub(super) fn tempo_command(&mut self, args: &str) -> Result<Value> {
        let fields: Vec<_> = args.split_whitespace().collect();
        let swing = &mut self.view.swing;
        match fields.as_slice() {
            [] | ["get"] => {}
            ["slower"] => swing.change_tempo(TempoChange::Slower),
            ["faster"] => swing.change_tempo(TempoChange::Faster),
            ["bpm", value] => swing.set_tempo(number(value, "swing BPM")?)?,
            _ => return Err("tempo accepts get, slower, faster, or bpm BPM".into()),
        }
        Ok(swing.json())
    }

    pub(super) fn sample_preview_command(&self, args: &str) -> Result<Value> {
        let time_s: f64 = args
            .trim()
            .parse()
            .map_err(|_| "sample-preview requires a time in seconds")?;
        if !time_s.is_finite() {
            return Err("sample-preview time must be finite seconds".into());
        }
        Ok(self.sample_preview(time_s))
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
