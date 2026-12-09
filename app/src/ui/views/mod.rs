//! 各画面の構造。表示データをノードに並べ、操作にアクションを割り当てる。

mod adjustments;
mod events;
mod sabers;
mod source;
mod vr;
mod workspace;

use crate::{HostKind, authoring::TempoChange, settings::Language};

pub(crate) use super::model::{AdjustmentRow, ViewModel};
pub(crate) use vr::{vr_pane_view, vr_solo_view};
pub(crate) use workspace::workspace_view;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Sabers,
    Adjustments,
    Events,
    Source,
}

impl Page {
    pub const ALL: [Self; 4] = [Self::Sabers, Self::Adjustments, Self::Events, Self::Source];

    pub fn for_host(self, host: HostKind) -> Self {
        if host == HostKind::VrSolo && self == Self::Source {
            Self::Sabers
        } else {
            self
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Sabers => "sabers",
            Self::Adjustments => "adjustments",
            Self::Events => "events",
            Self::Source => "source",
        }
    }

    fn caption(self, lang: Language) -> &'static str {
        match self {
            Self::Sabers => lang.text("Sabers", "作品一覧"),
            Self::Adjustments => lang.text("Adjustments", "調整"),
            Self::Events => lang.text("Events", "イベント"),
            Self::Source => lang.text("Source", "ソース"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub(crate) enum SourcePage {
    #[default]
    Edit,
    Share,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub(crate) enum DisplayMode {
    #[default]
    Preview,
    Section,
    Texture,
    Material,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum StudioAction {
    Page(SourcePage),
    Revert,
    Save,
    Source,
    Undo,
    Redo,
    Diagnostic(usize),
    Candidate(usize),
    StepStart,
    StepBack,
    StepNext,
    StepEnd,
    StepSource,
    File,
    Request,
    CopyPrompt,
    CopyCommandPrompt,
    PasteSource,
    PasteCommands,
    CopySession,
    ImportSession,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiAction {
    Language,
    OpenFolder,
    Enabled,
    Reset,
    ResetRow(usize),
    FileMenu,
    MenuBackground,
    NewSource,
    SwingPlayback,
    Trial(usize),
    TrialCombo(i32),
    Tempo(TempoChange),
    Page(Page),
    Catalog(usize),
    Edit(usize),
    Studio(StudioAction),
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum SlotId {
    Preview,
    PreviewPanel,
    TabsPanel,
    Title,
    Status,
    TempoLabel,
    RowsList,
    SourcePreviewControls,
    SourcePreviewContent,
    MaterialCaption,
    FileMenu,
    SourcePanel,
    CodeEditor,
    Shortcuts,
    DetailsPanel,
    DetailList,
    FileInput,
    RequestInput,
    SharePanel,
    StudioStatus,
}
