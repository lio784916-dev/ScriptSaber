use super::{DisplayMode, SlotId, StudioAction, UiAction, ViewModel};
use crate::settings::Language;
use crate::ui::{
    engine::*,
    painter::Align,
    theme::{ButtonStyle, THEME},
};

pub(super) fn preview_controls(vm: &ViewModel) -> Node {
    use StudioAction::*;
    let s = &THEME.space;
    let steps = row([
        action(vm, StepStart, "<<"),
        action(vm, StepBack, "<"),
        action(vm, StepNext, ">"),
        action(vm, StepEnd, ">>"),
    ])
    .gap(s.xs)
    .height(28.0);
    let caption = vm.source.as_ref().map_or("—", |source| &source.step);
    group(
        vm.tr("Step execution", "ステップ実行"),
        [
            steps,
            row([
                action(vm, StepSource, caption)
                    .style(ButtonStyle::Ghost)
                    .control_text_size(THEME.text.small)
                    .align_x(Align::Left),
                toggle(
                    vm.tr("Isolate", "対象のみ"),
                    vm.source.as_ref().is_some_and(|source| source.isolated),
                )
                .width(136.0)
                .action(UiAction::Studio(IsolateStep))
                .disabled(vm.source.is_none() || vm.saving),
            ])
            .gap(s.xs)
            .height(26.0),
        ],
    )
    .height(88.0)
    .slot(SlotId::SourcePreviewControls)
}

pub(super) fn preview_modes(vm: &ViewModel) -> Node {
    let active = vm
        .source
        .as_ref()
        .map_or(DisplayMode::Preview, |source| source.display);
    let en = vm.language == Language::En;
    let modes = [
        (
            DisplayMode::Preview,
            vm.tr("3D preview", "3D 表示"),
            [84.0, 62.0],
        ),
        (
            DisplayMode::Section,
            vm.tr("XY section", "XY 断面"),
            [84.0, 62.0],
        ),
        (
            DisplayMode::Texture,
            vm.tr("Texture", "テクスチャ"),
            [62.0, 84.0],
        ),
        (
            DisplayMode::Material,
            vm.tr("Material", "材質"),
            [70.0, 44.0],
        ),
    ];
    let labels = modes.map(|(mode, caption, [en_width, ja_width])| {
        let width = if en { en_width } else { ja_width };
        let color = if mode == active {
            THEME.palette.accent
        } else {
            THEME.palette.muted
        };
        label(caption, THEME.text.small, color).width(width)
    });
    row(labels.into_iter().chain([slot(SlotId::MaterialCaption)])).height(24.0)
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
        field(SlotId::FileInput)
            .action(UiAction::Studio(File))
            .disabled(vm.saving)
            .grow(2.5),
        action(vm, Save, vm.tr("Save", "保存")).style(ButtonStyle::Primary),
        action(vm, Revert, vm.tr("Revert", "戻す")),
        new,
    ])
    .height(34.0)
    .gap(s.xs);
    column([
        toolbar,
        edit(vm),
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
                    .align_x(Align::Left)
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

fn action(vm: &ViewModel, action: StudioAction, text: &str) -> Node {
    button(text)
        .action(UiAction::Studio(action))
        .disabled(vm.source.is_none() || vm.saving)
}
