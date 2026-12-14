use serde::{Deserialize, Serialize};

use scriptsaber_authoring::{MIN_TEMPO, builtin_examples, catalog::valid_catalog_id, valid_tempo};

use scriptsaber_views::Language;

#[derive(Deserialize, Serialize)]
#[serde(remote = "Language", rename_all = "lowercase")]
enum LanguageFormat {
    En,
    Ja,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    pub version: u32,
    pub enabled: bool,
    #[serde(with = "LanguageFormat")]
    pub language: Language,
    pub selected: String,
    pub events: [bool; scriptsaber_model::FrameEvent::KINDS.len()],
    pub swing_bpm: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            enabled: true,
            language: Language::En,
            selected: builtin_examples()[0].id(),
            events: [true; scriptsaber_model::FrameEvent::KINDS.len()],
            swing_bpm: MIN_TEMPO,
        }
    }
}

impl Settings {
    pub fn valid(&self) -> bool {
        self.version == 1 && valid_catalog_id(&self.selected) && valid_tempo(self.swing_bpm)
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
