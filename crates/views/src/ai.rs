use super::{AiAction, Node, SlotId, UiAction, ViewModel};
use scriptsaber_preview::HostKind;

use scriptsaber_ui::{
    engine::*,
    theme::{ButtonStyle, THEME},
};

pub(super) fn body(vm: &ViewModel) -> Node {
    let view = if vm.ai_agent { agent(vm) } else { chat(vm) };
    if vm.host != HostKind::Desktop {
        return view;
    }
    column([
        segmented([
            segment(vm.tr("Chat AI", "チャット AI"), !vm.ai_agent)
                .action(UiAction::Ai(AiAction::Chat)),
            segment(vm.tr("Agent AI", "エージェント AI"), vm.ai_agent)
                .action(UiAction::Ai(AiAction::Agent)),
        ])
        .height(34.0),
        view,
    ])
    .gap(THEME.space.sm)
}

fn chat(vm: &ViewModel) -> Node {
    use AiAction::*;
    column([
        group(
            vm.tr("1. Start", "1. はじめに"),
            [
                button(vm.tr("Copy AI guide", "AI 向け説明をコピー"))
                    .action(UiAction::Ai(CopyGuide))
                    .height(32.0),
                label(
                    vm.tr(
                        "Paste once at the start of a chat",
                        "会話の最初に 1 回チャットへ貼ってください",
                    ),
                    THEME.text.small,
                    THEME.palette.muted,
                )
                .height(22.0),
            ],
        )
        .height(92.0),
        group(
            vm.tr("2. Run AI command", "2. AI コマンドを実行"),
            [
                field(SlotId::AiCommand, THEME.palette.field).action(UiAction::Ai(Command)),
                row([
                    button(vm.tr("Paste & Run", "貼り付けて実行"))
                        .style(ButtonStyle::Primary)
                        .action(UiAction::Ai(PasteRun))
                        .grow(1.9),
                    button(vm.tr("Run", "実行")).action(UiAction::Ai(Run)),
                    button(vm.tr("Clear", "クリア")).action(UiAction::Ai(Clear)),
                ])
                .gap(THEME.space.xs)
                .height(34.0),
            ],
        ),
        group(
            vm.tr("3. Result (auto-copied)", "3. 実行結果（自動コピー）"),
            [
                field(SlotId::AiResult, THEME.palette.field),
                button(vm.tr("Copy result", "結果をコピー"))
                    .action(UiAction::Ai(CopyResult))
                    .disabled(!vm.ai_has_result)
                    .height(34.0),
            ],
        ),
    ])
    .gap(THEME.space.sm)
}

fn agent(vm: &ViewModel) -> Node {
    column([
        group(
            vm.tr("Request (optional)", "やりたいこと（任意）"),
            [field(SlotId::AiRequest, THEME.palette.field)
                .action(UiAction::Ai(AiAction::Request))
                .height(34.0)],
        )
        .height(68.0),
        group(
            vm.tr("Agent prompt", "エージェントへの依頼文"),
            [
                field(SlotId::AiPrompt, THEME.palette.field),
                button(vm.tr("Copy prompt", "依頼文をコピー"))
                    .style(ButtonStyle::Primary)
                    .action(UiAction::Ai(AiAction::CopyPrompt))
                    .height(34.0),
            ],
        )
        .grow(1.35),
        group(
            vm.tr("Recent agent activity", "エージェントの実行履歴"),
            [field(SlotId::AiActivity, THEME.palette.field)],
        ),
    ])
    .gap(THEME.space.sm)
}
