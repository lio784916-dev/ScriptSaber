use crate::{App, AppError};
use scriptsaber_abi::{HostKind, Pane};
use scriptsaber_model::{FrameContext, FrameHand, FrameNotification};
use scriptsaber_ui::Viewport;
use scriptsaber_views::Page;

impl App {
    pub fn set_host(&mut self, host: HostKind) {
        if self.host != host {
            self.host = host;
            if !self.main_view_set {
                self.views[Pane::Main as usize] = if host == HostKind::VrSolo {
                    Viewport {
                        width: 840.0,
                        height: 480.0,
                        ..Viewport::default()
                    }
                } else {
                    Viewport::default()
                };
            }
            self.inputs.clear();
            self.clear_pointer();
            self.ai.blur();
            self.set_page(self.page);
            self.update_source_focus();
            self.refit_source(self.catalog_pane());
            self.ui_dirty = true;
            self.scene_dirty = true;
        }
    }

    pub(crate) fn has_pane(&self, pane: Pane) -> bool {
        pane == Pane::Main || self.host == HostKind::Vr
    }

    pub fn set_viewport(&mut self, pane: Pane, view: Viewport) -> Result<(), AppError> {
        if !self.has_pane(pane)
            || ![view.width, view.height]
                .into_iter()
                .all(|v| (1.0..=16_384.0).contains(&v))
            || !(0.25..=8.0).contains(&view.dpi_scale)
        {
            return Err(AppError::InvalidArgument);
        }
        self.main_view_set |= pane == Pane::Main;
        let previous = &mut self.views[pane as usize];
        if *previous != view {
            *previous = view;
            self.clear_pane_pointer(pane);
            if pane == Pane::Main || pane == self.catalog_pane() {
                self.refit_source(pane);
            }
            self.scene_dirty |= pane == Pane::Main;
            self.pane_ui_dirty |= pane.flag();
        }
        Ok(())
    }

    pub(crate) fn catalog_pane(&self) -> Pane {
        if self.host == HostKind::Vr {
            Pane::Right
        } else {
            Pane::Main
        }
    }

    pub(crate) fn set_page(&mut self, page: Page) {
        let page = page.for_host(self.host);
        if self.page == page {
            return;
        }
        self.page = page;
        self.file_menu_open = false;
        self.axial_drag.cancel();
        self.pointers = Default::default();
        self.row_tip.reset();
        if let Some(studio) = &mut self.studio {
            studio.page_changed(page == Page::Source);
        }
        self.ai.blur();
        self.update_source_focus();
        self.scene_dirty = true;
        self.ui_dirty = true;
    }

    pub fn notify(&mut self, time: f64, notification: FrameNotification) -> Result<(), AppError> {
        self.assembly.notify(time, notification)?;
        self.scene_dirty = true;
        Ok(())
    }

    pub fn reset_song(&mut self) -> Result<(), AppError> {
        self.assembly.reset_song()?;
        self.scene_dirty = true;
        self.ui_dirty = true;
        Ok(())
    }

    pub fn song_time(&self) -> f64 {
        self.assembly.song_time()
    }

    pub fn song_context(&self, hand: FrameHand, time: f64, speed: f32) -> Option<FrameContext> {
        self.assembly.song_context(hand, time, speed)
    }
}
