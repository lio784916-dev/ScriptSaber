use crate::{
    App, HostKind, Pane,
    authoring::Swing,
    editor::FONT_SIZE,
    layout::{Control, Layout, Page},
    render_data::rgb,
    settings::Language,
    ui::{Painter, Rect, UiMesh, rgba},
};
use scriptsaber_core::{Dimension, ParameterDefinition, SaberAdjustments};

const BACKGROUND: u32 = rgba(0x101720);
pub(crate) const PANEL: u32 = rgba(0x1c2632);
pub(crate) const FIELD: u32 = rgba(0x0c1219);
pub(crate) const BUTTON: u32 = rgba(0x34465b);
pub(crate) const HOVER: u32 = rgba(0x465e75);
pub(crate) const ACTIVE: u32 = rgba(0x36688a);
pub(crate) const ACCENT: u32 = rgba(0x8dd2fa);
pub(crate) const TEXT: u32 = rgba(0xf1f6fb);
pub(crate) const MUTED: u32 = rgba(0xb5c5d4);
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
    fn parameter(index: usize, parameter: &ParameterDefinition, value: f64) -> Self {
        Self::new(
            &parameter.label,
            Widget::Slider {
                adjustment: Adjustment::Parameter(index),
                value,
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
            Page::Sabers | Page::Source => return Vec::new(),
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
        let Some(work) = &self.assembly.work else {
            return Vec::new();
        };
        let values = work.definition.adjustments();
        let mut rows = vec![
            Row::new(tr("Common adjustments", "共通調整"), Widget::Caption),
            Row::slider(
                tr("Thickness", "太さ"),
                Adjustment::Thickness,
                percent(values.thickness),
                50.0,
                200.0,
            ),
            Row::slider(
                tr("Length", "長さ"),
                Adjustment::Length,
                percent(values.length),
                50.0,
                200.0,
            ),
            Row::slider(
                tr("Trail length", "残像時間"),
                Adjustment::TrailLength,
                percent(values.trail_length),
                50.0,
                200.0,
            ),
            Row::slider(
                tr("Trail opacity", "軌跡の不透明度"),
                Adjustment::TrailOpacity,
                percent(values.trail_opacity),
                0.0,
                200.0,
            ),
            Row::new(tr("Show trail", "軌跡を表示"), Widget::TrailVisible),
            Row::new(tr("Trail color", "軌跡の色"), Widget::TrailColor),
        ];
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
        let definition = &work.definition;
        if !definition.parameters().is_empty() {
            rows.push(Row::new(
                tr("Author parameters", "作者パラメーター"),
                Widget::Caption,
            ));
            rows.extend(
                definition
                    .parameters()
                    .iter()
                    .zip(definition.parameter_values())
                    .enumerate()
                    .map(|(index, (parameter, &value))| Row::parameter(index, parameter, value)),
            );
        }
        rows
    }

    pub(crate) fn render(&mut self, layout: &Layout, widgets: &[Row], pane: Pane) {
        let lang = self.settings.language;
        let tr = |en, ja| lang.text(en, ja);
        let values = self
            .assembly
            .work
            .as_ref()
            .map_or_else(SaberAdjustments::default, |work| {
                work.definition.adjustments()
            });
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
        let entry = self
            .catalog
            .index(&self.settings.selected)
            .map(|index| &self.catalog.entries[index]);
        let name = self
            .studio
            .as_ref()
            .filter(|_| layout.page == Page::Source)
            .and_then(crate::studio::Studio::standalone_name)
            .or_else(|| entry.map(|entry| entry.title()));
        let vr = matches!(self.host, HostKind::Vr | HostKind::VrSolo);
        if vr {
            painter.label(
                name.unwrap_or("ScriptSaber"),
                layout.title,
                3.0,
                SUBTITLE_SIZE,
                TEXT,
            );
        } else {
            let work_name = name.map_or_else(
                || "ScriptSaber".to_owned(),
                |name| format!("ScriptSaber · {name}"),
            );
            painter.label(&work_name, layout.title, 3.0, SUBTITLE_SIZE, TEXT);
        }
        let adjusted = self
            .parent
            .as_ref()
            .is_some_and(|work| self.adjusted.contains_key(&work.content_id));
        let studio_status = self
            .studio
            .as_ref()
            .filter(|_| self.host == HostKind::Vr && layout.page == Page::Source)
            .map_or("", crate::studio::Studio::status_text);
        let status = if !studio_status.is_empty() {
            studio_status
        } else if !self.status.is_empty() {
            &self.status
        } else if entry.is_some_and(|entry| entry.invalid.is_some()) {
            tr("Source error", "ソースエラー")
        } else if adjusted && !vr {
            tr("Adjusted", "調整済み")
        } else {
            ""
        };
        if vr && adjusted {
            let adjusted = tr("Adjusted", "調整済み");
            if status.is_empty() {
                painter.label(adjusted, layout.status, 3.0, VALUE_SIZE, MUTED);
            } else {
                painter.label(
                    &format!("{adjusted} · {status}"),
                    layout.status,
                    3.0,
                    VALUE_SIZE,
                    MUTED,
                );
            }
        } else {
            painter.label(status, layout.status, 3.0, VALUE_SIZE, MUTED);
        }
        let pointer = self.pointers[pane as usize];
        let color = |control| control_color(pointer.hover, pointer.captured, control);
        for &(control, rect) in &layout.controls {
            if control == Control::Enabled {
                checkbox(
                    &mut painter,
                    rect,
                    control_caption(control, lang, self.host),
                    self.settings.enabled,
                    color(control),
                );
                continue;
            }
            let active = matches!(control, Control::Page(page) if layout.page == page)
                || (control == Control::FileMenu && self.file_menu_open);
            let caption = if control == Control::SwingPlayback && self.swing != Swing::Stopped {
                tr("Stop", "停止")
            } else {
                control_caption(control, lang, self.host)
            };
            button(
                &mut painter,
                rect,
                caption,
                if active { ACTIVE } else { color(control) },
            );
        }
        let tempo = if self.swing == Swing::Stopped {
            self.paused_swing
        } else {
            self.swing
        };
        painter.label(
            &tempo.tempo_label(),
            layout.tempo_label,
            4.0,
            VALUE_SIZE,
            ACCENT,
        );

        let scroll = self.scroll[layout.page as usize];
        let mut tip = None;
        painter.clip = layout.rows.rect;
        if layout.has_rows && layout.page == Page::Sabers {
            let tip_index = match pointer.hover {
                Some(Control::Catalog(index)) => Some(index),
                _ => self.catalog_focus,
            };
            for index in layout.rows.visible(scroll, self.catalog.entries.len()) {
                let row = layout.rows.row(index, scroll);
                let entry = &self.catalog.entries[index];
                let selected = self.settings.selected == entry.id;
                painter.fill(
                    row.inset(1.0),
                    if selected || self.catalog_focus == Some(index) {
                        ACTIVE
                    } else {
                        color(Control::Catalog(index))
                    },
                );
                let title = entry.title();
                let mut subline = if entry.title.is_empty() && entry.author.is_empty() {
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
                if self.adjusted.contains_key(&entry.content_id) {
                    subline = format!("{} · {subline}", tr("Adjusted", "調整済み"));
                }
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
        } else if layout.has_rows {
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
                        values.show_trail,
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
                    Widget::Event(event) => {
                        let (toggle, trial) = layout.event_controls(row);
                        checkbox(
                            &mut painter,
                            toggle,
                            &widget.label,
                            self.settings.events[event],
                            color(Control::Edit(index)),
                        );
                        button(
                            &mut painter,
                            trial.inset(2.0).intersect(trial),
                            control_caption(Control::Trial(event), lang, self.host),
                            color(Control::Trial(index)),
                        );
                    }
                }
            }
        }
        painter.clip = layout.viewport;
        if let Some(thumb) = layout.rows.thumb(scroll, count) {
            painter.fill(thumb, ACCENT);
        }
        if layout.has_rows {
            if let Some((anchor, text)) = tip {
                self.catalog_tip
                    .draw(&mut painter, layout.tabs_panel, anchor, &text);
            } else {
                self.catalog_tip.reset();
            }
        }
        if layout.page == Page::Source && pane != Pane::Left {
            if let Some(studio) = &mut self.studio {
                studio.draw_in_workspace(&mut painter, layout, lang, self.host);
            } else if self.host == HostKind::Vr && pane == Pane::Main {
                crate::studio::Studio::draw_unloaded_preview(&mut painter, layout, lang);
            } else {
                painter.label(
                    tr("No source loaded", "ソースが読み込まれていません"),
                    layout.tab_body.inset(8.0).intersect(layout.tab_body),
                    5.0,
                    SUBTITLE_SIZE,
                    MUTED,
                );
            }
        }
        if self.file_menu_open && pane == Pane::Main {
            painter.fill(layout.file_menu, ACTIVE);
            for &(control, rect) in &layout.menu_controls {
                button(
                    &mut painter,
                    rect,
                    control_caption(control, lang, self.host),
                    color(control),
                );
            }
        }
        self.meshes[pane as usize] = painter.mesh;
    }
}

pub(crate) fn control_caption(control: Control, lang: Language, host: HostKind) -> &'static str {
    let tr = |en, ja| lang.text(en, ja);
    match control {
        Control::OpenFolder => match host {
            HostKind::Vr | HostKind::VrSolo => tr("Reload list", "作品一覧を更新"),
            HostKind::Desktop => tr("Open folder", "フォルダーを開く"),
            HostKind::Web => tr("Import files", "ファイルを開く"),
        },
        Control::Language => tr("日本語", "English"),
        Control::Enabled => tr("Mod enabled", "Mod 有効"),
        Control::Reset => tr("Reset", "初期値"),
        Control::FileMenu => tr("File", "ファイル"),
        Control::NewSource => tr("New", "新規"),
        Control::SwingPlayback => tr("Play", "再生"),
        Control::Trial(_) => tr("Trial fire", "試射"),
        Control::Page(Page::Source) => tr("Source", "ソース"),
        Control::Page(Page::Sabers) => tr("Sabers", "作品一覧"),
        Control::Page(Page::Adjustments) => tr("Adjustments", "調整"),
        Control::Page(Page::Events) => tr("Events", "イベント"),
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
        [value_x, painter.atlas.baseline(captions, VALUE_SIZE)],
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

fn percent(scale: f32) -> u16 {
    (scale * 100.0).round() as u16
}
