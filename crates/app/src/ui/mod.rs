use scriptsaber_abi::Pane;
mod model;
pub(crate) mod views;

use std::ops::Deref;

use scriptsaber_ui::engine::ResolvedLayout;

use views::{Page, SlotId, UiAction};

pub(crate) use model::{DetailItem, SourceView};

pub(crate) struct Layout {
    pub pane: Pane,
    pub page: Page,
    resolved: ResolvedLayout<SlotId, UiAction>,
}

impl Deref for Layout {
    type Target = ResolvedLayout<SlotId, UiAction>;

    fn deref(&self) -> &Self::Target {
        &self.resolved
    }
}
