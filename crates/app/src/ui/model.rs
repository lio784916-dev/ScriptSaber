use scriptsaber_abi::{HostKind, Pane};
use scriptsaber_authoring::Swing;
use scriptsaber_model::{Dimension, FRAME_EVENT_COMBO, SaberAdjustments};
use scriptsaber_preview::rgb;

use scriptsaber_ui::{
    engine::{PointerState, ResolvedLayout},
    painter::{Painter, Rect, UiMesh},
};

use super::{
    Layout,
    views::{self, DisplayMode, Page, SlotId, StudioAction, UiAction},
};
use crate::{
    App,
    settings::Language,
    studio::Studio,
    widgets::{Adjustment, Widget},
};

pub(crate) struct ViewModel {
    pub host: HostKind,
    pub page: Page,
    pub language: Language,
    pub title: String,
    pub status: String,
    pub playback: &'static str,
    pub tempo: String,
    pub preview_hand: scriptsaber_preview::HandSelection,
    pub preview_handheld: bool,
    pub file_menu: bool,
    pub enabled: bool,
    pub rows_scroll: f32,
    pub catalog: Vec<CatalogItem>,
    pub adjustments: Vec<AdjustmentRow>,
    pub events: Vec<EventRow>,
    pub trial_combo: Option<u32>,
    pub source: Option<SourceView>,
    pub saving: bool,
    pub ai_agent: bool,
    pub ai_has_result: bool,
}

pub(crate) struct CatalogItem {
    pub title: String,
    pub subtitle: String,
    pub selected: bool,
}

pub(crate) enum AdjustmentRow {
    Caption(String),
    Slider {
        label: String,
        value: String,
        amount: f32,
        reset: Option<bool>,
    },
    Toggle {
        label: String,
        checked: bool,
        swatch: Option<u32>,
    },
}

pub(crate) struct EventRow {
    pub index: usize,
    pub label: String,
    pub enabled: bool,
}

pub(crate) struct SourceView {
    pub display: DisplayMode,
    pub available_modes: [bool; DisplayMode::ALL.len()],
    pub section_plane: Option<scriptsaber_lang::SectionPlane>,
    pub step: String,
    pub isolated: bool,
    pub status: String,
    pub status_color: u32,
    pub shortcuts: Vec<&'static str>,
    pub detail_heading: String,
    pub detail_color: u32,
    pub detail_scroll: f32,
    pub details: Vec<DetailItem>,
}

pub(crate) struct DetailItem {
    pub action: StudioAction,
    pub label: String,
    pub selected: bool,
}

impl ViewModel {
    pub fn tr(&self, en: &'static str, ja: &'static str) -> &'static str {
        self.language.text(en, ja)
    }

    fn new(app: &App, pane: Pane, page: Page) -> Self {
        let language = app.settings.language;
        let tr = |en, ja| language.text(en, ja);
        let studio = app.studio.as_ref().filter(|_| page.uses_studio());
        let entry = app
            .catalog
            .index(&app.settings.selected)
            .map(|index| &app.catalog.entries[index]);
        let name = studio
            .and_then(Studio::standalone_name)
            .or_else(|| entry.map(|entry| entry.title()));
        let vr = matches!(app.host, HostKind::Vr | HostKind::VrSolo);
        let title = match name {
            Some(name) if !vr => format!("ScriptSaber · {name}"),
            name => name.unwrap_or("ScriptSaber").to_owned(),
        };
        let studio_status = studio
            .filter(|_| app.host == HostKind::Vr)
            .map_or("", Studio::status_text);
        let status = if !studio_status.is_empty() {
            studio_status
        } else if !app.status.is_empty() {
            &app.status
        } else if entry.is_some_and(|entry| entry.invalid.is_some()) {
            tr("Source error", "ソースエラー")
        } else {
            ""
        };
        let adjusted = app
            .parent
            .as_ref()
            .is_some_and(|work| app.adjusted.contains_key(&work.content_id));
        let status = if adjusted && status.is_empty() {
            tr("Adjusted", "調整済み").to_owned()
        } else if adjusted && vr {
            format!("{} · {status}", tr("Adjusted", "調整済み"))
        } else {
            status.to_owned()
        };
        let mut model = Self {
            host: app.host,
            page,
            language,
            title,
            status,
            playback: if app.swing == Swing::Stopped {
                tr("Play", "再生")
            } else {
                tr("Stop", "停止")
            },
            preview_hand: app.preview_hand,
            preview_handheld: app.preview_handheld,
            tempo: tempo_label(app.swing.bpm().unwrap_or(app.settings.swing_bpm)),
            file_menu: app.file_menu_open
                && pane == Pane::Main
                && page == app.page.for_host(app.host),
            enabled: app.settings.enabled,
            rows_scroll: app.scroll[page as usize],
            catalog: Vec::new(),
            adjustments: Vec::new(),
            events: Vec::new(),
            trial_combo: None,
            source: studio.map(|studio| {
                studio.view_model(
                    language,
                    app.host,
                    page == Page::Source && pane == app.catalog_pane(),
                )
            }),
            saving: app.source_is_saving(),
            ai_agent: app.ai.is_agent(app.host),
            ai_has_result: app.ai.has_result(),
        };
        if pane == app.catalog_pane() {
            match page {
                Page::Sabers => {
                    model.catalog = app
                        .catalog
                        .entries
                        .iter()
                        .enumerate()
                        .map(|(index, entry)| {
                            let mut subtitle = if entry.title.is_empty() && entry.author.is_empty()
                            {
                                if entry.builtin {
                                    tr("Built-in", "内蔵")
                                } else {
                                    tr("External file", "外部ファイル")
                                }
                                .to_owned()
                            } else if entry.author.is_empty() {
                                entry.display_name().to_owned()
                            } else {
                                format!("{} · {}", entry.author, entry.display_name())
                            };
                            if app.adjusted.contains_key(&entry.content_id) {
                                subtitle = format!("{} · {subtitle}", tr("Adjusted", "調整済み"));
                            }
                            CatalogItem {
                                title: entry.title().to_owned(),
                                subtitle,
                                selected: app.settings.selected == entry.id
                                    || app.catalog_focus == Some(index),
                            }
                        })
                        .collect();
                }
                Page::Adjustments => {
                    let values = app
                        .assembly
                        .work
                        .as_ref()
                        .map_or_else(SaberAdjustments::default, |work| {
                            work.definition.adjustments()
                        });
                    model.adjustments = app
                        .widgets()
                        .into_iter()
                        .map(|row| {
                            let label = row.label;
                            match row.widget {
                                Widget::Caption => AdjustmentRow::Caption(label),
                                Widget::Slider {
                                    adjustment,
                                    value,
                                    default,
                                    range: [min, max],
                                    dimension,
                                    ..
                                } => {
                                    let amount = if max > min {
                                        ((value - min) / (max - min)) as f32
                                    } else {
                                        0.0
                                    };
                                    let reset = default.map(|default| value != default);
                                    let value = if matches!(adjustment, Adjustment::Color(_)) {
                                        format!("{value:.0}")
                                    } else {
                                        display_value(value, dimension)
                                    };
                                    AdjustmentRow::Slider {
                                        label,
                                        value,
                                        amount: amount.clamp(0.0, 1.0),
                                        reset,
                                    }
                                }
                                Widget::TrailVisible => AdjustmentRow::Toggle {
                                    label,
                                    checked: values.show_trail,
                                    swatch: None,
                                },
                                Widget::TrailColor => AdjustmentRow::Toggle {
                                    label,
                                    checked: values.trail_color.is_some(),
                                    swatch: values.trail_color.map(rgb),
                                },
                                Widget::Event(_) => unreachable!("event outside Events page"),
                            }
                        })
                        .collect();
                }
                Page::Events => {
                    model.trial_combo = (app.assembly.event_kinds() & FRAME_EVENT_COMBO != 0)
                        .then(|| app.assembly.trial_combo());
                    model.events = app
                        .widgets()
                        .into_iter()
                        .filter_map(|row| {
                            let Widget::Event(index) = row.widget else {
                                return None;
                            };
                            Some(EventRow {
                                index,
                                label: row.label,
                                enabled: app.settings.events[index],
                            })
                        })
                        .collect();
                }
                Page::Source | Page::Ai => {}
            }
        }
        model
    }
}

fn display_value(value: f64, dimension: Option<Dimension>) -> String {
    match dimension {
        None => format!("{value:.0}%"),
        Some(Dimension::Length) => format!("{:.2} mm", value * 1000.0),
        Some(Dimension::Angle) => format!("{value:.2}°"),
        Some(Dimension::Time) => format!("{:.2} ms", value * 1000.0),
        Some(Dimension::Speed) => format!("{value:.2} m/s"),
        Some(Dimension::Scalar) => format!("{value:.3}"),
    }
}

impl App {
    pub(crate) fn layout(&self, pane: Pane) -> Layout {
        self.layout_for_page(pane, self.page)
    }

    pub(crate) fn layout_for_page(&self, pane: Pane, page: Page) -> Layout {
        if pane == Pane::Main
            && let Some(size) = self.capture_surface
        {
            return Layout {
                pane,
                page,
                resolved: ResolvedLayout::new(
                    views::capture_view(),
                    None,
                    crate::ai::capture_rect(size),
                    |_| PointerState::Idle,
                ),
            };
        }
        let view = self.views[pane as usize];
        let viewport = Rect::new(0.0, 0.0, view.width, view.height);
        let model = ViewModel::new(self, pane, page.for_host(self.host));
        let (base, overlay) = match self.host {
            HostKind::Vr => (views::vr_pane_view(&model, pane), None),
            HostKind::VrSolo => (views::vr_solo_view(&model), None),
            HostKind::Desktop | HostKind::Web => views::workspace_view(&model),
        };
        let pointer = self.pointers[pane as usize];
        let resolved = ResolvedLayout::new(base, overlay, viewport, |action| {
            if let UiAction::Studio(action) = action {
                self.studio.as_ref().map_or(PointerState::Idle, |studio| {
                    studio.pointer_state(pane, action)
                })
            } else if pointer.captured == Some(action) {
                PointerState::Pressed
            } else if pointer.hover == Some(action) {
                PointerState::Hovered
            } else {
                PointerState::Idle
            }
        });
        Layout {
            pane,
            page: model.page,
            resolved,
        }
    }

    pub(crate) fn render(&mut self, layout: &Layout) {
        let pane = layout.pane;
        let editor_pane = self.catalog_pane();
        let catalog = pane == editor_pane && layout.page == Page::Sabers;
        let target = if catalog {
            self.pointers[pane as usize]
                .hover
                .filter(|action| matches!(action, UiAction::Catalog(_)))
                .or(self.catalog_focus.map(UiAction::Catalog))
        } else if layout.page == Page::Source && pane == editor_pane {
            self.studio
                .as_ref()
                .and_then(|studio| studio.diagnostic_target(pane))
                .map(UiAction::Studio)
        } else {
            None
        };
        let mut painter = Painter {
            mesh: UiMesh::default(),
            atlas: &mut self.atlas,
            clip: layout.viewport,
        };
        let tip = layout.paint_base(&mut painter, target);
        if pane == Pane::Main
            && let Some(grid) = self.projected_grid
        {
            grid.draw(&mut painter);
        }
        if catalog || (pane == editor_pane && layout.page == Page::Adjustments) {
            let tip = tip.or_else(|| {
                self.pointers[pane as usize]
                    .hover
                    .filter(|action| matches!(action, UiAction::ResetRow(_)))
                    .and_then(|action| layout.tip(action))
            });
            if let Some((anchor, text)) = tip {
                self.row_tip
                    .draw(&mut painter, layout.slot(SlotId::TabsPanel), anchor, text);
            } else {
                self.row_tip.reset();
            }
        }
        if layout.page.uses_studio()
            && pane != Pane::Left
            && let Some(studio) = &mut self.studio
        {
            studio.draw_slots(&mut painter, layout, self.settings.language);
            if layout.page == Page::Source && pane == editor_pane && self.capture_surface.is_none()
            {
                studio.draw_detail_tip(&mut painter, layout.slot(SlotId::SourcePanel), tip);
            }
        }
        if layout.page == Page::Ai && self.capture_surface.is_none() {
            self.ai
                .draw(&mut painter, layout, self.host, self.settings.language);
        }
        layout.paint_overlay(&mut painter);
        self.meshes[pane as usize] = painter.mesh;
    }
}

fn tempo_label(bpm: f64) -> String {
    let value = if bpm >= 10_000.0 {
        format!("{bpm:.2e}")
    } else {
        let decimal = format!("{bpm:.2}");
        decimal
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    format!("{value} BPM")
}
