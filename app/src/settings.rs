use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::catalog::DEFAULT_SOURCE;

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Language {
    #[default]
    En,
    Ja,
}

impl Language {
    pub fn text(self, en: &'static str, ja: &'static str) -> &'static str {
        match self {
            Self::En => en,
            Self::Ja => ja,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Adjustments {
    pub thickness: u16,
    pub length: u16,
    pub trail_length: u16,
    pub trail_opacity: u16,
    pub trail_color: Option<[u8; 3]>,
    pub trail_visible: bool,
    pub parameters: BTreeMap<String, f64>,
}

impl Default for Adjustments {
    fn default() -> Self {
        Self {
            thickness: 100,
            length: 100,
            trail_length: 100,
            trail_opacity: 100,
            trail_color: None,
            trail_visible: true,
            parameters: BTreeMap::new(),
        }
    }
}

impl Adjustments {
    fn valid(&self) -> bool {
        [self.thickness, self.length, self.trail_length]
            .iter()
            .all(|v| (50..=200).contains(v))
            && self.trail_opacity <= 200
            && self.parameters.values().all(|v| v.is_finite())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Settings {
    pub version: u32,
    pub language: Language,
    // Each slot contains a catalog ID. Settings shared by duplicate content use its Content ID.
    pub parts: [String; 3],
    pub adjustments: BTreeMap<String, Adjustments>,
    pub events: [bool; 5],
    pub label: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            language: Language::En,
            parts: std::array::from_fn(|_| DEFAULT_SOURCE.to_owned()),
            adjustments: BTreeMap::new(),
            events: [true; 5],
            label: String::new(),
        }
    }
}

impl Settings {
    pub fn valid(&self) -> bool {
        self.version == 1
            && self.label == crate::single_line(&self.label, crate::LABEL_LIMIT)
            && self.parts.iter().all(|id| crate::valid_catalog_id(id))
            && self.adjustments.values().all(Adjustments::valid)
    }

    pub fn mask(&self) -> u32 {
        self.events
            .iter()
            .enumerate()
            .fold(0, |mask, (index, enabled)| {
                mask | (u32::from(*enabled) << index)
            })
    }
}
