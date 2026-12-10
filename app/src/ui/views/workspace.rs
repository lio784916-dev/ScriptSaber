use super::{Page, SlotId, UiAction, ViewModel, adjustments, ai, events, sabers, source};
use crate::{
    HostKind,
    authoring::TempoChange,
    ui::{
        engine::*,
        theme::{ButtonStyle, THEME},
    },
};

pub(crate) fn workspace_view(vm: &ViewModel) -> (Node, Option<Node>) {
    let s = &THEME.space;
    let header = row([
        button(vm.tr("File", "ファイル"))
            .width(104.0)
            .selected(vm.file_menu)
            .action(UiAction::FileMenu),
        title_status(vm),
    ])
    .height(36.0)
    .gap(s.sm);
    let left = column([header, preview(vm)]).gap(s.md).grow(48.0);
    let main = row([left, tabs(vm, &Page::ALL).grow(52.0)])
        .padding(s.md + 2.0)
        .gap(s.md + 2.0);
    let overlay = vm.file_menu.then(|| file_menu(vm));
    (main, overlay)
}

pub(crate) fn capture_view() -> Node {
    field(SlotId::Preview)
        .slant(0.0)
        .children([slot(SlotId::SourcePreviewContent)])
}

fn file_menu(vm: &ViewModel) -> Node {
    let s = &THEME.space;
    let menu = panel([
        folder(vm),
        language(vm),
        reset(vm),
        button(vm.tr("Export session TOML", "セッション TOML を出力"))
            .action(UiAction::ExportSession),
        button(vm.tr("Import session TOML", "セッション TOML を読込"))
            .action(UiAction::ImportSession)
            .disabled(vm.saving),
    ])
    .width(250.0)
    .height(208.0)
    .gap(s.xs)
    .padding_xy(s.lg, s.sm)
    .slot(SlotId::FileMenu)
    .action(UiAction::MenuBackground);
    column([spacer().height(42.0), stack([menu]).height(208.0)]).padding(s.md + 2.0)
}

pub(super) fn title(vm: &ViewModel) -> Node {
    label(&vm.title, THEME.text.title, THEME.palette.text).slot(SlotId::Title)
}

pub(super) fn status(vm: &ViewModel) -> Node {
    label(&vm.status, THEME.text.small, THEME.palette.muted).slot(SlotId::Status)
}

pub(super) fn title_status(vm: &ViewModel) -> Node {
    column([title(vm).height(20.0), status(vm)])
}

pub(super) fn folder(vm: &ViewModel) -> Node {
    let caption = match vm.host {
        HostKind::Vr | HostKind::VrSolo => vm.tr("Reload list", "作品一覧を更新"),
        HostKind::Desktop => vm.tr("Open folder", "フォルダーを開く"),
        HostKind::Web => vm.tr("Import files", "ファイルを開く"),
    };
    button(caption).action(UiAction::OpenFolder)
}

pub(super) fn language(vm: &ViewModel) -> Node {
    button(vm.tr("日本語", "English")).action(UiAction::Language)
}

pub(super) fn reset(vm: &ViewModel) -> Node {
    button(vm.tr("Reset", "初期値"))
        .style(ButtonStyle::Ghost)
        .action(UiAction::Reset)
}

pub(super) fn enabled(vm: &ViewModel) -> Node {
    toggle(vm.tr("Mod enabled", "Mod 有効"), vm.enabled).action(UiAction::Enabled)
}

pub(super) fn preview(vm: &ViewModel) -> Node {
    let s = &THEME.space;
    let swing = row([
        button(TempoChange::Slower.caption(vm.language))
            .grow(0.85)
            .control_text_size(THEME.text.small)
            .action(UiAction::Tempo(TempoChange::Slower)),
        button(vm.playback)
            .grow(0.95)
            .control_text_size(THEME.text.small)
            .style(ButtonStyle::Primary)
            .action(UiAction::SwingPlayback),
        button(TempoChange::Faster.caption(vm.language))
            .grow(0.85)
            .control_text_size(THEME.text.small)
            .action(UiAction::Tempo(TempoChange::Faster)),
        label(&vm.tempo, THEME.text.small, THEME.palette.accent)
            .grow(0.85)
            .slot(SlotId::TempoLabel),
        button(vm.tr("Reset view", "視点リセット"))
            .grow(1.5)
            .control_text_size(THEME.text.small)
            .action(UiAction::ResetPreviewView),
    ])
    .gap(s.xs)
    .height(36.0);
    let mut content = Vec::new();
    let mut field = field(SlotId::Preview).below(SlotId::FileMenu);
    if vm.page.uses_studio() {
        content.push(source::preview_controls(vm));
        field = field.children([
            source::preview_modes(vm),
            slot(SlotId::SourcePreviewContent),
        ]);
    }
    // The host composites the 3D preview over the UI.
    content.extend([field, swing]);
    panel(content)
        .slot(SlotId::PreviewPanel)
        .padding_xy(s.md, s.sm)
        .gap(s.xs)
        .slant(THEME.slant.editor)
}

pub(super) fn tabs(vm: &ViewModel, pages: &[Page]) -> Node {
    let s = &THEME.space;
    let tabs = pages.iter().map(|&page| {
        folder_tab(page.caption(vm.language), vm.page == page)
            .grow(match page {
                Page::Adjustments => 1.38,
                Page::Ai => 0.65,
                _ => 1.0,
            })
            .action(UiAction::Page(page))
    });
    let content = match vm.page {
        Page::Sabers => sabers::list(vm),
        Page::Adjustments => adjustments::list(vm),
        Page::Events => events::list(vm),
        Page::Source => source::body(vm),
        Page::Ai => ai::body(vm),
    };
    panel([folder_tabs(tabs, content)])
        .slot(SlotId::TabsPanel)
        .padding_xy(s.md, s.sm)
        .slant(THEME.slant.editor)
}
