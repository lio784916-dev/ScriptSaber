use crate::{authoring::TempoChange, ui::Rect};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Sabers,
    Adjustments,
    Events,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Language,
    OpenFolder,
    Save,
    Reset,
    Studio,
    Tempo(TempoChange),
    Label,
    Page(Page),
    Target(u8),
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

// Studio and Viewer paint and hit-test the same rectangles generated for their tabs.
pub(crate) fn control_row<'a, C: Copy>(
    rect: Rect,
    controls: &'a [C],
    weight: impl Fn(usize) -> f32 + 'a,
) -> impl Iterator<Item = (C, Rect)> + 'a {
    let count = controls.len();
    let gap = 4.0_f32.min(rect.width() / count as f32);
    let total: f32 = (0..count).map(&weight).sum();
    let unit = (rect.width() - gap * count.saturating_sub(1) as f32) / total;
    let mut x = rect.left();
    controls.iter().enumerate().map(move |(index, &control)| {
        let right = (x + unit * weight(index)).min(rect.right());
        let cell = Rect::new(x, rect.top(), right, rect.bottom() - 2.0);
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
    pub viewport: Rect,
    pub title: Rect,
    pub status: Rect,
    pub tabs_panel: Rect,
    pub preview_panel: Rect,
    pub preview: Rect,
    pub label: Rect,
    pub tempo_label: Rect,
    pub rows: ScrollList,
    pub controls: Vec<(Control, Rect)>,
    pub page: Page,
}

impl Layout {
    pub fn new(view: Viewport, page: Page) -> Self {
        use Control::{Label, Language, OpenFolder, Reset, Save, Studio, Target, Tempo};

        let viewport = Rect::new(0.0, 0.0, view.width, view.height);
        let outer = viewport.inset(PADDING);
        let right = outer.right();
        let left = outer.left();
        let top = outer.top();
        let stacked = view.width < 450.0;
        let header_y = if stacked { top + 40.0 } else { top };
        let header =
            |left, right| Rect::new(left, header_y, right, header_y + 36.0).intersect(viewport);
        let open_folder = (right - 276.0).max(left);
        let language = (right - 90.0).max(left);
        let title = Rect::new(left, top, left + 136.0, top + 36.0).intersect(viewport);
        let status = Rect::new(
            title.right() + 4.0,
            top,
            if stacked { right } else { open_folder - 4.0 },
            top + 36.0,
        )
        .intersect(viewport);
        let body = Rect::new(left, header_y + 48.0, right, outer.bottom());
        let (tabs_panel, preview_panel) = if view.width < view.height {
            let split = body.top() + body.height() * 0.5;
            (
                Rect::new(left, split + 6.0, right, body.bottom()),
                Rect::new(left, body.top(), right, split - 6.0),
            )
        } else {
            let split = left + (body.width() * 0.45).min(500.0);
            (
                Rect::new(left, body.top(), split, body.bottom()),
                Rect::new(split + 12.0, body.top(), right, body.bottom()),
            )
        };
        let content = preview_panel.inset(8.0);
        let row = |y, height| {
            Rect::new(content.left(), y, content.right(), y + height).intersect(content)
        };
        let actions_y = (content.bottom() - 36.0).max(content.top());
        let label_y = (actions_y - 40.0).max(content.top());
        let label = row(label_y, 34.0);
        let preview = row(content.top(), (label_y - content.top() - 6.0).max(0.0));

        let mut controls = vec![
            (OpenFolder, header(open_folder, language - 6.0)),
            (Language, header(language, right)),
            (Label, label),
        ];
        controls.extend(control_row(
            row(actions_y, 36.0),
            &[Studio, Reset, Save],
            |_| 1.0,
        ));

        let tab_content = tabs_panel.inset(7.0);
        let tab_row = |y, height| {
            Rect::new(tab_content.left(), y, tab_content.right(), y + height).intersect(tab_content)
        };
        let tab_top = tab_content.top();
        controls.extend(control_row(
            tab_row(tab_top, 36.0),
            &[Page::Sabers, Page::Adjustments, Page::Events].map(Control::Page),
            |index| [0.29, 0.42, 0.29][index],
        ));
        let accessory_y = tab_top + 42.0;
        let mut tempo_label = Rect::default();
        let rows_top = match page {
            Page::Sabers => {
                controls.extend(control_row(
                    tab_row(accessory_y, 36.0),
                    &[Target(0), Target(1), Target(2), Target(3)],
                    |_| 1.0,
                ));
                accessory_y + 42.0
            }
            Page::Adjustments => {
                let tempo = tab_row(accessory_y, 36.0);
                let split = tempo.left() + tempo.width() * 0.59;
                controls.extend(control_row(
                    Rect::new(tempo.left(), tempo.top(), split, tempo.bottom()),
                    &[Tempo(TempoChange::Slower), Tempo(TempoChange::Faster)],
                    |_| 1.0,
                ));
                tempo_label = Rect::new(split + 4.0, tempo.top(), tempo.right(), tempo.bottom());
                accessory_y + 42.0
            }
            Page::Events => accessory_y,
        };
        Self {
            viewport,
            title,
            status,
            tabs_panel,
            preview_panel,
            preview,
            label,
            tempo_label,
            rows: ScrollList {
                rect: tab_row(rows_top, (tab_content.bottom() - rows_top).max(0.0)),
                height: if page == Page::Sabers { 59.0 } else { 42.0 },
            },
            controls,
            page,
        }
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
            self.rows
                .index(point, scroll, count)
                .map(|index| match self.page {
                    Page::Sabers => Control::Catalog(index),
                    Page::Adjustments | Page::Events => Control::Edit(index),
                })
        })
    }
}
