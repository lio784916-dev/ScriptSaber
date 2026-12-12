use super::{Node, SlotId, UiAction, ViewModel};
use scriptsaber_ui::{engine::*, theme::THEME};

pub(super) fn list(vm: &ViewModel) -> Node {
    if vm.events.is_empty() && vm.trial_combo.is_none() {
        return scroll_list(
            SlotId::RowsList,
            0.0,
            42.0,
            [label(
                vm.tr(
                    "This saber has no event effects",
                    "このセイバーにはイベントの演出がありません",
                ),
                THEME.text.subtitle,
                THEME.palette.muted,
            )],
        );
    }
    let events = scroll_list(
        SlotId::RowsList,
        vm.rows_scroll,
        42.0,
        vm.events.iter().enumerate().map(|(i, event)| {
            row([
                toggle(&event.label, event.enabled).action(UiAction::Edit(i)),
                button(vm.tr("Trial fire", "試射"))
                    .width(104.0)
                    .action(UiAction::Trial(event.index)),
            ])
            .gap(THEME.space.xs)
        }),
    );
    let Some(combo) = vm.trial_combo else {
        return events;
    };
    let caption = vm.tr("Combo", "コンボ");
    let controls = row([
        (0, "0"),
        (-10, "-10"),
        (-1, "-1"),
        (1, "+1"),
        (10, "+10"),
        (100, "+100"),
    ]
    .map(|(delta, text)| button(text).action(UiAction::TrialCombo(delta))))
    .height(36.0)
    .gap(THEME.space.xs);
    column([
        label(
            format!("{caption}: {combo}"),
            THEME.text.subtitle,
            THEME.palette.text,
        )
        .height(28.0),
        controls,
        events,
    ])
    .gap(THEME.space.xs)
}
