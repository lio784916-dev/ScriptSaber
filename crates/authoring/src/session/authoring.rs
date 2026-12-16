use scriptsaber_analysis::{Analysis, AnalysisDiagnostic, Scope, analyze};
use scriptsaber_model::{Dimension, ValueType};
use serde_json::{Value, json};

use crate::geometry::span;

use super::Session;

impl Session {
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
}

pub(super) fn diagnostic_values(analysis: &Analysis<'_>) -> Vec<Value> {
    analysis
        .diagnostics()
        .iter()
        .map(diagnostic_value)
        .collect()
}

pub fn diagnostic_value(diagnostic: &AnalysisDiagnostic) -> Value {
    json!({
        "start": diagnostic.range.start,
        "end": diagnostic.range.end,
        "line": diagnostic.line,
        "column": diagnostic.column,
        "severity": "error",
        "message": diagnostic.message,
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
        ValueType::BendAxis => "BendAxis",
        ValueType::MirrorAxis => "MirrorAxis",
        ValueType::Pivot => "Pivot",
        ValueType::Saber => "Saber",
        ValueType::Events => "Events",
        ValueType::Event => "Event",
        ValueType::EventHistory => "EventHistory",
        ValueType::Context => "Context",
        ValueType::FrameMesh => "FrameMesh",
        ValueType::FrameTrail => "FrameTrail",
        ValueType::Bool => "Bool",
        ValueType::Particle => "Particle",
        ValueType::FrameParticle => "FrameParticle",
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
        Scope::Particles => "particles",
        Scope::Trail => "trail",
        Scope::Adjust => "adjust",
        Scope::Frame => "frame",
        Scope::Condition => "condition",
    }
}
