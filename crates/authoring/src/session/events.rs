use scriptsaber_frame::{FrameHistory, FrameProgramExt, SongEventHistory};
use scriptsaber_model::{
    FrameEvaluationError, FrameEvent, FrameHand, FrameNotification, FrameProgram,
};
use serde_json::{Value, json};

use crate::Result;

use super::Session;

const MAX_EVENTS: usize = 20_000;

#[derive(Default)]
pub(super) struct EventTimeline {
    samples: Vec<Sample>,
}

struct Sample {
    time: f64,
    notification: FrameNotification,
}

impl EventTimeline {
    pub(super) fn parse(json: &str) -> Result<Self> {
        let entries: Vec<Value> = serde_json::from_str(json)?;
        if entries.len() > MAX_EVENTS {
            return Err(format!("events accepts up to {MAX_EVENTS} rows").into());
        }
        let mut samples = Vec::with_capacity(entries.len());
        let mut history = SongEventHistory::default();
        let mut previous = 0.0;
        for (index, value) in entries.iter().enumerate() {
            let error = || format!("invalid event row {}", index + 1);
            let row = value.as_object().ok_or_else(error)?;
            let time = row
                .get("timeS")
                .and_then(Value::as_f64)
                .filter(|time| time.is_finite() && *time >= previous)
                .ok_or_else(error)?;
            let kind = row.get("kind").and_then(Value::as_str).ok_or_else(error)?;
            let notification = if kind == "combo" {
                if row.len() != 3 {
                    return Err(error().into());
                }
                let count = row
                    .get("count")
                    .and_then(Value::as_u64)
                    .and_then(|count| u32::try_from(count).ok())
                    .ok_or_else(error)?;
                FrameNotification::Combo(count)
            } else {
                let kind = FrameEvent::from_name(kind).ok_or_else(error)?;
                let hand = match row.get("hand") {
                    None if row.len() == 2 => None,
                    Some(Value::String(hand)) if row.len() == 3 => Some(match hand.as_str() {
                        "left" => FrameHand::Left,
                        "right" => FrameHand::Right,
                        _ => return Err(error().into()),
                    }),
                    _ => return Err(error().into()),
                };
                match (kind, hand) {
                    (FrameEvent::FullCombo, None) => FrameNotification::FullCombo,
                    (_, Some(hand)) => FrameNotification::Cut { kind, hand },
                    _ => return Err(error().into()),
                }
            };
            if !history.notify(time, notification, SongEventHistory::ALL_EVENTS) {
                return Err(error().into());
            }
            samples.push(Sample { time, notification });
            previous = time;
        }
        Ok(Self { samples })
    }

    pub(super) fn json(&self) -> Value {
        Value::Array(
            self.samples
                .iter()
                .map(|sample| {
                    let time = sample.time;
                    match sample.notification {
                        FrameNotification::Combo(count) => {
                            json!({"timeS": time, "kind": "combo", "count": count})
                        }
                        FrameNotification::Cut { kind, hand } => {
                            let hand = match hand {
                                FrameHand::Left => "left",
                                FrameHand::Right => "right",
                            };
                            json!({"timeS": time, "kind": kind.name(), "hand": hand})
                        }
                        FrameNotification::FullCombo => {
                            json!({"timeS": time, "kind": FrameEvent::FullCombo.name()})
                        }
                    }
                })
                .collect(),
        )
    }

    pub(super) fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    fn through(&self, time: f64) -> usize {
        self.samples.partition_point(|sample| sample.time <= time)
    }

    fn notifications(
        &self,
        time: f64,
    ) -> impl DoubleEndedIterator<Item = (f64, FrameNotification)> {
        self.samples[..self.through(time)]
            .iter()
            .map(|s| (s.time, s.notification))
    }

    pub(super) fn frame_history<'a>(
        &self,
        program: &'a FrameProgram,
        time: f64,
    ) -> std::result::Result<FrameHistory<'a>, FrameEvaluationError> {
        let mut history = program.history()?;
        for (time, event) in self.notifications(time) {
            history.notify(time, event)?;
        }
        Ok(history)
    }
}

impl Session {
    pub fn preview_events(&self) -> impl DoubleEndedIterator<Item = (f64, FrameNotification)> {
        self.events.notifications(self.preview_time_s)
    }

    pub fn shoot(&mut self, notification: FrameNotification) -> Result<()> {
        self.shoot_with(notification, || Ok(()))
    }

    pub fn shoot_with(
        &mut self,
        notification: FrameNotification,
        publish: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        if self.events.samples.len() == MAX_EVENTS {
            return Err("the Studio event timeline is full".into());
        }
        let time = self.preview_time_s;
        if !SongEventHistory::default().notify(time, notification, SongEventHistory::ALL_EVENTS) {
            return Err("invalid trial notification".into());
        }
        let index = self.events.through(time);
        publish()?;
        self.events
            .samples
            .insert(index, Sample { time, notification });
        Ok(())
    }

    pub fn combo(&self) -> u32 {
        self.events.samples[..self.events.through(self.preview_time_s)]
            .iter()
            .rev()
            .find_map(|sample| match sample.notification {
                FrameNotification::Combo(value) => Some(value),
                _ => None,
            })
            .unwrap_or(0)
    }

    pub fn clear_events(&mut self) {
        self.events = EventTimeline::default();
    }

    pub fn events(&self) -> Value {
        self.events.json()
    }

    /// Replace the timeline only after every notification is validated.
    pub fn replace_events(&mut self, json: &str) -> Result<()> {
        self.events = EventTimeline::parse(json)?;
        Ok(())
    }
}
