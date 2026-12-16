use super::{
    DisplayMode, Node, Page, SlotId, TempoChange, UiAction, ViewModel, adjustments, ai, events,
    sabers, source,
};
use scriptsaber_preview::HandSelection;
use scriptsaber_preview::HostKind;
use scriptsaber_preview::uses_world_preview;

use scriptsaber_ui::{
    engine::*,
    painter::Align,
    theme::{ButtonStyle, THEME},
};

pub fn workspace_view(vm: &ViewModel) -> (Node, Option<Node>) {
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
    let main = row([left, tabs(vm).grow(52.0)])
        .padding(s.md + 2.0)
        .gap(s.md + 2.0);
    let overlay = vm.file_menu.then(|| file_menu(vm));
    (main, overlay)
}

pub fn capture_view() -> Node {
    field(SlotId::Preview, THEME.palette.preview_bg)
        .slant(0.0)
        .children([slot(SlotId::SourcePreviewContent)])
}

fn file_menu(vm: &ViewModel) -> Node {
    let s = &THEME.space;
    let mut items = vec![folder(vm)];
    if vm.host != HostKind::Web {
        items.push(language(vm));
    }
    items.extend([
        reset(vm),
        button(vm.tr("Export session TOML", "セッション TOML を出力"))
            .action(UiAction::ExportSession),
        button(vm.tr("Import session TOML", "セッション TOML を読込"))
            .action(UiAction::ImportSession)
            .disabled(vm.saving),
    ]);
    let height = if vm.host == HostKind::Web {
        168.0
    } else {
        208.0
    };
    let menu = panel(items)
        .width(250.0)
        .height(height)
        .gap(s.xs)
        .padding_xy(s.lg, s.sm)
        .slot(SlotId::FileMenu)
        .action(UiAction::MenuBackground);
    column([spacer().height(42.0), stack([menu]).height(height)]).padding(s.md + 2.0)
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
    let swing_text = match vm.host {
        HostKind::VrSolo => 10.5,
        HostKind::Vr => THEME.text.small,
        HostKind::Desktop | HostKind::Web => 11.0,
    };
    let tempo_text = if vm.host == HostKind::VrSolo {
        swing_text
    } else {
        THEME.text.small
    };
    let vr = uses_world_preview(vm.host);
    let mut controls = vec![
        button(vm.language.text("Slower", "遅く"))
            .grow(0.85)
            .control_text_size(swing_text)
            .action(UiAction::Tempo(TempoChange::Slower)),
        button(vm.playback)
            .grow(0.95)
            .control_text_size(swing_text)
            .style(ButtonStyle::Primary)
            .action(UiAction::SwingPlayback),
        button(vm.language.text("Faster", "速く"))
            .grow(0.85)
            .control_text_size(swing_text)
            .action(UiAction::Tempo(TempoChange::Faster)),
        label(&vm.tempo, tempo_text, THEME.palette.accent)
            .grow(0.85)
            .slot(SlotId::TempoLabel),
        button(match vm.preview_hand {
            HandSelection::Both => vm.tr("Both", "両手"),
            HandSelection::Right => vm.tr("Right", "右"),
            HandSelection::Left => vm.tr("Left", "左"),
        })
        .grow(if vr { 0.85 } else { 1.05 })
        .control_text_size(swing_text)
        .action(UiAction::CyclePreviewHand),
    ];
    if !vr {
        controls.push(
            button(vm.tr("Marks", "目印"))
                .grow(0.75)
                .selected(vm.preview_marks)
                .disabled(
                    vm.source
                        .as_ref()
                        .is_some_and(|source| source.display != DisplayMode::Preview),
                )
                .control_text_size(swing_text)
                .action(UiAction::TogglePreviewMarks),
        );
    }
    controls.push(
        button(vm.tr("Reset view", "視点リセット"))
            .grow(if vr { 1.5 } else { 1.37 })
            .control_text_size(swing_text)
            .action(UiAction::ResetPreviewView),
    );
    let swing = row(controls).gap(if vr { s.xs } else { 2.0 }).height(36.0);
    let mut content = Vec::new();
    let mut field = field(SlotId::Preview, THEME.palette.preview_bg).below(SlotId::FileMenu);
    if vm.page.uses_studio() {
        content.push(source::preview_controls(vm));
        let mut surface = slot(SlotId::SourcePreviewContent);
        if vr
            && vm
                .source
                .as_ref()
                .is_some_and(|source| source.display == DisplayMode::Preview)
        {
            surface = surface.children(view_controls(vm, false));
        }
        field = field.children([source::preview_modes(vm), surface]);
    } else if vr {
        field = field.children(view_controls(vm, true));
    }
    content.push(field);
    if vm.host == HostKind::Vr {
        content.push(
            row([
                segmented([
                    segment(vm.tr("Handheld", "手持ち"), vm.preview_handheld)
                        .action(UiAction::PreviewHandheld(true)),
                    segment(vm.tr("Pointer", "ポインター"), !vm.preview_handheld)
                        .action(UiAction::PreviewHandheld(false)),
                ])
                .width(232.0),
                label(
                    vm.tr("Swing to try the trails", "振ってトレイルを確認"),
                    THEME.text.small,
                    THEME.palette.muted,
                ),
            ])
            .gap(s.md)
            .height(36.0),
        );
    }
    content.push(swing);
    panel(content)
        .slot(SlotId::PreviewPanel)
        .padding_xy(s.md, s.sm)
        .gap(s.xs)
        .slant(THEME.slant.editor)
}

fn view_controls(vm: &ViewModel, show_mode: bool) -> Vec<Node> {
    let mut controls = vec![spacer()];
    if show_mode {
        controls.push(
            label(
                vm.tr("3D preview", "3D 表示"),
                THEME.text.subtitle,
                THEME.palette.text,
            )
            .align_x(Align::Center)
            .height(24.0),
        );
    }
    let text_size = if vm.host == HostKind::VrSolo {
        11.0
    } else {
        THEME.text.control
    };
    controls.push(
        label(
            vm.tr(
                "Right stick left/right to rotate",
                "右スティック 左右で回転",
            ),
            text_size,
            THEME.palette.muted,
        )
        .align_x(Align::Center)
        .height(22.0),
    );
    controls.push(
        label(
            vm.tr("Right stick up/down to zoom", "右スティック 上下で拡大縮小"),
            text_size,
            THEME.palette.muted,
        )
        .align_x(Align::Center)
        .height(22.0),
    );
    controls.push(spacer());
    controls
}

pub(super) fn tabs(vm: &ViewModel) -> Node {
    let s = &THEME.space;
    let tabs = Page::ALL
        .into_iter()
        .filter(|&page| page.for_host(vm.host) == page)
        .map(|page| {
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
