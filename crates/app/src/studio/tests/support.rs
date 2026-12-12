use scriptsaber_abi::HostKind;
use scriptsaber_analysis::AnalysisDiagnostic;
use scriptsaber_authoring::Session;
use scriptsaber_lang::{GeometryChange, SceneSection, geometry_steps};
use scriptsaber_model::TextureValue;
use scriptsaber_ui::painter::Rect;
use scriptsaber_views::{DisplayMode, Language, StudioAction};

use super::super::{Draft, Studio, section::Plane, source::SourceEditor};
pub(crate) use super::super::{
    source::{GUTTER, text_left},
    texture::{NORMAL_CELLS, TexturePreview},
};

pub(crate) fn section_point(rect: Rect, section: &SceneSection, position: [f32; 2]) -> [f32; 2] {
    Plane::new(rect, section).screen(position)
}

pub(crate) fn etched_textures() -> [TextureValue; 4] {
    let source = include_bytes!("../../../../lang/tests/fixtures/etched-saber.scriptsaber");
    geometry_steps(source)
        .unwrap()
        .into_iter()
        .filter_map(|step| match step.change {
            GeometryChange::Texture(value) => Some(value),
            _ => None,
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

impl Draft {
    pub(crate) fn source_for_test(&self) -> &str {
        &self.source
    }
}

impl Studio {
    pub(crate) fn session_for_test(&self) -> &Session {
        &self.session
    }

    pub(crate) fn session_for_test_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    pub(crate) fn editor_for_test(&self) -> &SourceEditor {
        &self.source
    }

    pub(crate) fn set_diagnostics_for_test(&mut self, diagnostics: Vec<AnalysisDiagnostic>) {
        self.source.diagnostics = diagnostics;
    }

    pub(crate) fn focus_for_test(&self) -> Option<StudioAction> {
        self.focus
    }

    pub(crate) fn highlight_for_test(&self) -> bool {
        self.preview.highlight
    }

    pub(crate) fn has_capture_for_test(&self) -> bool {
        self.preview.capture.is_some()
    }

    pub(crate) fn display_mode_for_test(&self) -> DisplayMode {
        self.display_mode()
    }

    pub(crate) fn shortcut_hints_for_test(
        &self,
        language: Language,
        host: HostKind,
    ) -> impl Iterator<Item = &'static str> + use<> {
        self.shortcut_hints(language, host)
    }

    pub(crate) fn step_caption_for_test(&self, language: Language) -> String {
        self.step_caption(language)
    }
}
