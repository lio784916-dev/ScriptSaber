use std::collections::HashMap;
use std::fmt::{self, Display, Formatter, Write};
use std::ops::Range;
use std::sync::Arc;

use scriptsaber_lang::{GeometryChange, GeometryStep};
use serde_json::{Value, json};

pub fn span(range: &Range<usize>) -> Value {
    json!({"start": range.start, "end": range.end})
}

fn call(stop: usize, step: &GeometryStep) -> Value {
    json!({
        "stop": stop,
        "line": step.line,
        "column": step.column,
        "target": &step.target[..],
        "operation": step.operation,
        "nameSpan": span(&step.name_span),
        "callSpan": span(&step.call_span),
    })
}

pub struct Steps<'a> {
    pub(crate) steps: &'a [GeometryStep],
    pub(crate) metadata: Value,
}

impl<'a> Steps<'a> {
    pub fn operations(&self) -> &'a [GeometryStep] {
        self.steps
    }

    pub fn entries(&self) -> impl Iterator<Item = Value> + '_ {
        self.steps
            .iter()
            .enumerate()
            .map(|(index, step)| call(index + 1, step))
    }

    pub fn into_json(self) -> Value {
        let entries = self.entries().collect();
        let mut value = self.metadata;
        value["steps"] = entries;
        value
    }

    pub fn metadata(&self) -> &Value {
        &self.metadata
    }
}

impl Display for Steps<'_> {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        out.write_str("{\"steps\":[")?;
        for (index, step) in self.entries().enumerate() {
            if index != 0 {
                out.write_char(',')?;
            }
            write!(out, "{step}")?;
        }
        out.write_char(']')?;
        for (key, value) in self
            .metadata
            .as_object()
            .expect("view metadata is an object")
        {
            write!(out, ",{}:{value}", json!(key))?;
        }
        out.write_char('}')
    }
}

pub fn view(steps: &[GeometryStep], stop: usize) -> Value {
    let prefix = &steps[..stop];
    let mut live = HashMap::new();
    // A chain shares a target and only its last change is visible. Hash the
    // name once per chain, and keep deletions as separate lifetime changes.
    let chains = prefix.chunk_by(|left, right| {
        Arc::ptr_eq(&left.target, &right.target)
            && !matches!(
                left.change,
                GeometryChange::Delete
                    | GeometryChange::TrailDeleted
                    | GeometryChange::ParticleDeleted
            )
            && !matches!(
                right.change,
                GeometryChange::Delete
                    | GeometryChange::TrailDeleted
                    | GeometryChange::ParticleDeleted
            )
    });
    for (index, chain) in chains.enumerate() {
        let step = chain.last().expect("geometry chain is nonempty");
        let name = &step.target[..];
        match &step.change {
            GeometryChange::Texture(_) | GeometryChange::Material => {}
            GeometryChange::Delete
            | GeometryChange::TrailDeleted
            | GeometryChange::ParticleDeleted => {
                live.remove(name);
            }
            change => {
                let entry = live.entry(name).or_insert((index, change));
                entry.1 = change;
            }
        }
    }

    let mut live: Vec<_> = live.into_iter().collect();
    live.sort_unstable_by_key(|(_, (creation, _))| *creation);
    let mut meshes = Vec::new();
    let mut sections = Vec::new();
    for (name, (_, change)) in live {
        match *change {
            GeometryChange::Section {
                points,
                closed,
                bounds_m,
            } => {
                let (bounds_mm, size_mm) = millimeters(bounds_m);
                sections.push(json!({
                    "name": name,
                    "points": points,
                    "closed": closed,
                    "boundsMm": bounds_mm,
                    "sizeMm": size_mm,
                }));
            }
            GeometryChange::Mesh {
                bounds_m,
                end_scale,
            } => {
                let (bounds_mm, size_mm) = millimeters(bounds_m);
                let mut mesh = json!({"name": name, "boundsMm": bounds_mm, "sizeMm": size_mm});
                if let Some(scale) = end_scale {
                    mesh["endScale"] = json!(display_measurement(scale, 1.0));
                }
                meshes.push(mesh);
            }
            GeometryChange::Delete => unreachable!("deleted geometry is removed from the view"),
            GeometryChange::Particle
            | GeometryChange::Trail { .. }
            | GeometryChange::TrailDeleted
            | GeometryChange::ParticleDeleted => {}
            GeometryChange::Texture(_) | GeometryChange::Material => {
                unreachable!("surface bindings are excluded from the geometry view")
            }
        }
    }

    json!({
        "stop": stop,
        "total": steps.len(),
        "call": prefix.last().map(|step| call(stop, step)),
        "meshes": meshes,
        "sections": sections,
    })
}

pub fn millimeters<const N: usize>(bounds_m: [[f32; N]; 2]) -> ([[f64; N]; 2], [f64; N]) {
    let size = std::array::from_fn(|axis| {
        let extent = f64::from(bounds_m[1][axis]) - f64::from(bounds_m[0][axis]);
        significant_digits(extent * 1000.0, 6)
    });
    let bounds_mm = bounds_m.map(|point| point.map(|meters| display_measurement(meters, 1000.0)));
    (bounds_mm, size)
}

// Keep the display concise while preserving the original bounds, even when
// an offset leaves the minimum and maximum just one f32 value apart.
pub(crate) fn display_measurement(measurement: f32, unit_scale: f64) -> f64 {
    let value = f64::from(measurement) * unit_scale;
    for places in 6..=8 {
        let rounded = significant_digits(value, places);
        if (rounded / unit_scale) as f32 == measurement {
            return rounded;
        }
    }
    value
}

fn significant_digits(value: f64, decimal_places: usize) -> f64 {
    format!("{value:.decimal_places$e}")
        .parse()
        .expect("formatted float")
}

#[cfg(test)]
#[path = "../tests/internal/geometry.rs"]
mod tests;
