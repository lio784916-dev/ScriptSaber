use serde_json::{Value, json};

use crate::Result;

use super::Session;

pub struct Example {
    pub name: &'static str,
    pub source: &'static str,
}

macro_rules! example {
    ($name:literal, $source:literal) => {
        Example {
            name: $name,
            source: include_str!(concat!("../../../../../examples/", $source, ".scriptsaber")),
        }
    };
}

pub fn builtin_examples() -> &'static [Example] {
    &[
        example!("green-prism", "green-prism"),
        example!("blade-and-handle", "blade-and-handle"),
        example!("etched-saber", "design/etched-saber"),
        example!("compact-prism", "compact-prism"),
        example!("compact-prism-core", "compact-prism-core"),
        example!("etched-blade", "etched-blade"),
        example!("etched-saber-motion", "etched-saber-motion"),
        example!("etched-saber-static", "etched-saber-static"),
    ]
}

impl Session {
    pub fn from_example(name: &str) -> Result<Self> {
        example_session(name, 1)
    }

    /// Open a new document while keeping the session's view and issuing fresh IDs.
    pub fn open_example(&mut self, name: &str) -> Result<()> {
        let mut example = example_session(name, self.next_revision()?)?;
        example.last_edit_id = self.last_edit_id;
        example.view = self.view;
        *self = example;
        Ok(())
    }

    pub fn examples_json() -> Value {
        json!({
            "examples": builtin_examples().iter().map(|example| example.name).collect::<Vec<_>>(),
        })
    }
}

fn example_session(name: &str, revision: u64) -> Result<Session> {
    let example = builtin_examples()
        .iter()
        .find(|example| example.name == name)
        .ok_or_else(|| format!("unknown built-in example: {name}"))?;
    Ok(Session::from_source(
        format!("{}.scriptsaber", example.name),
        example.source.into(),
        revision,
    ))
}
