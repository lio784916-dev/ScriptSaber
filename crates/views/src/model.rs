use scriptsaber_preview::HostKind;

use crate::{DisplayMode, Language, Page, StudioAction};

pub struct ViewModel {
    pub host: HostKind,
    pub page: Page,
    pub language: Language,
    pub title: String,
    pub status: String,
    pub playback: &'static str,
    pub tempo: String,
    pub preview_checker: bool,
    pub preview_hand: scriptsaber_preview::HandSelection,
    pub preview_handheld: bool,
    pub file_menu: bool,
    pub enabled: bool,
    pub rows_scroll: f32,
    pub catalog: Vec<CatalogItem>,
    pub adjustments: Vec<AdjustmentRow>,
    pub events: Vec<EventRow>,
    pub trial_combo: Option<u32>,
    pub source: Option<SourceView>,
    pub saving: bool,
    pub ai_agent: bool,
    pub ai_has_result: bool,
}

pub struct CatalogItem {
    pub title: String,
    pub subtitle: String,
    pub selected: bool,
}

pub enum AdjustmentRow {
    Caption(String),
    Slider {
        label: String,
        value: String,
        amount: f32,
        reset: Option<bool>,
    },
    Toggle {
        label: String,
        checked: bool,
        swatch: Option<u32>,
    },
}

pub struct EventRow {
    pub index: usize,
    pub label: String,
    pub enabled: bool,
}

pub struct SourceView {
    pub value_mode: bool,
    pub display: DisplayMode,
    pub available_modes: [bool; DisplayMode::ALL.len()],
    pub section_is_rz: bool,
    pub step: String,
    pub isolated: bool,
    pub status: String,
    pub status_color: u32,
    pub shortcuts: Vec<&'static str>,
    pub detail_heading: String,
    pub detail_color: u32,
    pub detail_scroll: f32,
    pub details: Vec<DetailItem>,
}

pub struct DetailItem {
    pub action: StudioAction,
    pub label: String,
    pub selected: bool,
}

impl ViewModel {
    pub(crate) fn tr(&self, en: &'static str, ja: &'static str) -> &'static str {
        self.language.text(en, ja)
    }
}
