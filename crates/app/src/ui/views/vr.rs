use super::{Node, Page, ViewModel, workspace::*};
use scriptsaber_abi::Pane;

use scriptsaber_ui::{engine::*, theme::THEME};

pub(crate) fn vr_pane_view(vm: &ViewModel, pane: Pane) -> Node {
    let s = &THEME.space;
    let content = match pane {
        Pane::Left => column([
            enabled(vm).height(36.0),
            reset(vm).height(36.0),
            folder(vm).height(36.0),
            language(vm).height(36.0),
            title_status(vm).height(48.0),
        ])
        .gap(s.sm),
        Pane::Main => preview(vm),
        Pane::Right => tabs(vm, &Page::ALL[..4]),
    };
    column([content]).padding(s.md + 2.0)
}

pub(crate) fn vr_solo_view(vm: &ViewModel) -> Node {
    let s = &THEME.space;
    let header = row([
        enabled(vm).width(176.0),
        reset(vm).width(108.0),
        title(vm),
        status(vm).grow(1.2),
    ])
    .height(36.0)
    .gap(s.sm);
    let body = row([
        preview(vm).grow(48.0),
        tabs(vm, &[Page::Sabers, Page::Adjustments, Page::Events]).grow(52.0),
    ])
    .gap(s.md + 2.0);
    column([header, body]).padding(s.md + 2.0).gap(s.md)
}
