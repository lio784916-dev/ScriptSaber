use super::{DisplayMode, SlotId, SourcePage, StudioAction, UiAction, ViewModel};
use crate::ui::{
    engine::*,
    theme::{ButtonStyle, THEME},
};

pub(super) fn preview_controls(vm: &ViewModel) -> Node {
    use StudioAction::*;
    let s = &THEME.space;
    let display = vm.source.as_ref().map(|source| source.display);
    let modes = row([
        (DisplayMode::Preview, vm.tr("3D preview", "3D 表示")),
        (DisplayMode::Section, vm.tr("XY section", "XY 断面")),
        (DisplayMode::Texture, vm.tr("Texture", "テクスチャ")),
        (DisplayMode::Material, vm.tr("Material", "材質")),
    ]
    .map(|(mode, caption)| {
        tab(caption, Some(mode) == display)
            .action(UiAction::Studio(Display(mode)))
            .disabled(vm.source.is_none() || vm.saving)
    }))
    .gap(s.xs)
    .height(32.0);
    let steps = row([
        action(vm, StepStart, vm.tr("First", "先頭")),
        action(vm, StepBack, vm.tr("Previous", "前へ")),
        action(vm, StepNext, vm.tr("Next", "次へ")),
        action(vm, StepEnd, vm.tr("Last", "末尾")),
    ])
    .gap(s.xs)
    .height(32.0);
    let caption = vm
        .source
        .as_ref()
        .map_or(vm.tr("Step —", "ステップ —"), |source| &source.step);
    column([modes, steps, action(vm, StepSource, caption).height(30.0)])
        .gap(s.xs)
        .height(102.0)
        .slot(SlotId::SourcePreviewControls)
}

pub(super) fn body(vm: &ViewModel) -> Node {
    use StudioAction::*;
    let s = &THEME.space;
    let new = button(vm.tr("New", "新規"))
        .width(78.0)
        .action(UiAction::NewSource);
    let Some(source) = &vm.source else {
        return column([
            row([spacer(), new]).height(34.0),
            label(
                vm.tr("No source loaded", "ソースが読み込まれていません"),
                THEME.text.subtitle,
                THEME.palette.muted,
            )
            .height(34.0),
        ])
        .gap(s.sm);
    };
    let toolbar = row([
        tab(vm.tr("Edit", "編集"), source.page == SourcePage::Edit)
            .action(UiAction::Studio(Page(SourcePage::Edit)))
            .disabled(vm.saving),
        tab(vm.tr("Share", "共有"), source.page == SourcePage::Share)
            .action(UiAction::Studio(Page(SourcePage::Share)))
            .disabled(vm.saving),
        action(vm, Save, vm.tr("Save", "保存")).style(ButtonStyle::Primary),
        action(vm, Revert, vm.tr("Revert", "戻す")),
        new,
    ])
    .height(34.0)
    .gap(s.xs);
    let content = match source.page {
        SourcePage::Edit => edit(vm),
        SourcePage::Share => share(vm),
    };
    column([
        toolbar,
        content,
        label(&source.status, THEME.text.small, source.status_color)
            .height(26.0)
            .slot(SlotId::StudioStatus),
    ])
    .gap(s.xs)
}

fn edit(vm: &ViewModel) -> Node {
    use StudioAction::*;
    let s = &THEME.space;
    let source = vm.source.as_ref().expect("edit form has a source model");
    let history = row([
        action(vm, Undo, vm.tr("Undo", "元に戻す")),
        action(vm, Redo, vm.tr("Redo", "やり直す")),
    ])
    .gap(s.xs)
    .height(34.0);
    let editor = column([
        field(SlotId::CodeEditor)
            .action(UiAction::Studio(Source))
            .disabled(vm.saving),
        slot(SlotId::Shortcuts)
            .hints(&source.shortcuts)
            .height(24.0),
    ])
    .grow(3.5);
    let details = column([
        label(
            &source.detail_heading,
            THEME.text.subtitle,
            source.detail_color,
        )
        .height(28.0),
        scroll_list(
            SlotId::DetailList,
            source.detail_scroll,
            32.0,
            source.details.iter().map(|item| {
                action(vm, item.action, &item.label)
                    .align_x(crate::ui::painter::Align::Left)
                    .selected(item.selected)
                    .tip(item.label.clone())
            }),
        ),
    ])
    .slot(SlotId::DetailsPanel);
    panel([history, editor, details])
        .slot(SlotId::SourcePanel)
        .padding(s.sm)
        .gap(s.xs)
        .slant(THEME.slant.editor)
}

fn share(vm: &ViewModel) -> Node {
    use StudioAction::*;
    let s = &THEME.space;
    let caption =
        |en, ja| label(vm.tr(en, ja), THEME.text.subtitle, THEME.palette.accent).height(24.0);
    panel([
        caption("Save as", "保存するファイル名"),
        field(SlotId::FileInput)
            .action(UiAction::Studio(File))
            .height(34.0)
            .disabled(vm.saving),
        caption("AI request", "AI に相談する内容"),
        field(SlotId::RequestInput)
            .action(UiAction::Studio(Request))
            .height(34.0)
            .disabled(vm.saving),
        row([
            action(
                vm,
                CopyPrompt,
                vm.tr("Copy source prompt", "本文の依頼をコピー"),
            ),
            action(
                vm,
                CopyCommandPrompt,
                vm.tr("Copy command prompt", "コマンドの依頼をコピー"),
            ),
        ])
        .gap(s.xs)
        .height(34.0),
        row([
            action(
                vm,
                PasteSource,
                vm.tr("Paste source reply", "本文の回答を貼り付け"),
            ),
            action(
                vm,
                PasteCommands,
                vm.tr("Paste command reply", "コマンドの回答を貼り付け"),
            ),
        ])
        .gap(s.xs)
        .height(34.0),
        divider(),
        caption("Session sharing", "セッション共有"),
        row([
            action(
                vm,
                CopySession,
                vm.tr("Export session TOML", "セッション TOML を出力"),
            ),
            action(
                vm,
                ImportSession,
                vm.tr("Import session TOML", "セッション TOML を読込"),
            ),
        ])
        .gap(s.xs)
        .height(34.0),
    ])
    .slot(SlotId::SharePanel)
    .padding(s.md)
    .gap(s.xs)
}

fn action(vm: &ViewModel, action: StudioAction, text: &str) -> Node {
    button(text)
        .action(UiAction::Studio(action))
        .disabled(vm.source.is_none() || vm.saving)
}
