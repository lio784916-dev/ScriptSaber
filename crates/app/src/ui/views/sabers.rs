use super::{Node, SlotId, UiAction, ViewModel};
use scriptsaber_ui::{
    engine::*,
    theme::{ButtonStyle, THEME},
};

pub(super) fn list(vm: &ViewModel) -> Node {
    scroll_list(
        SlotId::RowsList,
        vm.rows_scroll,
        59.0,
        vm.catalog.iter().enumerate().map(|(i, item)| {
            column([
                label(&item.title, THEME.text.body, THEME.palette.text).height(25.0),
                label(&item.subtitle, THEME.text.subtitle, THEME.palette.muted),
            ])
            .padding_xy(THEME.space.md, THEME.space.xs)
            .style(ButtonStyle::Secondary)
            .selected(item.selected)
            .action(UiAction::Catalog(i))
            .tip(format!("{}\n{}", item.title, item.subtitle))
        }),
    )
}
