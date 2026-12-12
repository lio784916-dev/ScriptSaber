use std::{ops::Range, sync::Arc};

use scriptsaber_core::{
    GeometryChange, GeometryHalt, GeometryStep, PartialGeometry, SceneMesh, evaluate_geometry,
};
use scriptsaber_geometry::mirror_x;
use serde_json::{Value as Json, json};

use crate::authoring::{Result, editing::Replacement, geometry};

use super::cursor_position;

#[derive(Clone)]
pub(super) struct Evaluation {
    pub(super) text: Arc<str>,
    pub(super) revision: u64,
    pub(super) geometry: Arc<PartialGeometry>,
    pub(super) left_meshes: Arc<[SceneMesh]>,
}

impl Evaluation {
    pub(super) fn new(text: Arc<str>, revision: u64, stop: usize) -> Self {
        let geometry =
            evaluate_geometry(text.as_bytes(), stop).expect("session sources are valid UTF-8");
        let mut left_meshes = geometry.scene.meshes.clone();
        for mesh in &mut left_meshes {
            mirror_x(&mut mesh.positions_m, &mut mesh.normals, &mut mesh.indices);
        }
        Self {
            text,
            revision,
            geometry: Arc::new(geometry),
            left_meshes: left_meshes.into(),
        }
    }

    pub(super) fn at(&self, stop: usize) -> Self {
        if self.stop() == stop.min(self.geometry.steps.len()) {
            self.clone()
        } else {
            Self::new(self.text.clone(), self.revision, stop)
        }
    }

    pub(super) fn stop(&self) -> usize {
        self.geometry.displayed_stop
    }
}

#[derive(Clone)]
pub(super) struct Preview {
    pub(super) current: Evaluation,
    pub(super) displayed: Evaluation,
    pub(super) request: StopRequest,
}

#[derive(Clone)]
pub(super) enum StopRequest {
    Zero(Option<StopReset>),
    Operation(Anchor),
}

#[derive(Clone, Copy)]
pub(super) enum StopReset {
    Missing,
    Ambiguous,
}

impl StopReset {
    pub(super) fn reason(self) -> &'static str {
        match self {
            Self::Missing => "missing-operation",
            Self::Ambiguous => "ambiguous-operation",
        }
    }
}

#[derive(Clone)]
pub(super) struct Anchor {
    pub(super) origin: Origin,
    pub(super) name_span: Range<usize>,
    pub(super) call_span: Range<usize>,
}

#[derive(Clone)]
pub(super) struct Origin {
    pub(super) text: Arc<str>,
    pub(super) revision: u64,
    pub(super) stop: usize,
    pub(super) name_span: Range<usize>,
    pub(super) call_span: Range<usize>,
    pub(super) operation: String,
    pub(super) target: Arc<str>,
    surface_only: bool,
}

impl Anchor {
    pub(super) fn new(evaluation: &Evaluation, stop: usize) -> Self {
        let step = &evaluation.geometry.steps[stop - 1];
        let name_span = step.name_span.clone();
        let call_span = step.call_span.clone();
        Self {
            origin: Origin {
                text: evaluation.text.clone(),
                revision: evaluation.revision,
                stop,
                name_span: name_span.clone(),
                call_span: call_span.clone(),
                operation: step.operation.clone(),
                target: step.target.clone(),
                surface_only: surface_only(step),
            },
            name_span,
            call_span,
        }
    }

    fn map(&self, text: &str, changes: Changes<'_>) -> Self {
        let (name_span, call_span) = if text == &*self.origin.text {
            (self.origin.name_span.clone(), self.origin.call_span.clone())
        } else {
            (changes.span(&self.name_span), changes.span(&self.call_span))
        };
        // Reinserting a deleted name can move the call's start past the name.
        let call_span = call_span.start.min(name_span.start)..call_span.end.max(name_span.end);
        Self {
            origin: self.origin.clone(),
            name_span,
            call_span,
        }
    }

    pub(super) fn resolve(&self, evaluation: &Evaluation) -> Resolution {
        let mut matches = evaluation
            .geometry
            .steps
            .iter()
            .enumerate()
            .filter(|(_, step)| self.matches(step));
        let matched = matches.next().map(|(index, _)| index + 1);
        if matches.next().is_some() {
            return Resolution::Reset(StopReset::Ambiguous);
        }
        if let Some(halt) = &evaluation.geometry.halt {
            // A failure inside the selected call can start at a nested operation,
            // and one before it prevents observation of the rest of the source.
            let reached = halt_position(halt).start;
            let needs_more = match matched {
                Some(_) => reached < self.name_span.end,
                None => {
                    reached < self.call_span.end
                        || (reached == self.call_span.end
                            && halt
                                .operation
                                .as_ref()
                                .is_none_or(|call| call.name_span.is_empty()))
                }
            };
            if needs_more {
                return Resolution::Pending;
            }
        }
        match matched {
            Some(stop) => Resolution::Found(stop),
            None => Resolution::Reset(StopReset::Missing),
        }
    }

    pub(super) fn reached_while_pending(&self, evaluation: &Evaluation) -> usize {
        let steps = &evaluation.geometry.steps;
        if self.origin.surface_only {
            steps.len()
        } else {
            // A surface-only prefix cannot replace the shape the user was inspecting.
            steps
                .iter()
                .rposition(|step| !surface_only(step))
                .map_or(0, |index| index + 1)
        }
    }

    fn matches(&self, step: &GeometryStep) -> bool {
        if step.operation != self.origin.operation {
            return false;
        }
        if step.target == self.origin.target {
            return intersects(&step.call_span, &self.call_span)
                && (self.name_span.is_empty() || intersects(&step.name_span, &self.name_span));
        }
        // Exact boundaries identify the same call after its binding is renamed.
        step.name_span == self.name_span && step.call_span == self.call_span
    }
}

fn surface_only(step: &GeometryStep) -> bool {
    matches!(
        step.change,
        GeometryChange::Texture(_) | GeometryChange::Material
    )
}

pub(super) enum Resolution {
    Found(usize),
    Pending,
    Reset(StopReset),
}

impl Preview {
    pub(super) fn new(text: Arc<str>, revision: u64) -> Self {
        let current = Evaluation::new(text, revision, 0);
        Self {
            displayed: current.clone(),
            current,
            request: StopRequest::Zero(None),
        }
    }

    pub(super) fn changed(
        &self,
        text: Arc<str>,
        revision: u64,
        changes: Changes<'_>,
        last_displayed: &Evaluation,
    ) -> Self {
        let current = Evaluation::new(text, revision, self.requested_stop());
        let (current, request) = match &self.request {
            StopRequest::Zero(reset) => (current, StopRequest::Zero(*reset)),
            StopRequest::Operation(anchor) => {
                let mapped = anchor.map(&current.text, changes);
                match mapped.resolve(&current) {
                    Resolution::Found(stop) => {
                        let anchor = Anchor::new(&current, stop);
                        (current.at(stop), StopRequest::Operation(anchor))
                    }
                    Resolution::Pending => {
                        let stop = mapped.reached_while_pending(&current);
                        (current.at(stop), StopRequest::Operation(mapped))
                    }
                    Resolution::Reset(reason) => (current.at(0), StopRequest::Zero(Some(reason))),
                }
            }
        };
        let displayed = if current.stop() == 0 && matches!(request, StopRequest::Operation(_)) {
            last_displayed.clone()
        } else {
            current.clone()
        };
        Self {
            current,
            displayed,
            request,
        }
    }

    pub(super) fn navigate(&self, requested: Option<usize>) -> Result<Self> {
        let total = self.displayed.geometry.steps.len();
        let stop = requested.unwrap_or_else(|| self.displayed.stop() + 1);
        if stop > total {
            if let Some(halt) = &self.displayed.geometry.halt {
                let (line, column) = cursor_position(&self.displayed.text, halt.span.start);
                return Err(format!(
                    "evaluation stopped after geometry stop {total} on line {line}, column {column}: {}",
                    halt.diagnostic.message
                ).into());
            }
            return Err(match requested {
                Some(_) => format!("geometry stop must be from 0 through {total}"),
                None => format!("already at the final geometry stop ({total})"),
            }
            .into());
        }
        if self.is_stale() {
            return Ok(Self {
                displayed: self.displayed.at(stop),
                ..self.clone()
            });
        }
        Ok(self.select_current(stop))
    }

    pub(super) fn select_current(&self, stop: usize) -> Self {
        let current = self.current.at(stop);
        let request = if current.stop() == 0 {
            StopRequest::Zero(None)
        } else {
            StopRequest::Operation(Anchor::new(&current, current.stop()))
        };
        Self {
            displayed: current.clone(),
            current,
            request,
        }
    }

    pub(super) fn is_stale(&self) -> bool {
        self.displayed.revision != self.current.revision
    }

    pub(super) fn requested_stop(&self) -> usize {
        match &self.request {
            StopRequest::Zero(_) => 0,
            StopRequest::Operation(anchor) => anchor.origin.stop,
        }
    }

    pub(super) fn metadata(&self, committed_revision: u64) -> Json {
        let halt = self.current.geometry.halt.as_ref();
        let reset = match self.request {
            StopRequest::Zero(Some(reset)) => Some(reset.reason()),
            _ => None,
        };
        let mut metadata = json!({});
        if halt.is_some() || reset.is_some() || self.is_stale() {
            metadata["requestedStop"] = json!(self.requested_stop());
            metadata["stale"] = json!(self.is_stale());
            metadata["readOnly"] = json!(self.is_stale());
        }
        if let StopRequest::Operation(anchor) = &self.request
            && anchor.origin.revision != self.current.revision
        {
            metadata["requestedRevision"] = json!(anchor.origin.revision);
        }
        if self.is_stale() {
            metadata["currentRevision"] = json!(committed_revision);
            if self.current.revision != committed_revision {
                metadata["draftRevision"] = json!(self.current.revision);
            }
        }
        if self.requested_stop() != 0 {
            self.append_halt(&mut metadata);
        }
        if let Some(reset) = reset {
            metadata["stopResetReason"] = json!(reset);
        }
        metadata
    }

    fn append_halt(&self, metadata: &mut Json) {
        if let Some(halt) = &self.current.geometry.halt {
            let (line, column) = cursor_position(&self.current.text, halt.span.start);
            metadata["evaluationStopped"] = json!({
                "revision": self.current.revision,
                "range": geometry::span(&halt.span),
                "line": line,
                "column": column,
                "message": halt.diagnostic.message,
                "operation": halt.operation.as_ref().map(|operation| json!({
                    "name": operation.name,
                    "nameRange": geometry::span(&operation.name_span),
                    "target": operation.target.as_deref(),
                })),
            });
        }
    }

    pub(super) fn view_metadata(&self, committed_revision: u64) -> Json {
        let mut value = self.metadata(committed_revision);
        if self.requested_stop() == 0 {
            self.append_halt(&mut value);
        }
        if self.displayed.revision != committed_revision
            || value.as_object().is_some_and(|fields| !fields.is_empty())
        {
            value["revision"] = json!(self.displayed.revision);
            value["stop"] = json!(self.displayed.stop());
        }
        value
    }

    pub(super) fn displayed_stop(&self, committed_revision: u64) -> Json {
        let mut value = self.metadata(committed_revision);
        value["revision"] = json!(self.displayed.revision);
        value["stop"] = json!(self.displayed.stop());
        value
    }
}

#[derive(Clone, Copy)]
pub(super) struct Changes<'a> {
    pub(super) forward: &'a [Replacement],
    pub(super) inverse: &'a [Replacement],
}

impl Changes<'_> {
    pub(super) fn span(&self, range: &Range<usize>) -> Range<usize> {
        if range.is_empty() {
            // An unfinished call can collapse to a single point. Keep the
            // extent of the text that subsequently overwrites that point.
            let point = range.start;
            let mut covering = self
                .forward
                .iter()
                .zip(self.inverse)
                .filter(|(edit, _)| edit.range.contains(&point) || edit.range.start == point);
            if let Some((_, first)) = covering.next() {
                let last = covering.next_back().map_or(first, |(_, last)| last);
                return first.range.start..last.range.end;
            }
        }
        let start = self.boundary(range.start, true);
        let end = self.boundary(range.end, false);
        start..end.max(start)
    }

    fn boundary(&self, offset: usize, is_start: bool) -> usize {
        let mut moved = offset;
        for (edit, inverse) in self.forward.iter().zip(self.inverse) {
            if offset < edit.range.start {
                break;
            }
            if edit.range.is_empty() && offset == edit.range.start && !is_start {
                return inverse.range.start;
            }
            if offset == edit.range.start && !edit.range.is_empty() {
                return inverse.range.start;
            }
            if offset < edit.range.end {
                return if is_start {
                    inverse.range.start
                } else {
                    inverse.range.end
                };
            }
            moved = inverse.range.end + (offset - edit.range.end);
        }
        moved
    }

    pub(super) fn can_commit_past_halt(
        &self,
        base: &Evaluation,
        draft: &GeometryHalt,
        edited_path: &str,
    ) -> bool {
        let Some(original) = &base.geometry.halt else {
            return false;
        };
        // The coordinate change may clear an earlier failure and reveal a
        // later failure that does not depend on its section geometry.
        self.same_halt(original, draft)
            || (halt_position(draft).start > self.span(halt_position(original)).start
                && !draft.can_depend_on_path(edited_path))
    }

    fn same_halt(&self, base: &GeometryHalt, draft: &GeometryHalt) -> bool {
        self.span(&base.span) == draft.span
            && base.diagnostic.message == draft.diagnostic.message
            && match (&base.operation, &draft.operation) {
                (Some(base), Some(draft)) => {
                    base.name == draft.name
                        && base.target == draft.target
                        && self.span(&base.name_span) == draft.name_span
                }
                (None, None) => true,
                _ => false,
            }
    }
}

fn halt_position(halt: &GeometryHalt) -> &Range<usize> {
    halt.operation
        .as_ref()
        .map_or(&halt.span, |operation| &operation.name_span)
}

fn intersects(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}
