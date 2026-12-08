mod engine;
mod model;
mod painter;
pub(crate) mod theme;
pub(crate) mod views;

pub(crate) use engine::{Interaction, ResolvedLayout};
pub(crate) use model::{DetailItem, SourceView};
pub use painter::{NO_ATLAS_PAGE, UI_PANEL, UI_SDF, UI_SOLID, UiDrawBatch, UiMesh, UiVertex};
pub(crate) use painter::{Painter, Rect, TextTip, ellipsize};

#[cfg(test)]
pub(crate) use painter::rgba;

use crate::HostKind;

/// Viewport dimensions in host pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
    pub dpi_scale: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            width: 960.0,
            height: 600.0,
            dpi_scale: 1.0,
        }
    }
}

impl Viewport {
    pub(crate) fn for_host(host: HostKind) -> Self {
        if host == HostKind::VrSolo {
            Self {
                width: 840.0,
                height: 480.0,
                ..Self::default()
            }
        } else {
            Self::default()
        }
    }
}
