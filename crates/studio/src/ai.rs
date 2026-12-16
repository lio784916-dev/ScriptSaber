use scriptsaber_authoring::{Swing, diagnostic_value, millimeters};
use scriptsaber_preview::{Bounds, Focus, HandSelection, PreviewCamera};
use std::collections::BTreeSet;

use scriptsaber_analysis::{Analysis, analyze, completion::CompletionKind};
use scriptsaber_lang::{
    GeometryChange, GeometryStep, PartialGeometry, SceneMesh, evaluate_geometry,
};
use scriptsaber_model::{FrameNotification, MAX_VERTICES};
use serde_json::{Value, json};

pub mod protocol;

use protocol::{Capture, Command, GetField, Stop};

pub struct CaptureOutput {
    pub rect: [f32; 4],
    pub size: Option<[u32; 2]>,
}

use super::{
    preview::{CaptureFraming, PreviewView, focus_points},
    *,
};

pub struct Controls {
    pub angle: f32,
    pub camera: PreviewCamera,
    pub hand: HandSelection,
    pub vr: bool,
    pub swing: Swing,
    pub default_bpm: f64,
}

impl Studio {
    pub fn run_ai(
        &mut self,
        command: Command<'_>,
        layout: &Layout,
        atlas: &Atlas,
        mut controls: Controls,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<(Controls, Option<CaptureOutput>)> {
        let mut capture = None;
        match command {
            Command::Get(fields) => publish(self.ai_fields(&fields, &controls))?,
            Command::Diagnostics => publish(self.ai_fields(
                &[GetField::File, GetField::Dirty, GetField::Diagnostics],
                &controls,
            ))?,
            Command::Bounds(target) => publish(self.bounds(&target)?)?,
            Command::New(_) | Command::Save(_) => {
                unreachable!("new and save require the workspace host")
            }
            Command::Write(source) => {
                let diagnostics = diagnostics(&analyze(source));
                let dirty = self.dirty();
                self.session.replace_with(source, true, |geometry| {
                    let mut reply = step_reply(geometry);
                    reply["ok"] = json!(true);
                    reply["diagnostics"] = json!(diagnostics);
                    if dirty {
                        reply["overwroteUnsavedDraft"] = json!(true);
                    }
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
                let stop = resolve_stop(stop, self.session.steps().operations(), |_| true)?;
                self.session.step_with(Some(stop), |geometry| {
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
                capture = Some(self.capture_ai(options, layout, atlas, &mut controls, publish)?)
            }
        }
        Ok((controls, capture))
    }

    fn ai_fields(&self, fields: &[GetField], controls: &Controls) -> Value {
        let (stop, count, stale) = self.session.selected_step();
        let framing = self.preview.view.framing();
        let camera = controls.camera;
        let meshes = std::cell::LazyCell::new(|| self.final_meshes().unwrap_or_default());
        let budget = std::cell::LazyCell::new(|| vertex_budget(&meshes));
        Value::Object(
            fields
                .iter()
                .map(|&field| {
                    let value = match field {
                        GetField::File => json!(self.file.text),
                        GetField::Dirty => json!(self.dirty()),
                        GetField::Diagnostics => json!(
                            self.source
                                .diagnostics
                                .iter()
                                .map(diagnostic_value)
                                .collect::<Vec<_>>()
                        ),
                        GetField::Stop => json!(stop),
                        GetField::StepCount => json!(count),
                        GetField::StepSource => json!({
                            "displayedRevision": self.session.displayed_revision(),
                            "currentRevision": self.session.revision(),
                            "stale": stale,
                        }),
                        GetField::Steps => Value::Array(
                            self.session
                                .steps()
                                .operations()
                                .iter()
                                .enumerate()
                                .map(|(index, step)| operation(index + 1, step))
                                .collect(),
                        ),
                        GetField::DisplayMode => {
                            json!(super::display_mode_key(self.display_mode()))
                        }
                        GetField::AngleDeg => json!(controls.angle),
                        GetField::PitchDeg => json!(camera.pitch),
                        GetField::Focus => json!(framing.map_or("all", |view| view.focus.name())),
                        GetField::Zoom => json!(camera.zoom),
                        GetField::Hand => json!(controls.hand.key()),
                        GetField::Swing => controls.swing.json(),
                        GetField::PreviewTime => json!(self.session.preview_time_s()),
                        GetField::Combo => json!(self.session.combo()),
                        GetField::Source => json!(self.session.current()),
                        GetField::Meshes => Value::Array(
                            meshes
                                .iter()
                                .map(|mesh| Value::Object(mesh_fields(mesh)))
                                .collect(),
                        ),
                        GetField::TotalVertices => json!(budget.0),
                        GetField::MaxVertices => json!(MAX_VERTICES),
                        GetField::VertexBudgetWarning => json!(budget.1),
                    };
                    (field.name().to_owned(), value)
                })
                .collect(),
        )
    }

    fn final_meshes(&self) -> Result<Vec<SceneMesh>> {
        let geometry = evaluate_geometry(self.session.current().as_bytes(), usize::MAX)?;
        if let Some(halt) = geometry.halt {
            return Err(halt.diagnostic.into());
        }
        Ok(geometry.scene.meshes)
    }

    fn bounds(&self, focus: &Focus) -> Result<Value> {
        let meshes = self.final_meshes()?;
        let mut aggregate = Bounds::default();
        let mut parts = Vec::new();
        for mesh in meshes.iter().filter(|mesh| focus.matches(&mesh.name)) {
            let mut part = Bounds::default();
            for point in &mesh.positions_m {
                part.include_point(point.map(f64::from));
            }
            if let Some(extents) = part.extents() {
                for point in extents {
                    aggregate.include_point(point);
                }
                let mut fields = mesh_fields(mesh);
                fields.extend(bounds_mm(extents));
                parts.push(Value::Object(fields));
            }
        }
        let mut reply = Value::Object(bounds_mm(
            aggregate.extents().ok_or_else(|| no_meshes(focus))?,
        ));
        reply["parts"] = json!(parts);
        let (total, warning) = vertex_budget(&meshes);
        reply["totalVertices"] = json!(total);
        reply["maxVertices"] = json!(MAX_VERTICES);
        reply["vertexBudgetWarning"] = json!(warning);
        Ok(reply)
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
        options: Capture<'_>,
        layout: &Layout,
        atlas: &Atlas,
        controls: &mut Controls,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<CaptureOutput> {
        let rect = options
            .size
            .map_or_else(|| layout.slot(SlotId::Preview), protocol::capture_rect);
        if !rect.has_area() {
            return Err("The preview is not visible at the current viewport size".into());
        }
        let steps = self.session.current_steps();
        let mode =
            options
                .mode
                .or((options.focus.is_some() || options.stop.is_none())
                    .then_some(DisplayMode::Preview));
        if options.isolate
            && options
                .focus
                .as_ref()
                .is_none_or(|focus| *focus == Focus::All)
            && options.stop.is_none()
        {
            return Err("isolate requires a specific focus or step target".into());
        }
        let stop = if let Some(stop) = options.stop {
            resolve_stop(stop, steps, |step| match options.mode {
                None => {
                    step.material.is_none()
                        && matches!(
                            step.change,
                            GeometryChange::Mesh { .. } | GeometryChange::Section { .. }
                        )
                }
                Some(DisplayMode::Material) => step.material.is_some(),
                _ => true,
            })?
        } else {
            match mode.expect("mode defaults to 3D without a step") {
                DisplayMode::Preview => steps.len(),
                mode => steps
                    .iter()
                    .rposition(|step| {
                        super::has_mode_data(
                            mode,
                            Some(step),
                            matches!(step.change, GeometryChange::Section { .. }),
                        )
                    })
                    .map(|index| index + 1)
                    .ok_or_else(|| no_mode_data(mode))?,
            }
        };
        let angle = options.angle.unwrap_or_default();
        let camera = PreviewCamera::clamped(
            options.pitch.unwrap_or_default(),
            options.zoom.unwrap_or(1.0),
            controls.vr,
        );
        let hand = options.hand.unwrap_or(controls.hand);
        let mut focus = options.focus.unwrap_or_default();
        let (mut swing, seconds) = options.swing.unwrap_or((Swing::Stopped, 0.0));
        let time = self.advanced_time(seconds)?;
        swing.advance(seconds);
        let diagnostics = self
            .source
            .diagnostics
            .iter()
            .map(diagnostic_value)
            .collect::<Vec<_>>();
        let mut preview_mode = DisplayMode::Preview;
        self.session.step_current_with(stop, |geometry| {
            let step = selected(geometry);
            let section = geometry.scene.section.is_some();
            preview_mode = mode.unwrap_or_else(|| super::mode_for_operation(step));
            if !super::has_mode_data(preview_mode, step, section) {
                return Err(no_mode_data(preview_mode).into());
            }
            if options.isolate {
                if preview_mode != DisplayMode::Preview {
                    return Err("isolate requires 3D preview mode".into());
                }
                if focus == Focus::All {
                    let target = step.ok_or("isolate requires a specific focus or step target")?;
                    focus = Focus::Part(target.target.to_string());
                }
            }
            if preview_mode == DisplayMode::Preview
                && focus != Focus::All
                && !geometry
                    .scene
                    .meshes
                    .iter()
                    .any(|mesh| focus_points(&focus, mesh).next().is_some())
            {
                return Err(no_meshes(&focus).into());
            }
            let mut reply = step_reply(geometry);
            reply["displayMode"] = json!(super::display_mode_key(preview_mode));
            reply["capturePreviewRect"] = json!(rect.0);
            if let Some(size) = options.size {
                reply["captureSize"] = json!(size);
            }
            reply["isolated"] = json!(options.isolate);
            reply["angleDeg"] = json!(angle);
            reply["pitchDeg"] = json!(camera.pitch);
            reply["zoom"] = json!(camera.zoom);
            reply["hand"] = json!(hand.key());
            reply["focus"] = json!(focus.name());
            reply["swing"] = swing.json();
            reply["previewTime"] = json!(time);
            reply["highlight"] = json!(options.highlight);
            reply["diagnostics"] = json!(diagnostics);
            publish(reply)
        })?;
        self.step_changed(layout, atlas);
        self.preview.view = PreviewView::Capture(
            preview_mode,
            CaptureFraming {
                focus,
                isolated: options.isolate,
            },
        );
        self.preview.highlight = options.highlight;
        self.session.advance_preview(seconds, swing);
        controls.swing = swing;
        controls.angle = angle;
        controls.camera = camera;
        controls.hand = hand;
        Ok(CaptureOutput {
            rect: rect.0,
            size: options.size,
        })
    }
}

fn resolve_stop(
    stop: Stop<'_>,
    steps: &[GeometryStep],
    preferred: impl Fn(&GeometryStep) -> bool,
) -> Result<usize> {
    match stop {
        Stop::Index(index) => Ok(index),
        Stop::Last => Ok(steps.len()),
        Stop::Target(target) => steps
            .iter()
            .rposition(|step| step.target.as_ref() == target && preferred(step))
            .or_else(|| {
                steps
                    .iter()
                    .rposition(|step| step.target.as_ref() == target)
            })
            .map(|index| index + 1)
            .ok_or_else(|| {
                let targets = steps
                    .iter()
                    .map(|step| step.target.as_ref())
                    .collect::<BTreeSet<_>>();
                let names = targets.into_iter().collect::<Vec<_>>().join(", ");
                let available = if names.is_empty() { "(none)" } else { &names };
                format!("Unknown step target {target:?}. Available targets: {available}").into()
            }),
    }
}

fn no_meshes(focus: &Focus) -> String {
    if matches!(focus, Focus::Z { .. }) {
        return format!("No live mesh geometry intersects {}", focus.name());
    }
    format!("No live meshes match {:?}", focus.name())
}

fn vertex_budget(meshes: &[SceneMesh]) -> (usize, bool) {
    let total = meshes.iter().map(|mesh| mesh.positions_m.len()).sum();
    (total, total >= MAX_VERTICES * 4 / 5)
}

fn mesh_fields(mesh: &SceneMesh) -> serde_json::Map<String, Value> {
    let mut fields = serde_json::Map::from_iter([
        ("name".into(), json!(mesh.name)),
        ("vertices".into(), json!(mesh.positions_m.len())),
    ]);
    if !mesh.sources.is_empty() {
        fields.insert(
            "sources".into(),
            Value::Array(
                mesh.sources
                    .iter()
                    .map(|source| json!({"name": source.name, "vertices": source.vertices}))
                    .collect(),
            ),
        );
    }
    fields
}

fn bounds_mm(bounds: [[f64; 3]; 2]) -> serde_json::Map<String, Value> {
    let ([min, max], size) = millimeters(bounds.map(|point| point.map(|meters| meters as f32)));
    serde_json::Map::from_iter([
        ("minMm".into(), json!(min)),
        ("maxMm".into(), json!(max)),
        ("sizeMm".into(), json!(size)),
    ])
}

fn no_mode_data(mode: DisplayMode) -> String {
    format!(
        "No {} data at the requested capture step",
        super::display_mode_key(mode)
    )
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
        "displayMode": super::display_mode_key(super::mode_for_operation(selected(geometry))),
    })
}

fn operation(index: usize, step: &GeometryStep) -> Value {
    let kind = match step.change {
        GeometryChange::Section { .. } => "section",
        GeometryChange::Mesh { .. } => "mesh",
        GeometryChange::Delete => "delete",
        GeometryChange::Trail { .. } => "trail",
        GeometryChange::Particle => "particle",
        GeometryChange::ParticleDeleted => "particle-delete",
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
