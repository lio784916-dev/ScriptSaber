use super::{SlotId, UiAction, ViewModel};
use crate::ui::{engine::*, theme::THEME};

pub(super) fn list(vm: &ViewModel) -> Node {
    if vm.events.is_empty() {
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
    scroll_list(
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
    )
}
