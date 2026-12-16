//! ホストと各クレートを接続し、アプリの状態、入力、描画出力を管理する。
//!
//! - `actions` はホストへの要求キューを管理する。
//! - `ai` は AI チャット UI の状態と入力を管理する。
//! - `input` は入力の検証と振り分けを担い、`push_input` を実装する。
//! - `io` はホスト I/O と設定保存を担い、`load_state`、`save_source`、`next_action`、`take_action`、`complete_io` を実装する。
//! - `render` はフレーム進行と描画データ公開を担い、`step`、`ui_mesh`、`atlas_page`、`preview_*`、`set_preview_player_colors`、`saber*`、`evaluate`、`trail_*`、`reset_trails` を実装する。
//! - `runtime` はセイバーの組み立て、試射時計、曲中履歴を管理する。
//! - `settings` は永続化する設定の形式と検証を担う。
//! - `studio_host` は Studio の意図を受け、下書きとホスト入出力を仲介する。
//! - `ui` は表示モデルを組み立て、画面を描画する。
//! - `viewer` はカタログ、選択、調整、プレビューを扱い、`sync_catalog`、`register_catalog_source`、`register_adjusted_source`、`catalog_json`、`viewer_json`、`select_source`、`set_enabled` を実装する。
//! - `vr` はホストごとのペインとページ、実曲経路を扱い、`set_host`、`set_viewport`、`notify`、`reset_song`、`song_time`、`song_context` を実装する。
//! - `widgets` は調整項目と操作に使うウィジェットを組み立てる。
//!
//! プレビューで選択中の画面と公開済みのセイバーデータは別々に管理する。
//! 試射時計と曲中履歴は同じ `Assembly` が保持する。

mod actions;
mod ai;
mod input;
mod io;
mod render;
mod runtime;
mod settings;
mod studio_host;
mod ui;
mod viewer;
mod vr;
mod widgets;

use actions::Actions;
use runtime::Assembly;
use scriptsaber_abi::{HostKind, Pane, SaberInfo, Status};
use scriptsaber_authoring::Swing;
use scriptsaber_authoring::catalog::{Catalog, Work};
use scriptsaber_authoring::content::TrailPlayback;
use scriptsaber_preview::{
    AxialDrag, HandSelection, PlacedPreview, ProjectedGrid, SaberContent, VIEWER_PLAYER_COLORS,
};
use scriptsaber_studio as studio;
use scriptsaber_ui::font::Atlas;
use scriptsaber_ui::painter::{TextTip, UiMesh};
use scriptsaber_ui::{Direction, Key, Viewport};
use scriptsaber_views::{Page, UiAction};
use settings::Settings;
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};
use viewer::catalog_label;

pub use actions::Action;

#[cfg(test)]
use crate::widgets::Widget;
#[cfg(test)]
use scriptsaber_abi::{ActionKind, ContentKind, IoResult, PreviewScene};
#[cfg(test)]
use scriptsaber_authoring::adjusted;
#[cfg(test)]
use scriptsaber_model::FrameHand;
#[cfg(test)]
use scriptsaber_preview::uses_world_preview;
#[cfg(test)]
use scriptsaber_ui::painter::Rect;
#[cfg(test)]
use scriptsaber_views::{Language, Layout, SlotId};

const IO_LIMIT: usize = scriptsaber_abi::MAX_IO_BYTES as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppError {
    InvalidSource,
    InvalidState,
    InvalidArgument,
    Internal,
    NotFound,
}

impl From<AppError> for Status {
    fn from(error: AppError) -> Self {
        match error {
            AppError::InvalidSource => Self::InvalidSource,
            AppError::InvalidState => Self::InvalidState,
            AppError::InvalidArgument => Self::InvalidArgument,
            AppError::Internal => Self::InternalError,
            AppError::NotFound => Self::NotFound,
        }
    }
}

pub enum Input {
    Move([f32; 2]),
    Press([f32; 2]),
    Release([f32; 2]),
    Scroll { position: [f32; 2], delta_y: f32 },
    RotationAxis { position: [f32; 2], axis: f32 },
    ZoomAxis { position: [f32; 2], axis: f32 },
    Key(Key),
    Select(Direction),
    Text(String),
    Preedit(String),
    FocusLost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    pub flags: u32,
    pub mesh_generations: [u32; 3],
    pub atlas_generation: u32,
    pub scene_generation: u32,
    pub preview_content_generation: u32,
    pub atlas_pages: u32,
    pub pending_actions: u32,
    pub text_focused: bool,
    pub preview_handheld: bool,
    pub preview_time_s: f64,
}

#[derive(Clone, Copy, Default)]
struct Pointer {
    hover: Option<UiAction>,
    captured: Option<UiAction>,
}

pub struct App {
    views: [Viewport; 3],
    main_view_set: bool,
    host: HostKind,
    inputs: VecDeque<(Pane, Input, scriptsaber_ui::Modifiers)>,
    actions: Actions,
    catalog: Catalog,
    settings: Settings,
    parent: Option<Arc<Work>>,
    adjusted: HashMap<String, Arc<Work>>,
    drafts: HashMap<String, studio::Draft>,
    pending_sources: HashMap<u32, String>,
    page: Page,
    swing: Swing,
    file_menu_open: bool,
    axial_drag: AxialDrag,
    preview_checker: bool,
    preview_hand: HandSelection,
    preview_handheld: bool,
    projected_grid: Option<ProjectedGrid>,
    preview_player_colors: [[u8; 3]; 2],
    preview: PlacedPreview,
    preview_content: Arc<SaberContent>,
    preview_playback: TrailPlayback,
    preview_is_studio: bool,
    preview_content_generation: u32,
    capture_surface: Option<[u32; 2]>,
    scroll: [f32; Page::ALL.len()],
    pointers: [Pointer; 3],
    catalog_focus: Option<usize>,
    row_tip: TextTip,
    text_focused: bool,
    status: String,
    settings_error_visible: bool,
    ui_dirty: bool,
    scene_dirty: bool,
    mesh_generations: [u32; 3],
    pane_ui_dirty: u32,
    scene_generation: u32,
    atlas: Atlas,
    meshes: [UiMesh; 3],
    assembly: Assembly,
    studio: Option<studio::Studio>,
    ai: ai::State,
    pending_session_import: Option<u32>,
}

impl App {
    pub fn new() -> Result<Self, AppError> {
        let catalog = Catalog::new(catalog_label).map_err(|_| AppError::Internal)?;
        let settings = Settings::default();
        let parent = catalog
            .index(&settings.selected)
            .and_then(|index| catalog.work(index));
        let mut assembly = Assembly::default();
        assembly
            .rebuild(parent.clone(), settings.enabled, settings.mask(), false)
            .map_err(|(error, _)| error)?;
        let mut app = Self {
            views: [Viewport::default(); 3],
            main_view_set: false,
            host: HostKind::Desktop,
            inputs: VecDeque::new(),
            actions: Actions::default(),
            catalog,
            settings,
            parent,
            adjusted: HashMap::new(),
            drafts: HashMap::new(),
            pending_sources: HashMap::new(),
            page: Page::default(),
            swing: Swing::default(),
            file_menu_open: false,
            axial_drag: AxialDrag::default(),
            preview_checker: false,
            preview_hand: HandSelection::default(),
            projected_grid: None,
            preview_player_colors: VIEWER_PLAYER_COLORS,
            preview: PlacedPreview::default(),
            preview_content: Arc::default(),
            preview_playback: TrailPlayback::default(),
            preview_is_studio: false,
            preview_content_generation: 0,
            preview_handheld: true,
            capture_surface: None,
            scroll: [0.0; Page::ALL.len()],
            pointers: [Pointer::default(); 3],
            catalog_focus: None,
            row_tip: TextTip::default(),
            text_focused: false,
            status: String::new(),
            settings_error_visible: false,
            ui_dirty: true,
            scene_dirty: true,
            mesh_generations: [0; 3],
            pane_ui_dirty: 0,
            scene_generation: 0,
            atlas: Atlas::new().ok_or(AppError::Internal)?,
            meshes: std::array::from_fn(|_| UiMesh::default()),
            assembly,
            studio: None,
            ai: ai::State::default(),
            pending_session_import: None,
        };
        app.refresh_viewer_preview();
        app.publish_preview_content(false);
        Ok(app)
    }
}

#[cfg(test)]
mod tests;
