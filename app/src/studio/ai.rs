use scriptsaber_core::{
    GeometryChange, GeometryStep, PartialGeometry,
    analysis::{Analysis, analyze, completion::CompletionKind},
};
use serde_json::{Value, json};

use crate::{
    FrameNotification,
    ai::{self, Capture, Command, Origin},
    authoring::{Swing, diagnostic_value},
};

use super::*;

impl App {
    pub(crate) fn run_ai(
        &mut self,
        input: &str,
        origin: Origin<'_>,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<()> {
        let agent = matches!(origin, Origin::Agent(_));
        let command = ai::parse(input, origin)?;
        if self.host.uses_world_preview() {
            return Err("AI commands require the desktop or web workspace".into());
        }
        let name = command.name();
        let capture = matches!(command, Command::Capture(_));
        let changes_preview = !matches!(command, Command::Get | Command::Complete(..));
        let page = if capture && !self.page.uses_studio() {
            Page::Ai
        } else {
            self.page
        };
        let layout = self.layout_for_page(Pane::Main, page);
        let mut controls = Controls {
            angle: self.axial_drag.angle() as f32,
            swing: self.swing,
            default_bpm: self.settings.swing_bpm,
        };
        let mut new_studio = if self.studio.is_none() {
            Some(self.current_studio()?)
        } else {
            None
        };
        let studio = self.studio.as_mut().or(new_studio.as_mut()).unwrap();
        if changes_preview && (studio.is_saving() || studio.drag.is_some()) {
            return Err(
                "Finish the active source edit or save before running an AI command".into(),
            );
        }
        let mut detail = String::new();
        studio.run_ai(command, &layout, &self.atlas, &mut controls, |reply| {
            if agent {
                detail = if capture {
                    "preview".to_owned()
                } else if let Some(diagnostics) = reply["diagnostics"].as_array() {
                    format!("{} diagnostics", diagnostics.len())
                } else {
                    "ok".to_owned()
                };
            }
            publish(reply)
        })?;

        if let Some(studio) = new_studio {
            self.attach_studio(studio);
        }
        self.set_page(page);
        if controls.angle != self.axial_drag.angle() as f32 {
            self.axial_drag.set_angle(controls.angle);
        }
        self.swing = controls.swing;
        if changes_preview && self.active_source().is_some() {
            self.step_source_preview();
        }
        if agent {
            self.ai.record(name, &detail);
        }
        self.ui_dirty = true;
        Ok(())
    }
}

struct Controls {
    angle: f32,
    swing: Swing,
    default_bpm: f64,
}

impl Studio {
    fn run_ai(
        &mut self,
        command: Command<'_>,
        layout: &ResolvedLayout,
        atlas: &Atlas,
        controls: &mut Controls,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<()> {
        let (stop, count, _) = self.session.selected_step();
        match command {
            Command::Get => {
                let steps: Vec<_> = self
                    .session
                    .steps()
                    .steps
                    .iter()
                    .enumerate()
                    .map(|(index, step)| operation(index + 1, step))
                    .collect();
                publish(json!({
                    "file": self.file.text,
                    "dirty": self.dirty(),
                    "diagnostics": diagnostics(&analyze(self.session.current())),
                    "stop": stop,
                    "steps": steps,
                    "displayMode": self.display_mode().key(),
                    "angleDeg": controls.angle,
                    "swing": controls.swing.json(),
                    "previewTime": self.session.preview_time_s(),
                    "combo": self.session.combo(),
                    "source": self.session.current(),
                }))?;
            }
            Command::Write(source) => {
                let diagnostics = diagnostics(&analyze(source));
                self.session.replace_with(source, true, |geometry| {
                    let mut reply = step_reply(geometry);
                    reply["ok"] = json!(true);
                    reply["diagnostics"] = json!(diagnostics);
                    publish(reply)
                })?;
                self.source.anchor = None;
                self.source.composing.clear();
                self.source_changed(layout, atlas);
                self.update_analysis(false);
            }
            Command::Complete(line, column) => {
                let offset = self.session.byte_at(line, column)?;
                let completion = analyze(self.session.current()).complete(offset);
                let candidates: Vec<_> = completion
                    .candidates
                    .iter()
                    .map(|candidate| {
                        let kind = match candidate.kind {
                            CompletionKind::Operation => "operation",
                            CompletionKind::Binding => "binding",
                            CompletionKind::Parameter => "parameter",
                            CompletionKind::Value => "value",
                            CompletionKind::Unit => "unit",
                        };
                        json!({"label": candidate.label, "kind": kind})
                    })
                    .collect();
                let signature = completion.signature.map(|signature| {
                    let parameters: Vec<_> = signature.parameters.iter().map(|p| p.name).collect();
                    json!({
                        "operation": signature.operation,
                        "parameters": parameters,
                        "activeParameter": signature.active_parameter,
                    })
                });
                publish(json!({"candidates": candidates, "signature": signature}))?;
            }
            Command::Step(stop) => {
                self.session
                    .step_with(Some(stop.resolve(count)), |geometry| {
                        let mut reply = step_reply(geometry);
                        reply["operation"] = json!(
                            selected(geometry).map(|step| operation(geometry.displayed_stop, step))
                        );
                        publish(reply)
                    })?;
                self.step_changed(layout, atlas);
            }
            Command::Rotate(angle) => {
                publish(json!({"angleDeg": angle}))?;
                controls.angle = angle;
                self.refresh_preview = true;
            }
            Command::Swing {
                playing,
                bpm,
                seconds,
            } => {
                let mut swing = if playing {
                    Swing::upright(bpm.unwrap_or(controls.default_bpm))
                } else {
                    Swing::Stopped
                };
                let time = self.advanced_time(seconds)?;
                swing.advance(seconds);
                publish(json!({"swing": swing.json(), "previewTime": time}))?;
                self.session.advance_preview(seconds, swing);
                controls.swing = swing;
                self.refresh_preview = true;
            }
            Command::Event(kind, hand) => {
                let notification = hand.map_or(FrameNotification::FullCombo, |hand| {
                    FrameNotification::Cut { kind, hand }
                });
                let hand = hand.map(|hand| match hand {
                    FrameHand::Left => "left",
                    FrameHand::Right => "right",
                });
                let time = self.session.preview_time_s();
                self.session.shoot_with(notification, || {
                    publish(json!({"event": kind.name(), "hand": hand, "previewTime": time}))
                })?;
                self.refresh_preview = true;
            }
            Command::Combo(combo) => {
                self.session
                    .shoot_with(FrameNotification::Combo(combo), || {
                        publish(json!({"combo": combo}))
                    })?;
                self.refresh_preview = true;
            }
            Command::Capture(options) => {
                self.capture_ai(options, layout, atlas, controls, publish)?
            }
        }
        Ok(())
    }

    fn advanced_time(&self, seconds: f64) -> Result<f64> {
        let time = self.session.preview_time_s() + seconds;
        if !time.is_finite() {
            return Err("The resulting preview time must be finite".into());
        }
        Ok(time)
    }

    fn capture_ai(
        &mut self,
        options: Capture,
        layout: &ResolvedLayout,
        atlas: &Atlas,
        controls: &mut Controls,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<()> {
        let rect = layout.slot(SlotId::Preview);
        if !rect.has_area() {
            return Err("The preview is not visible at the current viewport size".into());
        }
        let angle = options.angle.unwrap_or(controls.angle);
        let diagnostics = diagnostics(&analyze(self.session.current()));
        let (stop, count, _) = self.session.selected_step();
        if let Some((_, seconds)) = options.swing {
            self.advanced_time(seconds)?;
        }
        let reply = |mut view: Value| {
            view["capturePreviewRect"] = json!(rect.0);
            view["angleDeg"] = json!(angle);
            view["diagnostics"] = json!(diagnostics);
            publish(view)
        };
        if let Some(stop) = options.stop {
            self.session
                .step_with(Some(stop.resolve(count)), |geometry| {
                    reply(step_reply(geometry))
                })?;
            self.step_changed(layout, atlas);
        } else {
            reply(json!({"stop": stop, "steps": count, "displayMode": self.display_mode().key()}))?;
        }
        if let Some((mut swing, seconds)) = options.swing {
            swing.advance(seconds);
            self.session.advance_preview(seconds, swing);
            controls.swing = swing;
        }
        controls.angle = angle;
        self.refresh_preview = true;
        Ok(())
    }
}

fn diagnostics(analysis: &Analysis<'_>) -> Vec<Value> {
    analysis
        .diagnostics()
        .iter()
        .map(diagnostic_value)
        .collect()
}

fn selected(geometry: &PartialGeometry) -> Option<&GeometryStep> {
    geometry.steps.get(geometry.displayed_stop.checked_sub(1)?)
}

fn step_reply(geometry: &PartialGeometry) -> Value {
    json!({
        "stop": geometry.displayed_stop,
        "steps": geometry.steps.len(),
        "displayMode": DisplayMode::for_operation(selected(geometry), geometry.scene.section.is_some()).key(),
    })
}

fn operation(index: usize, step: &GeometryStep) -> Value {
    let kind = match step.change {
        GeometryChange::Section { .. } => "section",
        GeometryChange::Mesh { .. } => "mesh",
        GeometryChange::Delete => "delete",
        GeometryChange::Trail { .. } => "trail",
        GeometryChange::TrailDeleted => "trail-delete",
        GeometryChange::Texture(_) => "texture",
        GeometryChange::Material => "material",
    };
    json!({
        "index": index,
        "line": step.line,
        "kind": kind,
        "name": step.operation,
        "target": step.target.as_ref(),
    })
}
