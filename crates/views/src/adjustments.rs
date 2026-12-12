use super::{AdjustmentRow, Node, SlotId, UiAction, ViewModel, workspace::reset};
use scriptsaber_preview::HostKind;

use scriptsaber_ui::{engine::*, theme::THEME};

pub(super) fn list(vm: &ViewModel) -> Node {
    let list = scroll_list(
        SlotId::RowsList,
        vm.rows_scroll,
        42.0,
        vm.adjustments.iter().enumerate().map(|(i, item)| {
            let action = UiAction::Edit(i);
            match item {
                AdjustmentRow::Caption(text) => column([
                    label(text, THEME.text.subtitle, THEME.palette.accent),
                    divider(),
                ])
                .padding_xy(THEME.space.xs, THEME.space.xs),
                AdjustmentRow::Slider {
                    label,
                    value,
                    amount,
                    reset,
                } => {
                    let track = slider(label, value, *amount).action(action);
                    if let Some(enabled) = reset {
                        let reset = button("←")
                            .action(UiAction::ResetRow(i))
                            .slant(0.0)
                            .disabled(!enabled)
                            .tip(vm.tr("Reset to default", "初期値に戻す").to_owned());
                        row([column([reset]).width(34.0).padding_xy(0.0, 2.0), track])
                            .gap(THEME.space.xs)
                    } else {
                        track
                    }
                }
                AdjustmentRow::Toggle {
                    label,
                    checked,
                    swatch,
                } => {
                    let switch = toggle(label, *checked).action(action);
                    if let Some(color) = swatch {
                        row([switch, color_swatch(*color).width(36.0)]).gap(THEME.space.xs)
                    } else {
                        switch
                    }
                }
            }
        }),
    );
    if vm.host == HostKind::VrSolo {
        list
    } else {
        column([reset(vm).height(32.0), list]).gap(THEME.space.sm)
    }
}
