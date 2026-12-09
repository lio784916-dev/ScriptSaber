use serde::{Deserialize, Serialize};

use crate::{
    authoring::{MIN_TEMPO, valid_tempo},
    catalog::DEFAULT_SOURCE,
};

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

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    pub version: u32,
    pub enabled: bool,
    pub language: Language,
    pub selected: String,
    pub events: [bool; 5],
    pub swing_bpm: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            enabled: true,
            language: Language::En,
            selected: DEFAULT_SOURCE.to_owned(),
            events: [true; 5],
            swing_bpm: MIN_TEMPO,
        }
    }
}

impl Settings {
    pub fn valid(&self) -> bool {
        self.version == 1 && crate::valid_catalog_id(&self.selected) && valid_tempo(self.swing_bpm)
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
