use super::{AdjustmentRow, SlotId, UiAction, ViewModel, workspace::reset};
use crate::{
    HostKind,
    ui::{engine::*, theme::THEME},
};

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
                } => slider(label, value, *amount).action(action),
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
