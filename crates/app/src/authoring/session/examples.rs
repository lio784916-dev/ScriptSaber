use crate::authoring::Result;

use super::Session;

pub struct Example {
    pub name: &'static str,
    pub source: &'static str,
}

impl Example {
    pub(crate) fn id(&self) -> String {
        format!("builtin/{}", self.name)
    }

    pub(crate) fn filename(&self) -> String {
        format!("{}.scriptsaber", self.name)
    }
}

pub(crate) const NEW_SOURCE_TEMPLATE: &str =
    "blade {\n    let body = box(20mm, 20mm, 1m).move(z = 500mm)\n}\ngrip {}\ntrail {}\n";

macro_rules! example {
    ($name:literal) => {
        Example {
            name: $name,
            source: include_str!(concat!("../../../../../examples/", $name, ".scriptsaber")),
        }
    };
}

pub fn builtin_examples() -> &'static [Example] {
    &[
        example!("compact-prism-core"),
        example!("blade-and-grip"),
        example!("etched-blade"),
        example!("etched-saber"),
        example!("cone-and-rotate"),
    ]
}

impl Session {
    pub fn from_example(name: &str) -> Result<Self> {
        let example = builtin_examples()
            .iter()
            .find(|example| example.name == name)
            .ok_or_else(|| format!("unknown built-in example: {name}"))?;
        Self::new(example.filename(), example.source)
    }
}
