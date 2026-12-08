use crate::authoring::Result;

use super::Session;

pub struct Example {
    pub name: &'static str,
    pub source: &'static str,
}

macro_rules! example {
    ($name:literal) => {
        Example {
            name: $name,
            source: include_str!(concat!("../../../../examples/", $name, ".scriptsaber")),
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
        Self::new(format!("{}.scriptsaber", example.name), example.source)
    }
}
