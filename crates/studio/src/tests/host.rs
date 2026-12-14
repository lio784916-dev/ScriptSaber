use std::ops::Range;

use scriptsaber_abi::HostKind;
use scriptsaber_analysis::{
    AnalysisDiagnostic,
    completion::{Completion, SignatureHelp},
};
use scriptsaber_authoring::Session;
use scriptsaber_lang::SceneSection;
use scriptsaber_ui::{editor::rows::DisplayRows, painter::Rect};
use scriptsaber_views::{DisplayMode, Language, StudioAction};

use crate::{Draft, Studio, section::Plane, source};

pub const GUTTER: f32 = source::GUTTER;

pub fn text_left(rect: Rect) -> f32 {
    source::text_left(rect)
}

pub fn section_point(rect: Rect, section: &SceneSection, position: [f32; 2]) -> [f32; 2] {
    Plane::new(rect, section).screen(position)
}

impl Draft {
    #[doc(hidden)]
    pub fn source_for_test(&self) -> &str {
        &self.source
    }
}

#[doc(hidden)]
impl Studio {
    pub fn session_for_test(&self) -> &Session {
        &self.session
    }

    pub fn session_for_test_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    pub fn display_for_test(&self) -> &DisplayRows {
        &self.source.display
    }

    pub fn completion_for_test(&self) -> Option<&Completion> {
        self.source.completion.as_ref()
    }

    pub fn signature_for_test(&self) -> Option<&SignatureHelp> {
        self.source.signature.as_ref()
    }

    pub fn keyboard_candidate_for_test(&self) -> Option<usize> {
        self.source
            .keyboard_completion
            .then_some(self.source.candidate)
    }

    pub fn composing_for_test(&self) -> &str {
        &self.source.composing
    }

    pub fn scroll_for_test(&self) -> f32 {
        self.source.scroll
    }

    pub fn detail_scroll_for_test(&self) -> f32 {
        self.source.detail_scroll
    }

    pub fn range_for_test(&self, session: &Session) -> Range<usize> {
        self.source.range(session)
    }

    pub fn caret_row_for_test(&self, session: &Session) -> usize {
        self.source.caret_row(session)
    }

    pub fn diagnostics_for_test(&self) -> &[AnalysisDiagnostic] {
        &self.source.diagnostics
    }

    pub fn set_diagnostics_for_test(&mut self, diagnostics: Vec<AnalysisDiagnostic>) {
        self.source.diagnostics = diagnostics;
    }

    pub fn focus_for_test(&self) -> Option<StudioAction> {
        self.focus
    }

    pub fn highlight_for_test(&self) -> bool {
        self.preview.highlight
    }

    pub fn has_capture_for_test(&self) -> bool {
        self.preview.view.framing().is_some()
    }

    pub fn display_mode_for_test(&self) -> DisplayMode {
        self.display_mode()
    }

    pub fn shortcut_hints_for_test(
        &self,
        language: Language,
        host: HostKind,
    ) -> impl Iterator<Item = &'static str> + use<> {
        self.shortcut_hints(language, host)
    }

    pub fn step_caption_for_test(&self, language: Language) -> String {
        self.step_caption(language)
    }
}
