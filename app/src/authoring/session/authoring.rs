use scriptsaber_core::analysis::completion::{
    CompletionKind, ParameterForm, ParameterHint, SignatureHelp,
};
use scriptsaber_core::analysis::{Analysis, Dimension, Scope, ValueType, analyze};
use scriptsaber_core::{MeshKind, open};
use serde_json::{Value, json};

use crate::authoring::{Result, editing::parse_replacements, geometry::span};

use super::Session;

impl Session {
    pub fn check(&self) -> Result<Value> {
        let definition = open(self.current().as_bytes())?;
        let meshes: Vec<_> = definition
            .meshes()
            .iter()
            .map(|mesh| {
                let block = match mesh.kind() {
                    MeshKind::Blade => "blade",
                    MeshKind::Grip => "grip",
                };
                format!("{block}.{}", mesh.name())
            })
            .collect();
        let mut report = json!({ "meshes": meshes });
        if let Some(metadata) = definition.metadata_json() {
            report["metadataJson"] = json!(metadata);
        }
        Ok(report)
    }

    pub fn replace_text(&mut self, base: u64, input: &str) -> Result<Value> {
        self.require_revision(base)?;
        let edits = parse_replacements(self.current(), input)?;
        self.apply_ranges(base, edits)
    }

    pub fn diagnostics(&self) -> Value {
        let (source, revision) = self.editing_text();
        let analysis = analyze(source);
        let diagnostics = diagnostic_values(&analysis);
        let declarations: Vec<_> = analysis
            .declarations()
            .iter()
            .map(|declaration| {
                json!({
                    "name": declaration.name,
                    "range": span(&declaration.range),
                    "expression": span(&declaration.expression),
                    "type": type_name(declaration.value_type),
                    "dimension": dimension_name(declaration.value_type),
                    "scope": scope_name(declaration.scope),
                    "deletedAt": declaration.deleted_at,
                })
            })
            .collect();
        let references: Vec<_> = analysis
            .references()
            .iter()
            .map(|reference| {
                json!({
                    "range": span(&reference.range),
                    "declaration": span(&reference.declaration),
                })
            })
            .collect();
        let metadata: Vec<_> = analysis
            .metadata_ranges()
            .map(|range| span(&range))
            .collect();
        json!({
            "revision": revision,
            "diagnostics": diagnostics,
            "declarations": declarations,
            "references": references,
            "metadataRanges": metadata,
        })
    }

    pub fn complete(&self, offset: Option<usize>) -> Result<Value> {
        let (source, revision) = self.editing_text();
        let offset = offset.unwrap_or_else(|| self.editing_cursor_offset());
        if offset > source.len() {
            return Err(format!(
                "completion byte offset {offset} is out of bounds for revision {revision}"
            )
            .into());
        }
        if !source.is_char_boundary(offset) {
            return Err(format!("completion byte offset {offset} splits a UTF-8 character").into());
        }
        let completion = analyze(source).complete(offset);
        let candidates: Vec<_> = completion
            .candidates
            .iter()
            .map(|candidate| {
                json!({
                    "label": candidate.label,
                    "insertText": candidate.insert_text,
                    "replacement": span(&candidate.replacement),
                    "kind": completion_kind(candidate.kind),
                    "type": type_name(candidate.value_type),
                    "dimension": dimension_name(candidate.value_type),
                })
            })
            .collect();
        Ok(json!({
            "revision": revision,
            "offset": offset,
            "candidates": candidates,
            "signature": completion.signature.map(signature),
        }))
    }
}

pub(super) fn diagnostic_values(analysis: &Analysis<'_>) -> Vec<Value> {
    analysis
        .diagnostics()
        .iter()
        .map(|diagnostic| {
            json!({
                "start": diagnostic.range.start,
                "end": diagnostic.range.end,
                "line": diagnostic.line,
                "column": diagnostic.column,
                "message": diagnostic.message,
            })
        })
        .collect()
}

fn signature(signature: SignatureHelp) -> Value {
    let parameters: Vec<_> = signature.parameters.iter().map(parameter).collect();
    json!({
        "operation": signature.operation,
        "activeParameter": signature.active_parameter,
        "parameters": parameters,
    })
}

fn parameter(parameter: &ParameterHint) -> Value {
    let form = match parameter.form {
        ParameterForm::Positional => "positional",
        ParameterForm::Named => "named",
        ParameterForm::NamedInAnyOrder => "namedInAnyOrder",
    };
    let range = parameter.range.map(|range| {
        json!({
            "min": range.min,
            "max": range.max,
            "minInclusive": range.min_inclusive,
            "maxInclusive": range.max_inclusive,
        })
    });
    let alternative_type = parameter.alternative_type;
    let component_type = parameter.component_type();
    json!({
        "name": parameter.name,
        "type": type_name(parameter.value_type),
        "dimension": dimension_name(parameter.value_type),
        "form": form,
        "optional": parameter.optional,
        "alternativeType": alternative_type.map(type_name),
        "alternativeDimension": alternative_type.and_then(dimension_name),
        "componentType": component_type.map(type_name),
        "componentDimension": component_type.and_then(dimension_name),
        "range": range,
    })
}

fn type_name(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::Unknown => "Unknown",
        ValueType::Path2 => "Path2",
        ValueType::ClosedPath2 => "ClosedPath2",
        ValueType::Mesh => "Mesh",
        ValueType::Material => "Material",
        ValueType::Noise => "Noise",
        ValueType::Color => "Color",
        ValueType::ColorTexture => "ColorTexture",
        ValueType::NormalTexture => "NormalTexture",
        ValueType::Number(_) => "Number",
        ValueType::TextureNamespace => "TextureNamespace",
        ValueType::Point2 => "Point2",
        ValueType::ColorPair => "ColorPair",
        ValueType::Axis => "Axis",
        ValueType::Saber => "Saber",
        ValueType::Events => "Events",
        ValueType::Event => "Event",
        ValueType::EventHistory => "EventHistory",
        ValueType::Context => "Context",
        ValueType::FrameMesh => "FrameMesh",
        ValueType::FrameTrail => "FrameTrail",
        ValueType::Bool => "Bool",
        ValueType::Trail => "Trail",
    }
}

fn dimension_name(value_type: ValueType) -> Option<&'static str> {
    let ValueType::Number(dimension) = value_type else {
        return None;
    };
    Some(match dimension {
        Dimension::Scalar => "scalar",
        Dimension::Length => "length",
        Dimension::Angle => "angle",
        Dimension::Time => "time",
        Dimension::Speed => "speed",
    })
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Global => "global",
        Scope::Blade => "blade",
        Scope::Grip => "grip",
        Scope::Trail => "trail",
        Scope::Frame => "frame",
        Scope::Condition => "condition",
    }
}

fn completion_kind(kind: CompletionKind) -> &'static str {
    match kind {
        CompletionKind::Operation => "operation",
        CompletionKind::Binding => "binding",
        CompletionKind::Parameter => "parameter",
        CompletionKind::Value => "value",
        CompletionKind::Unit => "unit",
    }
}
