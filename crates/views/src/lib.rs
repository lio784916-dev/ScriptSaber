//! ホスト別の画面を表示データから組み立てる。
//!
//! ページ、スロット、アクションの型を共有し、各ペインのノードを返す。
//! レイアウト解決後はペインとページを [Layout] に保持する。
//! ノードは描画順、所定の寸法、操作との対応を保つ。
//! 表示データの収集、ポインター状態の解決、描画と操作の実行は呼び出し元が担う。

mod adjustments;
mod ai;
mod events;
mod model;
mod sabers;
mod source;
mod vr;
mod workspace;

use std::ops::Deref;

use scriptsaber_preview::{HostKind, Pane};
use scriptsaber_ui::engine::ResolvedLayout;

type Node = scriptsaber_ui::engine::Node<SlotId, UiAction>;

pub use model::{AdjustmentRow, CatalogItem, DetailItem, EventRow, SourceView, ViewModel};
pub use vr::{vr_pane_view, vr_solo_view};
pub use workspace::{capture_view, workspace_view};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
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
pub enum DisplayMode {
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
pub enum StudioAction {
    ValueMode,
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
pub enum TempoChange {
    Slower,
    Faster,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiAction {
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
    TogglePreviewChecker,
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
pub enum SlotId {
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
pub enum AiAction {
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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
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

pub struct Layout {
    pub pane: Pane,
    pub page: Page,
    resolved: ResolvedLayout<SlotId, UiAction>,
}

impl Layout {
    pub fn new(pane: Pane, page: Page, resolved: ResolvedLayout<SlotId, UiAction>) -> Self {
        Self {
            pane,
            page,
            resolved,
        }
    }
}

impl Deref for Layout {
    type Target = ResolvedLayout<SlotId, UiAction>;

    fn deref(&self) -> &Self::Target {
        &self.resolved
    }
}
