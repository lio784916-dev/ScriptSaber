use crate::{HostKind, Pane, authoring::TempoChange, ui::Rect};

const PADDING: f32 = 12.0;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Sabers,
    Adjustments,
    Events,
    Source,
}

impl Page {
    pub const ALL: [Self; 4] = [Self::Sabers, Self::Adjustments, Self::Events, Self::Source];

    pub fn for_host(self, host: HostKind) -> Self {
        if host == HostKind::VrSolo && self == Self::Source {
            Self::Sabers
        } else {
            self
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Sabers => "sabers",
            Self::Adjustments => "adjustments",
            Self::Events => "events",
            Self::Source => "source",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Language,
    OpenFolder,
    Enabled,
    Reset,
    FileMenu,
    NewSource,
    SwingPlayback,
    Trial(usize),
    Tempo(TempoChange),
    Page(Page),
    Catalog(usize),
    Edit(usize),
}

pub(crate) struct ScrollList {
    pub rect: Rect,
    pub height: f32,
}

impl ScrollList {
    pub fn row(&self, index: usize, scroll: f32) -> Rect {
        let top = self.rect.top() + self.height * index as f32 - scroll;
        Rect::new(self.rect.left(), top, self.rect.right(), top + self.height)
    }
    pub fn visible(&self, scroll: f32, count: usize) -> std::ops::Range<usize> {
        let first = (scroll / self.height).floor() as usize;
        let end = ((scroll + self.rect.height()) / self.height).ceil() as usize;
        first.min(count)..end.min(count)
    }
    pub fn clamp(&self, scroll: f32, count: usize) -> f32 {
        scroll.clamp(0.0, self.max_scroll(count))
    }
    pub fn max_scroll(&self, count: usize) -> f32 {
        (count as f32 * self.height - self.rect.height()).max(0.0)
    }
    pub fn thumb(&self, scroll: f32, count: usize) -> Option<Rect> {
        let height = self.rect.height();
        let max = self.max_scroll(count);
        if self.rect.width() <= 0.0 || height <= 0.0 || max <= 0.0 {
            return None;
        }
        let length = height * (height / (height + max));
        let top = self.rect.top() + (height - length) * self.clamp(scroll, count) / max;
        let x = self.rect.right() + 2.0;
        Some(Rect::new(x, top, x + 3.0, top + length))
    }
    pub fn reveal(&self, index: usize, scroll: f32, count: usize) -> f32 {
        let start = index as f32 * self.height;
        self.clamp(
            scroll
                .min(start)
                .max(start + self.height - self.rect.height()),
            count,
        )
    }
    fn index(&self, point: [f32; 2], scroll: f32, count: usize) -> Option<usize> {
        if !self.rect.contains(point) {
            return None;
        }
        let index = ((point[1] - self.rect.top() + scroll) / self.height).floor() as usize;
        (index < count).then_some(index)
    }
}

// Draw and hit-test each control using the same rectangle.
pub(crate) fn control_row<'a, C: Copy>(
    rect: Rect,
    controls: &'a [C],
    weight: impl Fn(usize) -> f32 + 'a,
) -> impl Iterator<Item = (C, Rect)> + 'a {
    let count = controls.len();
    let gap = 4.0_f32.min(rect.width() / count.max(1) as f32);
    let total: f32 = (0..count).map(&weight).sum();
    let unit = (rect.width() - gap * count.saturating_sub(1) as f32) / total.max(f32::EPSILON);
    let mut x = rect.left();
    controls.iter().enumerate().map(move |(index, &control)| {
        let right = (x + unit * weight(index)).min(rect.right());
        let cell = Rect::new(x, rect.top(), right, rect.bottom() - 2.0).intersect(rect);
        x = right + gap;
        (control, cell)
    })
}

pub(crate) fn hit_control<C: Copy>(controls: &[(C, Rect)], point: [f32; 2]) -> Option<C> {
    controls
        .iter()
        .find_map(|&(control, rect)| rect.contains(point).then_some(control))
}

pub(crate) struct Layout {
    pub pane: Pane,
    pub viewport: Rect,
    pub title: Rect,
    pub status: Rect,
    pub tabs_panel: Rect,
    pub tab_body: Rect,
    pub preview_panel: Rect,
    pub preview: Rect,
    pub source_preview_controls: Rect,
    pub has_rows: bool,
    pub tempo_label: Rect,
    pub rows: ScrollList,
    pub controls: Vec<(Control, Rect)>,
    pub file_menu: Rect,
    pub menu_controls: Vec<(Control, Rect)>,
    pub page: Page,
    event_toggle_fraction: f32,
}

const ROW_HEIGHT: f32 = 36.0;

pub(crate) fn row(panel: Rect, y: f32, height: f32) -> Rect {
    Rect::new(panel.left(), y, panel.right(), y + height).intersect(panel)
}

impl Layout {
    pub fn new(view: Viewport, page: Page, host: HostKind, pane: Pane) -> Self {
        use Control::{
            Enabled, FileMenu, Language, NewSource, OpenFolder, Reset, SwingPlayback, Tempo,
        };

        let page = page.for_host(host);
        let viewport = Rect::new(0.0, 0.0, view.width, view.height);
        let outer = viewport.inset(PADDING).intersect(viewport);
        let mut layout = Self {
            pane,
            viewport,
            title: Rect::default(),
            status: Rect::default(),
            tabs_panel: Rect::default(),
            tab_body: Rect::default(),
            preview_panel: Rect::default(),
            preview: Rect::default(),
            source_preview_controls: Rect::default(),
            has_rows: false,
            tempo_label: Rect::default(),
            rows: ScrollList {
                rect: Rect::default(),
                height: if page == Page::Sabers { 59.0 } else { 42.0 },
            },
            controls: Vec::new(),
            file_menu: Rect::default(),
            menu_controls: Vec::new(),
            page,
            event_toggle_fraction: if host == HostKind::VrSolo { 0.66 } else { 0.71 },
        };
        let top = outer.top();
        if host == HostKind::Vr {
            match pane {
                Pane::Left => {
                    for (index, control) in [Enabled, Reset, OpenFolder, Language]
                        .into_iter()
                        .enumerate()
                    {
                        let y = top + index as f32 * 42.0;
                        layout.controls.push((control, row(outer, y, ROW_HEIGHT)));
                    }
                    layout.title = row(outer, top + 168.0, 26.0);
                    layout.status = row(outer, layout.title.bottom(), 26.0);
                }
                Pane::Main => layout.preview_panel = outer,
                Pane::Right => layout.tabs_panel = outer,
            }
        } else {
            let divider = outer.left() + (outer.width() - 12.0).max(0.0) * 0.48;
            let left = Rect::new(outer.left(), top, divider, outer.bottom()).intersect(outer);
            layout.preview_panel = row(left, top + 44.0, (left.height() - 44.0).max(0.0));
            let tabs_top = if host == HostKind::VrSolo {
                top + 44.0
            } else {
                top
            };
            layout.tabs_panel =
                Rect::new(divider + 12.0, tabs_top, outer.right(), outer.bottom()).intersect(outer);
            if host == HostKind::VrSolo {
                let header = row(outer, top, ROW_HEIGHT);
                let buttons = Rect::new(header.left(), top, header.left() + 284.0, header.bottom())
                    .intersect(header);
                layout
                    .controls
                    .extend(control_row(buttons, &[Enabled, Reset], |index| {
                        if index == 0 { 1.65 } else { 1.0 }
                    }));
                let title_left = buttons.right() + 8.0;
                let title_right = title_left + (header.right() - title_left).max(0.0) * 0.42;
                layout.title =
                    Rect::new(title_left, top, title_right, header.bottom()).intersect(header);
                layout.status = Rect::new(title_right + 4.0, top, header.right(), header.bottom())
                    .intersect(header);
            } else {
                let header = row(left, top, ROW_HEIGHT);
                let file = Rect::new(header.left(), top, header.left() + 102.0, header.bottom())
                    .intersect(header);
                layout.controls.push((FileMenu, file));
                let title_left = file.right() + 8.0;
                layout.title =
                    Rect::new(title_left, top, header.right(), top + 20.0).intersect(header);
                layout.status = Rect::new(title_left, top + 20.0, header.right(), header.bottom())
                    .intersect(header);
                layout.file_menu = Rect::new(
                    file.left(),
                    file.bottom() + 4.0,
                    file.left() + 202.0,
                    file.bottom() + 128.0,
                )
                .intersect(viewport);
                let menu = layout.file_menu.inset(5.0).intersect(layout.file_menu);
                for (index, control) in [OpenFolder, Language, Reset].into_iter().enumerate() {
                    let y = menu.top() + index as f32 * 38.0;
                    layout.menu_controls.push((control, row(menu, y, 34.0)));
                }
            }
        }

        if layout.preview_panel.width() > 0.0 && layout.preview_panel.height() > 0.0 {
            let content = layout
                .preview_panel
                .inset(8.0)
                .intersect(layout.preview_panel);
            let swing_y = (content.bottom() - ROW_HEIGHT).max(content.top());
            let swing = row(content, swing_y, ROW_HEIGHT);
            let buttons_right = swing.left() + swing.width() * 0.72;
            layout.controls.extend(control_row(
                Rect::new(swing.left(), swing.top(), buttons_right, swing.bottom()),
                &[
                    Tempo(TempoChange::Slower),
                    SwingPlayback,
                    Tempo(TempoChange::Faster),
                ],
                |_| 1.0,
            ));
            layout.tempo_label = Rect::new(
                buttons_right + 4.0,
                swing.top(),
                swing.right(),
                swing.bottom(),
            )
            .intersect(swing);
            let preview_top = if page == Page::Source {
                layout.source_preview_controls = row(
                    content,
                    content.top(),
                    (swing_y - content.top()).clamp(0.0, 104.0),
                );
                layout.source_preview_controls.bottom() + 4.0
            } else {
                content.top()
            };
            layout.preview = Rect::new(
                content.left(),
                preview_top,
                content.right(),
                swing.top() - 6.0,
            )
            .intersect(content);
        }

        if layout.tabs_panel.width() > 0.0 && layout.tabs_panel.height() > 0.0 {
            let tabs = layout.tabs_panel.inset(7.0).intersect(layout.tabs_panel);
            let top = tabs.top();
            let headings = Page::ALL.map(Control::Page);
            let headings = if host == HostKind::VrSolo {
                &headings[..Page::Source as usize]
            } else {
                &headings
            };
            layout
                .controls
                .extend(control_row(row(tabs, top, ROW_HEIGHT), headings, |i| {
                    if i == 1 { 1.38 } else { 1.0 }
                }));
            layout.tab_body = row(tabs, top + 42.0, (tabs.bottom() - top - 42.0).max(0.0));
            let mut rows_top = layout.tab_body.top();
            if page == Page::Adjustments && host != HostKind::VrSolo {
                layout
                    .controls
                    .push((Reset, row(layout.tab_body, rows_top, 32.0)));
                rows_top += 38.0;
            }
            if page == Page::Source {
                let body = layout.tab_body;
                layout.controls.push((
                    NewSource,
                    Rect::new(
                        body.right() - body.width() * 0.17,
                        body.top(),
                        body.right(),
                        body.top() + 32.0,
                    )
                    .intersect(body),
                ));
            } else {
                layout.has_rows = true;
                let body = layout.tab_body;
                layout.rows.rect =
                    Rect::new(body.left(), rows_top, body.right() - 7.0, body.bottom())
                        .intersect(body);
            }
        }
        layout
    }

    pub fn event_controls(&self, row: Rect) -> (Rect, Rect) {
        let divider = row.left() + row.width() * self.event_toggle_fraction;
        (
            Rect::new(row.left(), row.top(), divider, row.bottom()),
            Rect::new(divider + 4.0, row.top(), row.right(), row.bottom()).intersect(row),
        )
    }

    pub fn track(&self, row: Rect) -> Rect {
        Rect::new(
            row.left() + 6.0,
            row.bottom() - 8.0,
            row.right() - 6.0,
            row.bottom() - 4.0,
        )
    }

    pub fn amount(&self, row: Rect, x: f32) -> Option<f32> {
        let track = self.track(row);
        (track.width() > 0.0).then(|| ((x - track.left()) / track.width()).clamp(0.0, 1.0))
    }

    pub fn hit(&self, point: [f32; 2], scroll: f32, count: usize) -> Option<Control> {
        if !self.viewport.contains(point) {
            return None;
        }
        hit_control(&self.controls, point).or_else(|| {
            let index = self.rows.index(point, scroll, count)?;
            match self.page {
                Page::Sabers => Some(Control::Catalog(index)),
                Page::Adjustments => Some(Control::Edit(index)),
                Page::Events => {
                    let (toggle, trial) = self.event_controls(self.rows.row(index, scroll));
                    if trial.contains(point) {
                        Some(Control::Trial(index))
                    } else {
                        toggle.contains(point).then_some(Control::Edit(index))
                    }
                }
                Page::Source => None,
            }
        })
    }
}
