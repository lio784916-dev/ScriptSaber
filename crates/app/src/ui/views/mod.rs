//! 各画面の構造。表示データをノードに並べ、操作にアクションを割り当てる。

use scriptsaber_abi::HostKind;
mod adjustments;
mod ai;
mod events;
mod sabers;
mod source;
mod vr;
mod workspace;

use crate::settings::Language;
use scriptsaber_authoring::TempoChange;

type Node = scriptsaber_ui::engine::Node<SlotId, UiAction>;

pub(crate) use super::model::{AdjustmentRow, ViewModel};
pub(crate) use vr::{vr_pane_view, vr_solo_view};
pub(crate) use workspace::{capture_view, workspace_view};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Sabers,
    Adjustments,
    Events,
    Source,
    Ai,
}

impl Page {
    pub const ALL: [Self; 5] = [
        Self::Sabers,
        Self::Adjustments,
        Self::Events,
        Self::Source,
        Self::Ai,
    ];

    pub fn for_host(self, host: HostKind) -> Self {
        match (host, self) {
            (HostKind::Vr, Self::Ai) => Self::Source,
            (HostKind::VrSolo, Self::Source | Self::Ai) => Self::Sabers,
            _ => self,
        }
    }

    pub fn uses_studio(self) -> bool {
        matches!(self, Self::Source | Self::Ai)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Sabers => "sabers",
            Self::Adjustments => "adjustments",
            Self::Events => "events",
            Self::Source => "source",
            Self::Ai => "ai",
        }
    }

    fn caption(self, lang: Language) -> &'static str {
        match self {
            Self::Sabers => lang.text("Sabers", "作品一覧"),
            Self::Adjustments => lang.text("Adjustments", "調整"),
            Self::Events => lang.text("Events", "イベント"),
            Self::Ai => "AI",
            Self::Source => lang.text("Source", "ソース"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub(crate) enum DisplayMode {
    #[default]
    Preview,
    Section,
    Texture,
    Material,
}

impl DisplayMode {
    pub const ALL: [Self; 4] = [Self::Preview, Self::Section, Self::Texture, Self::Material];
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum StudioAction {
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
    IsolateStep,
    PreviewMode(DisplayMode),
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiAction {
    Language,
    OpenFolder,
    Enabled,
    Reset,
    ResetRow(usize),
    FileMenu,
    ExportSession,
    ImportSession,
    Ai(AiAction),
    MenuBackground,
    NewSource,
    SwingPlayback,
    ResetPreviewView,
    CyclePreviewHand,
    PreviewHandheld(bool),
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
    AiCommand,
    AiResult,
    AiRequest,
    AiPrompt,
    AiActivity,
    StudioStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AiAction {
    Chat,
    Agent,
    Command,
    Request,
    CopyGuide,
    PasteRun,
    Run,
    Clear,
    CopyResult,
    CopyPrompt,
}
