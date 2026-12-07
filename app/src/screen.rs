use crate::{
    App, HostKind,
    catalog::STOCK,
    editor::{Editor, FONT_SIZE},
    layout::{Control, Layout, Page},
    render_data::rgb,
    settings::{Adjustments, Language},
    ui::{Painter, Rect, UiMesh, rgba},
};
use scriptsaber_core::{Dimension, ParameterDefinition};

const BACKGROUND: u32 = rgba(0x101720);
const PANEL: u32 = rgba(0x1c2632);
const FIELD: u32 = rgba(0x0c1219);
const BUTTON: u32 = rgba(0x34465b);
const HOVER: u32 = rgba(0x465e75);
const ACTIVE: u32 = rgba(0x36688a);
const ACCENT: u32 = rgba(0x8dd2fa);
const TEXT: u32 = rgba(0xf1f6fb);
const MUTED: u32 = rgba(0xb5c5d4);
const PRESSED: u32 = rgba(0x253648);
pub(crate) const SUBTITLE_SIZE: f32 = 16.5;
pub(crate) const VALUE_SIZE: f32 = 13.5;

#[derive(Clone, Copy)]
pub(crate) enum Adjustment {
    Thickness,
    Length,
    TrailLength,
    TrailOpacity,
    Color(usize),
    Parameter(usize),
}

pub(crate) enum Widget {
    Caption,
    Slider {
        adjustment: Adjustment,
        value: f64,
        range: [f64; 2],
        step: f64,
        dimension: Option<Dimension>,
    },
    TrailVisible,
    TrailColor,
    Event(usize),
}

pub(crate) struct Row {
    pub label: String,
    pub widget: Widget,
}

impl Row {
    fn new(label: &str, widget: Widget) -> Self {
        Self {
            label: label.to_owned(),
            widget,
        }
    }
    fn slider(label: &str, adjustment: Adjustment, value: u16, min: f64, max: f64) -> Self {
        Self::new(
            label,
            Widget::Slider {
                adjustment,
                value: value.into(),
                range: [min, max],
                step: 1.0,
                dimension: None,
            },
        )
    }
    fn parameter(index: usize, parameter: &ParameterDefinition, settings: &Adjustments) -> Self {
        Self::new(
            &parameter.label,
            Widget::Slider {
                adjustment: Adjustment::Parameter(index),
                value: settings
                    .parameters
                    .get(&parameter.name)
                    .copied()
                    .unwrap_or(parameter.default),
                range: [parameter.min, parameter.max],
                step: parameter.step,
                dimension: Some(parameter.dimension),
            },
        )
    }
}

impl App {
    pub(crate) fn widgets(&self) -> Vec<Row> {
        let lang = self.settings.language;
        let tr = |en, ja| lang.text(en, ja);
        match self.page {
            Page::Sabers => return Vec::new(),
            Page::Events => {
                return [
                    tr("Note cut", "成功カット"),
                    tr("Wrong direction", "方向違い"),
                    tr("Wrong hand", "手違い"),
                    tr("Bomb cut", "ボム切断"),
                    tr("Full combo", "フルコンボ成立"),
                ]
                .into_iter()
                .enumerate()
                .map(|(index, label)| Row::new(label, Widget::Event(index)))
                .collect();
            }
            Page::Adjustments => {}
        }
        let mut rows = Vec::new();
        let key = self.adjustment_key();
        let defaults = Adjustments::default();
        let values = key
            .and_then(|key| self.settings.adjustments.get(key))
            .unwrap_or(&defaults);
        if key.is_some() {
            rows.push(Row::new(
                tr("Common adjustments", "共通調整"),
                Widget::Caption,
            ));
            rows.push(Row::slider(
                tr("Thickness", "太さ"),
                Adjustment::Thickness,
                values.thickness,
                50.0,
                200.0,
            ));
            rows.push(Row::slider(
                tr("Length", "長さ"),
                Adjustment::Length,
                values.length,
                50.0,
                200.0,
            ));
        }
        for (slot, part) in [tr("Blade", "刃"), tr("Grip", "柄"), tr("Trail", "軌跡")]
            .into_iter()
            .enumerate()
        {
            let id = &self.settings.parts[slot];
            let title = if id == STOCK {
                tr("Stock", "標準")
            } else {
                self.catalog
                    .index(id)
                    .map_or(id.as_str(), |index| self.catalog.entries[index].title())
            };
            rows.push(Row {
                label: format!("{part}  {title}"),
                widget: Widget::Caption,
            });
        }
        if let Some(key) = key {
            let edits_trail = self.settings.parts[2] == STOCK && key == STOCK
                || self.works[2]
                    .as_ref()
                    .is_some_and(|work| work.content_id == key);
            if edits_trail {
                rows.extend([
                    Row::slider(
                        tr("Trail length", "残像時間"),
                        Adjustment::TrailLength,
                        values.trail_length,
                        50.0,
                        200.0,
                    ),
                    Row::slider(
                        tr("Trail opacity", "軌跡の不透明度"),
                        Adjustment::TrailOpacity,
                        values.trail_opacity,
                        0.0,
                        200.0,
                    ),
                    Row::new(tr("Show trail", "軌跡を表示"), Widget::TrailVisible),
                    Row::new(tr("Trail color", "軌跡の色"), Widget::TrailColor),
                ]);
                if let Some(color) = values.trail_color {
                    rows.extend(
                        [tr("Red", "赤"), tr("Green", "緑"), tr("Blue", "青")]
                            .into_iter()
                            .enumerate()
                            .map(|(channel, label)| {
                                Row::slider(
                                    label,
                                    Adjustment::Color(channel),
                                    u16::from(color[channel]),
                                    0.0,
                                    255.0,
                                )
                            }),
                    );
                }
            }
            if let Some(work) = &self.works[self.adjustment_slot()]
                && !work.default.parameters().is_empty()
            {
                rows.push(Row::new(
                    tr("Author parameters", "作者パラメーター"),
                    Widget::Caption,
                ));
                rows.extend(
                    work.default
                        .parameters()
                        .iter()
                        .enumerate()
                        .map(|(index, p)| Row::parameter(index, p, values)),
                );
            }
        }
        rows
    }

    pub(crate) fn render(&mut self, layout: &Layout, widgets: &[Row]) {
        let lang = self.settings.language;
        let tr = |en, ja| lang.text(en, ja);
        let defaults = Adjustments::default();
        let values = self
            .adjustment_key()
            .and_then(|key| self.settings.adjustments.get(key))
            .unwrap_or(&defaults);
        let adjustment_slot = self.adjustment_slot();
        let count = self.row_count(widgets.len());
        let mut painter = Painter {
            mesh: UiMesh::default(),
            atlas: &mut self.atlas,
            clip: layout.viewport,
        };
        painter.fill(layout.viewport, BACKGROUND);
        painter.fill(layout.tabs_panel, PANEL);
        painter.fill(layout.preview_panel, PANEL);
        painter.fill(layout.preview, FIELD);
        label(&mut painter, layout.title, "ScriptSaber", TEXT);
        painter.label(&self.status, layout.status, 4.0, SUBTITLE_SIZE, MUTED);
        let color = |control| control_color(self.hover, self.captured, control);
        for &(control, rect) in &layout.controls {
            if control == Control::Label {
                draw_editor(
                    &mut painter,
                    rect,
                    &self.editor,
                    self.text_focused,
                    control_caption(control, lang, self.host),
                );
                continue;
            }
            let active = match control {
                Control::Page(page) => layout.page == page,
                Control::Target(target) => self.target == target,
                _ => false,
            };
            button(
                &mut painter,
                rect,
                control_caption(control, lang, self.host),
                if active { ACTIVE } else { color(control) },
            );
        }
        if layout.page == Page::Adjustments {
            painter.label(
                &self.swing.tempo_label(lang),
                layout.tempo_label,
                4.0,
                VALUE_SIZE,
                ACCENT,
            );
        }

        let scroll = self.scroll[layout.page as usize];
        let mut tip = None;
        painter.clip = layout.rows.rect;
        if layout.page == Page::Sabers {
            let tip_index = match self.hover {
                Some(Control::Catalog(index)) => Some(index),
                _ => self.catalog_focus,
            };
            for index in layout.rows.visible(scroll, self.catalog.entries.len()) {
                let row = layout.rows.row(index, scroll);
                let entry = &self.catalog.entries[index];
                let selected = if self.target == 0 {
                    self.settings.parts.iter().all(|id| id == &entry.id)
                } else {
                    self.settings.parts[adjustment_slot] == entry.id
                };
                painter.fill(
                    row.inset(1.0),
                    if selected || self.catalog_focus == Some(index) {
                        ACTIVE
                    } else {
                        color(Control::Catalog(index))
                    },
                );
                let title = if entry.id == STOCK {
                    tr("Stock saber", "標準セイバー")
                } else {
                    entry.title()
                };
                let subline = if entry.id == STOCK {
                    tr("Game default", "ゲーム標準").to_owned()
                } else if entry.title.is_empty() && entry.author.is_empty() {
                    if entry.builtin {
                        tr("Built-in", "内蔵").to_owned()
                    } else {
                        tr("External file", "外部ファイル").to_owned()
                    }
                } else if entry.author.is_empty() {
                    entry.display_name().to_owned()
                } else {
                    format!("{} · {}", entry.author, entry.display_name())
                };
                let title_row =
                    Rect::new(row.left(), row.top() + 3.0, row.right(), row.top() + 33.0);
                let subtitle_row = Rect::new(
                    row.left(),
                    title_row.bottom(),
                    row.right(),
                    row.bottom() - 3.0,
                );
                let title_clipped = painter.label(title, title_row, 6.0, FONT_SIZE, TEXT);
                let subtitle_clipped =
                    painter.label(&subline, subtitle_row, 6.0, SUBTITLE_SIZE, MUTED);
                if tip_index == Some(index) && (title_clipped || subtitle_clipped) {
                    tip = Some((
                        row.intersect(layout.rows.rect),
                        format!("{title}\n{subline}"),
                    ));
                }
            }
        } else {
            for index in layout.rows.visible(scroll, widgets.len()) {
                let row = layout.rows.row(index, scroll);
                let widget = &widgets[index];
                match widget.widget {
                    Widget::Caption => label(&mut painter, row, &widget.label, ACCENT),
                    Widget::Slider {
                        adjustment,
                        value,
                        range,
                        dimension,
                        ..
                    } => {
                        let [min, max] = range;
                        let amount = if max > min {
                            ((value - min) / (max - min)) as f32
                        } else {
                            0.0
                        };
                        let display = if matches!(adjustment, Adjustment::Color(_)) {
                            format!("{value:.0}")
                        } else {
                            display_value(value, dimension)
                        };
                        slider(&mut painter, layout, row, &widget.label, amount, &display);
                    }
                    Widget::TrailVisible => checkbox(
                        &mut painter,
                        row,
                        &widget.label,
                        values.trail_visible,
                        color(Control::Edit(index)),
                    ),
                    Widget::TrailColor => {
                        let label_row = if values.trail_color.is_some() {
                            Rect::new(row.left(), row.top(), row.right() - 32.0, row.bottom())
                        } else {
                            row
                        };
                        checkbox(
                            &mut painter,
                            label_row,
                            &widget.label,
                            values.trail_color.is_some(),
                            color(Control::Edit(index)),
                        );
                        if let Some(value) = values.trail_color {
                            painter.fill(
                                Rect::new(
                                    row.right() - 27.0,
                                    row.top() + 5.0,
                                    row.right() - 5.0,
                                    row.bottom() - 5.0,
                                ),
                                rgb(value),
                            );
                        }
                    }
                    Widget::Event(event) => checkbox(
                        &mut painter,
                        row,
                        &widget.label,
                        self.settings.events[event],
                        color(Control::Edit(index)),
                    ),
                }
            }
        }
        painter.clip = layout.viewport;
        if let Some(thumb) = layout.rows.thumb(scroll, count) {
            painter.fill(thumb, ACCENT);
        }
        if let Some((anchor, text)) = tip {
            self.catalog_tip
                .draw(&mut painter, layout.tabs_panel, anchor, &text);
        } else {
            self.catalog_tip.reset();
        }
        self.ui = painter.mesh;
    }
}

pub(crate) fn control_caption(control: Control, lang: Language, host: HostKind) -> &'static str {
    let tr = |en, ja| lang.text(en, ja);
    match control {
        Control::OpenFolder => match host {
            HostKind::Vr => tr("Reload list", "作品一覧を更新"),
            HostKind::Desktop => tr("Open folder", "フォルダー"),
            HostKind::Web => tr("Import files", "ファイルを開く"),
        },
        Control::Language => tr("日本語", "English"),
        Control::Label => tr("Preview label", "プレビューのラベル"),
        Control::Save => tr("Save", "保存"),
        Control::Reset => tr("Reset", "初期値"),
        Control::Studio => "Studio",
        Control::Page(Page::Sabers) => tr("Sabers", "作品一覧"),
        Control::Page(Page::Adjustments) => tr("Adjustments", "調整"),
        Control::Page(Page::Events) => tr("Events", "イベント"),
        Control::Target(0) => tr("All", "一式"),
        Control::Target(1) => tr("Blade", "刃"),
        Control::Target(2) => tr("Grip", "柄"),
        Control::Target(3) => tr("Trail", "軌跡"),
        Control::Tempo(change) => change.caption(lang),
        _ => unreachable!("row labels are drawn separately"),
    }
}

pub(crate) fn display_value(value: f64, dimension: Option<Dimension>) -> String {
    match dimension {
        None => format!("{value:.0}%"),
        Some(Dimension::Length) => format!("{:.2} mm", value * 1000.0),
        Some(Dimension::Angle) => format!("{value:.2}°"),
        Some(Dimension::Time) => format!("{:.2} ms", value * 1000.0),
        Some(Dimension::Speed) => format!("{value:.2} m/s"),
        Some(Dimension::Scalar) => format!("{value:.3}"),
    }
}

fn button(painter: &mut Painter<'_>, rect: Rect, text: &str, color: u32) {
    painter.fill(rect, color);
    painter.label(text, rect, 3.0, FONT_SIZE, TEXT);
}

fn slider(
    painter: &mut Painter<'_>,
    layout: &Layout,
    row: Rect,
    text: &str,
    amount: f32,
    value: &str,
) {
    let track = layout.track(row);
    let position = amount.mul_add(track.width(), track.left());
    let captions = Rect::new(row.left(), row.top(), row.right(), row.top() + 28.0);
    let value_width = painter.atlas.measure(value, VALUE_SIZE);
    let value_x = captions.right() - 5.0 - value_width;
    let label_right = if value.is_empty() {
        captions.right()
    } else {
        value_x - 5.0
    };
    let title = Rect::new(
        captions.left(),
        captions.top(),
        label_right,
        captions.bottom(),
    );
    label(painter, title, text, TEXT);
    painter.text(
        value,
        [value_x, captions.baseline(VALUE_SIZE)],
        VALUE_SIZE,
        MUTED,
        captions,
    );
    painter.fill(track, BUTTON);
    painter.fill(
        Rect::new(track.left(), track.top(), position, track.bottom()),
        ACTIVE,
    );
    painter.fill(
        Rect::new(
            position - 2.0,
            track.top() - 2.0,
            position + 2.0,
            track.bottom() + 2.0,
        )
        .intersect(row),
        ACCENT,
    );
}

fn checkbox(painter: &mut Painter<'_>, rect: Rect, text: &str, checked: bool, color: u32) {
    let x = rect.left() + 4.0;
    let y = rect.top() + (rect.height() - 15.0) * 0.5;
    let square = Rect::new(x, y, x + 15.0, y + 15.0).intersect(rect);
    painter.fill(square, color);
    if checked {
        painter.fill(square.inset(3.0), ACCENT);
    }
    label(
        painter,
        Rect::new(square.right(), rect.top(), rect.right(), rect.bottom()),
        text,
        TEXT,
    );
}

fn control_color(hover: Option<Control>, captured: Option<Control>, control: Control) -> u32 {
    if captured == Some(control) && hover == Some(control) {
        PRESSED
    } else if hover == Some(control) {
        HOVER
    } else {
        BUTTON
    }
}

fn label(painter: &mut Painter<'_>, rect: Rect, text: &str, color: u32) {
    painter.label(text, rect, 5.0, FONT_SIZE, color);
}

fn draw_editor(
    painter: &mut Painter<'_>,
    rect: Rect,
    editor: &Editor,
    focused: bool,
    placeholder: &str,
) {
    let color = if focused { ACCENT } else { BUTTON };
    painter.fill(rect, color);
    painter.fill(rect.inset(1.0), FIELD);
    painter.edit_field(
        rect,
        editor,
        (!focused).then_some(placeholder),
        if focused { TEXT } else { MUTED },
        ACCENT,
    );
}
