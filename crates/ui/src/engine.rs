use super::{
    painter::{Align, Painter, Rect, TextStyle},
    theme::{ButtonState, ButtonStyle, THEME},
};
use std::{collections::HashMap, hash::Hash};

#[derive(Clone, Copy, Default)]
pub struct ScrollList {
    pub rect: Rect,
    pub height: f32,
    pub count: usize,
    pub scroll: f32,
}

impl ScrollList {
    pub fn row(self, index: usize, scroll: f32) -> Rect {
        let top = self.rect.top() + self.height * index as f32 - scroll;
        Rect::new(self.rect.left(), top, self.rect.right(), top + self.height)
    }

    pub fn visible(self, scroll: f32) -> std::ops::Range<usize> {
        if self.rect.height() <= 0.0 || self.height <= 0.0 {
            return 0..0;
        }
        let first = (scroll / self.height).floor() as usize;
        let end = ((scroll + self.rect.height()) / self.height).ceil() as usize;
        first.min(self.count)..end.min(self.count)
    }

    pub fn clamp(self, scroll: f32) -> f32 {
        scroll.clamp(0.0, self.max_scroll())
    }

    pub fn max_scroll(self) -> f32 {
        (self.count as f32 * self.height - self.rect.height()).max(0.0)
    }

    pub fn thumb(self) -> Option<Rect> {
        let max = self.max_scroll();
        if !self.rect.has_area() || max <= 0.0 {
            return None;
        }
        let height = self.rect.height();
        let length = height * (height / (height + max));
        let top = self.rect.top() + (height - length) * self.scroll / max;
        let x = self.rect.right() + 2.0;
        Some(Rect::new(x, top, x + 3.0, top + length))
    }

    pub fn reveal(self, index: usize, scroll: f32) -> f32 {
        let start = index as f32 * self.height;
        self.clamp(
            scroll
                .min(start)
                .max(start + self.height - self.rect.height()),
        )
    }
}

#[derive(Clone, Copy)]
pub struct HitRegion<A> {
    pub action: A,
    pub rect: Rect,
    pub clip: Rect,
    pub slant: f32,
}

impl<A> HitRegion<A> {
    pub fn contains(self, point: [f32; 2]) -> bool {
        self.clip.contains(point) && self.rect.contains_slanted(point, self.slant)
    }
}

struct SliderTrack<A> {
    action: A,
    rect: Rect,
}

pub struct ResolvedLayout<S, A> {
    pub viewport: Rect,
    hits: Vec<HitRegion<A>>,
    slots: HashMap<S, Rect>,
    lists: HashMap<S, ScrollList>,
    tracks: Vec<SliderTrack<A>>,
    paint: Vec<Paint<A>>,
    overlay: usize,
    overlay_hits: usize,
    tips: Vec<(A, Rect, String)>,
}

impl<S: Copy + Eq + Hash, A: Copy + Eq> ResolvedLayout<S, A> {
    pub fn new(
        base: Node<S, A>,
        overlay: Option<Node<S, A>>,
        viewport: Rect,
        pointer_state: impl Fn(A) -> PointerState,
    ) -> Self {
        let mut layout = Self {
            viewport,
            hits: Vec::new(),
            slots: HashMap::new(),
            lists: HashMap::new(),
            tracks: Vec::new(),
            paint: Vec::new(),
            overlay: 0,
            overlay_hits: 0,
            tips: Vec::new(),
        };
        let mut builder = LayoutBuilder {
            layout: &mut layout,
            pointer_state: &pointer_state,
        };
        if let Some(overlay) = overlay {
            builder.place(overlay, viewport, viewport, None);
        }
        let overlay_paint = builder.layout.paint.len();
        let overlay_hits = builder.layout.hits.len();
        builder.place(base, viewport, viewport, None);
        layout.paint.rotate_left(overlay_paint);
        layout.hits.rotate_left(overlay_hits);
        layout.overlay = layout.paint.len() - overlay_paint;
        layout.overlay_hits = layout.hits.len() - overlay_hits;
        layout
    }

    pub fn slot(&self, id: S) -> Rect {
        self.slots.get(&id).copied().unwrap_or_default()
    }

    pub fn list(&self, id: S) -> ScrollList {
        self.lists.get(&id).copied().unwrap_or_default()
    }

    pub fn hit(&self, point: [f32; 2]) -> Option<A> {
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.contains(point))
            .map(|hit| hit.action)
    }

    pub fn hit_overlay(&self, point: [f32; 2]) -> Option<A> {
        self.hits[self.overlay_hits..]
            .iter()
            .rev()
            .find(|hit| hit.contains(point))
            .map(|hit| hit.action)
    }

    /// Resolved hit regions in paint order, including the overlay.
    pub fn hits(&self) -> &[HitRegion<A>] {
        &self.hits
    }

    pub fn amount(&self, action: A, x: f32) -> Option<f32> {
        let track = self
            .tracks
            .iter()
            .find(|track| track.action == action)?
            .rect;
        (track.width() > 0.0).then(|| ((x - track.left()) / track.width()).clamp(0.0, 1.0))
    }

    pub fn paint_base(&self, painter: &mut Painter<'_>, target: Option<A>) -> Option<(Rect, &str)> {
        painter.fill(self.viewport, THEME.palette.bg);
        self.draw(painter, &self.paint[..self.overlay], target)
    }

    pub fn paint_overlay(&self, painter: &mut Painter<'_>) {
        self.draw(painter, &self.paint[self.overlay..], None);
    }

    fn draw(
        &self,
        painter: &mut Painter<'_>,
        commands: &[Paint<A>],
        target: Option<A>,
    ) -> Option<(Rect, &str)> {
        let mut clipped = false;
        let previous = painter.clip;
        for command in commands {
            painter.clip = command.clip;
            let cut = command.draw(painter);
            clipped |= cut && command.tip.is_some() && command.tip == target;
        }
        painter.clip = previous;
        if clipped { self.tip(target?) } else { None }
    }

    pub fn tip(&self, target: A) -> Option<(Rect, &str)> {
        self.tips
            .iter()
            .find(|(action, _, _)| *action == target)
            .map(|(_, rect, text)| (*rect, text.as_str()))
    }

    pub fn hit_layers(&self) -> [&[HitRegion<A>]; 2] {
        [
            &self.hits[..self.overlay_hits],
            &self.hits[self.overlay_hits..],
        ]
    }

    pub fn labels(&self) -> impl Iterator<Item = (&str, Rect, f32, f32, f32)> {
        self.paint.iter().filter_map(Paint::label_metrics)
    }

    pub fn action_rect(&self, action: A) -> Option<Rect> {
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.action == action)
            .map(|hit| hit.rect.intersect(hit.clip))
    }
}

#[derive(Clone, Copy)]
enum Flow {
    Row,
    Column,
    Stack,
}

#[derive(Clone, Copy)]
enum Choice {
    FolderTab,
    Segment,
}

enum Content<S, A> {
    Empty,
    Panel(u32),
    Surface {
        fill: u32,
        border: u32,
        radius: f32,
    },
    FolderTabs(Box<Node<S, A>>),
    Segmented,
    Choice(Choice, String),
    Label(String, f32, u32),
    InlineHints(Vec<&'static str>),
    Button(String),
    Toggle(String, bool),
    Slider {
        label: String,
        value: String,
        amount: f32,
    },
    Swatch(u32),
    Divider,
    Scroll {
        offset: f32,
        row_height: f32,
    },
}

pub struct Node<S, A> {
    flow: Flow,
    content: Content<S, A>,
    children: Vec<Node<S, A>>,
    size: [Option<f32>; 2],
    padding: [f32; 2],
    gap: f32,
    grow: f32,
    control_text_size: f32,
    align: Align,
    slant: f32,
    surface: Option<ButtonStyle>,
    selected: bool,
    disabled: bool,
    action: Option<A>,
    slot: Option<S>,
    tip: Option<String>,
    below: Option<S>,
    hit_full_rect: bool,
}

impl<S, A> Node<S, A> {
    fn has_slider(&self) -> bool {
        (self.action.is_some() && matches!(self.content, Content::Slider { .. }))
            || self.children.iter().any(Self::has_slider)
    }

    fn new(content: Content<S, A>) -> Self {
        Self {
            flow: Flow::Column,
            content,
            children: Vec::new(),
            size: [None; 2],
            padding: [0.0; 2],
            gap: 0.0,
            grow: 1.0,
            control_text_size: THEME.text.control,
            align: Align::Left,
            slant: THEME.slant.ui,
            surface: None,
            selected: false,
            disabled: false,
            action: None,
            slot: None,
            tip: None,
            below: None,
            hit_full_rect: false,
        }
    }
    pub fn width(mut self, px: f32) -> Self {
        self.size[0] = Some(px);
        self
    }
    pub fn height(mut self, px: f32) -> Self {
        self.size[1] = Some(px);
        self
    }
    pub fn grow(mut self, weight: f32) -> Self {
        self.grow = weight;
        self
    }
    pub fn control_text_size(mut self, size: f32) -> Self {
        self.control_text_size = size;
        self
    }
    pub fn padding(self, px: f32) -> Self {
        self.padding_xy(px, px)
    }
    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.padding = [x, y];
        self
    }
    pub fn gap(mut self, px: f32) -> Self {
        self.gap = px;
        self
    }
    pub fn align_x(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
    pub fn slant(mut self, slant: f32) -> Self {
        self.slant = slant;
        self
    }
    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.surface = Some(style);
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn action(mut self, action: A) -> Self {
        self.action = Some(action);
        self
    }
    /// Use the full unslanted allocation for hit testing.
    pub fn hit_full_rect(mut self) -> Self {
        self.hit_full_rect = true;
        self
    }
    pub fn slot(mut self, id: S) -> Self {
        self.slot = Some(id);
        self
    }
    /// Reserve vertical space for an overlay that physically occludes this slot.
    pub fn below(mut self, overlay: S) -> Self {
        self.below = Some(overlay);
        self
    }
    pub fn hints(mut self, hints: &[&'static str]) -> Self {
        self.content = Content::InlineHints(hints.to_vec());
        self
    }
    pub fn tip(mut self, text: String) -> Self {
        self.tip = Some(text);
        self
    }
    pub fn children(mut self, children: impl IntoIterator<Item = Node<S, A>>) -> Self {
        self.children = children.into_iter().collect();
        self
    }
}

pub fn row<S, A>(children: impl IntoIterator<Item = Node<S, A>>) -> Node<S, A> {
    let mut node = column(children);
    node.flow = Flow::Row;
    node
}
pub fn column<S, A>(children: impl IntoIterator<Item = Node<S, A>>) -> Node<S, A> {
    Node::new(Content::Empty).children(children)
}
pub fn stack<S, A>(children: impl IntoIterator<Item = Node<S, A>>) -> Node<S, A> {
    let mut node = column(children);
    node.flow = Flow::Stack;
    node
}
pub fn panel<S, A>(children: impl IntoIterator<Item = Node<S, A>>) -> Node<S, A> {
    Node::new(Content::Panel(THEME.palette.panel)).children(children)
}
pub fn field<S, A>(id: S, color: u32) -> Node<S, A> {
    Node::new(Content::Panel(color))
        .slot(id)
        .slant(THEME.slant.editor)
}
pub fn scroll_list<S, A>(
    id: S,
    offset: f32,
    row_height: f32,
    children: impl IntoIterator<Item = Node<S, A>>,
) -> Node<S, A> {
    Node::new(Content::Scroll { offset, row_height })
        .slot(id)
        .children(children)
}
pub fn label<S, A>(text: impl Into<String>, size: f32, color: u32) -> Node<S, A> {
    Node::new(Content::Label(text.into(), size, color))
}
pub fn button<S, A>(text: impl Into<String>) -> Node<S, A> {
    Node::new(Content::Button(text.into()))
        .align_x(Align::Center)
        .style(ButtonStyle::Secondary)
}
pub fn folder_tabs<S, A>(
    tabs: impl IntoIterator<Item = Node<S, A>>,
    body: Node<S, A>,
) -> Node<S, A> {
    let body = surface(
        THEME.palette.tab_surface,
        THEME.palette.panel_border,
        THEME.radius.small,
    )
    .padding(THEME.space.sm)
    .children([body]);
    Node::new(Content::FolderTabs(Box::new(body)))
        .children(tabs)
        .padding_xy(4.0, 0.0)
        .gap(THEME.space.xs)
}
pub fn folder_tab<S, A>(text: impl Into<String>, selected: bool) -> Node<S, A> {
    choice(Choice::FolderTab, text, selected)
}
pub fn segmented<S, A>(items: impl IntoIterator<Item = Node<S, A>>) -> Node<S, A> {
    Node::new(Content::Segmented)
        .children(items)
        .padding(2.0)
        .gap(2.0)
}
pub fn segment<S, A>(text: impl Into<String>, selected: bool) -> Node<S, A> {
    choice(Choice::Segment, text, selected)
}
pub fn group<S, A>(
    title: impl Into<String>,
    children: impl IntoIterator<Item = Node<S, A>>,
) -> Node<S, A> {
    let header = label(title, THEME.text.small, THEME.palette.accent).height(18.0);
    surface(
        THEME.palette.group_bg,
        THEME.palette.group_border,
        THEME.radius.button,
    )
    .padding_xy(THEME.space.sm, THEME.space.xs)
    .gap(THEME.space.xs)
    .children(std::iter::once(header).chain(children))
}
fn surface<S, A>(fill: u32, border: u32, radius: f32) -> Node<S, A> {
    Node::new(Content::Surface {
        fill,
        border,
        radius,
    })
    .slant(THEME.slant.editor)
}
fn choice<S, A>(kind: Choice, text: impl Into<String>, selected: bool) -> Node<S, A> {
    Node::new(Content::Choice(kind, text.into()))
        .align_x(Align::Center)
        .selected(selected)
}
pub fn toggle<S, A>(text: impl Into<String>, checked: bool) -> Node<S, A> {
    Node::new(Content::Toggle(text.into(), checked)).style(ButtonStyle::Toggle)
}
pub fn slider<S, A>(text: impl Into<String>, value: impl Into<String>, amount: f32) -> Node<S, A> {
    Node::new(Content::Slider {
        label: text.into(),
        value: value.into(),
        amount,
    })
    .style(ButtonStyle::Ghost)
}
pub fn color_swatch<S, A>(color: u32) -> Node<S, A> {
    Node::new(Content::Swatch(color))
}
pub fn divider<S, A>() -> Node<S, A> {
    Node::new(Content::Divider).height(1.0)
}
pub fn spacer<S, A>() -> Node<S, A> {
    Node::new(Content::Empty)
}
pub fn slot<S, A>(id: S) -> Node<S, A> {
    spacer().slot(id)
}

fn inner(rect: Rect, [x, y]: [f32; 2]) -> Rect {
    Rect::new(
        rect.left() + x,
        rect.top() + y,
        rect.right() - x,
        rect.bottom() - y,
    )
    .intersect(rect)
}

fn fitted_panel(rect: Rect, slant: f32, max_shift: f32) -> (Rect, f32) {
    let shift = (rect.height() * 0.5 * slant.abs())
        .min(max_shift)
        .min(rect.width() * 0.2);
    let slant = slant.signum() * shift * 2.0 / rect.height().max(1.0);
    (inner(rect, [shift + 1.5, 1.5]), slant)
}

fn child_layout<S, A>(
    flow: Flow,
    children: Vec<Node<S, A>>,
    rect: Rect,
    gap: f32,
) -> impl Iterator<Item = (Node<S, A>, Rect)> {
    let axis = usize::from(!matches!(flow, Flow::Row));
    let lengths = [rect.width(), rect.height()];
    let gap = gap.min(lengths[axis] / children.len().max(1) as f32);
    let available = (lengths[axis] - gap * children.len().saturating_sub(1) as f32).max(0.0);
    let fixed: f32 = children.iter().filter_map(|child| child.size[axis]).sum();
    let scale = (available / fixed.max(f32::EPSILON)).min(1.0);
    let unit = (available - fixed).max(0.0)
        / children
            .iter()
            .filter(|child| child.size[axis].is_none())
            .map(|child| child.grow)
            .sum::<f32>()
            .max(f32::EPSILON);
    let origin = [rect.left(), rect.top()];
    let mut cursor = origin[axis];
    children.into_iter().map(move |child| {
        let mut size: [f32; 2] =
            std::array::from_fn(|i| child.size[i].unwrap_or(lengths[i]).min(lengths[i]));
        let mut start = origin;
        if !matches!(flow, Flow::Stack) {
            size[axis] = child.size[axis].map_or(unit * child.grow, |size| size * scale);
            start[axis] = cursor;
            cursor += size[axis] + gap;
        }
        (
            child,
            Rect::new(start[0], start[1], start[0] + size[0], start[1] + size[1]),
        )
    })
}

struct Paint<A> {
    rect: Rect,
    clip: Rect,
    tip: Option<A>,
    drawing: Drawing,
}

enum Drawing {
    Panel(u32, u32, f32, f32, f32),
    Label(String, TextStyle),
    InlineHints(Vec<&'static str>),
    Toggle(bool, f32),
    Slider(f32, f32),
}

impl<A> Paint<A> {
    fn draw(&self, painter: &mut Painter<'_>) -> bool {
        let p = &THEME.palette;
        let r = self.rect;
        match &self.drawing {
            Drawing::Panel(fill, border, radius, width, slant) => {
                painter.panel(r, *fill, *border, *radius, *width, *slant);
            }
            Drawing::Label(text, style) => {
                return painter.label_aligned(text, r, THEME.space.xs, *style);
            }
            Drawing::InlineHints(hints) => {
                let size = THEME.text.small;
                let baseline = painter.atlas.baseline(r, size);
                let padding = THEME.space.sm;
                let mut x = r.left() + padding;
                for hint in hints {
                    let width = painter.atlas.measure(hint, size);
                    if x + width > r.right() - padding {
                        break;
                    }
                    painter.text(hint, [x, baseline], size, p.muted, r);
                    x += width + THEME.space.md;
                }
            }
            Drawing::Toggle(checked, slant) => {
                let track = if *checked { p.toggle_on } else { p.toggle_off };
                painter.panel(
                    r,
                    track,
                    p.button_border,
                    THEME.radius.pill,
                    THEME.border.button,
                    *slant,
                );
                let diameter = (r.height().min(r.width()) - 6.0).max(0.0);
                let x = if *checked {
                    r.right() - 3.0 - diameter
                } else {
                    r.left() + 3.0
                };
                let y = r.center_y() - diameter * 0.5;
                painter.panel(
                    Rect::new(x, y, x + diameter, y + diameter),
                    p.knob,
                    0,
                    THEME.radius.pill,
                    0.0,
                    0.0,
                );
            }
            Drawing::Slider(amount, slant) => {
                let x = r.left() + r.width() * amount;
                painter.panel(
                    r,
                    p.field,
                    p.panel_border,
                    THEME.radius.pill,
                    THEME.border.button,
                    *slant,
                );
                painter.panel(
                    Rect::new(r.left(), r.top(), x, r.bottom()),
                    p.accent,
                    0,
                    THEME.radius.pill,
                    0.0,
                    *slant,
                );
                let y = r.center_y();
                painter.panel(
                    Rect::new(x - 6.0, y - 6.0, x + 6.0, y + 6.0),
                    p.knob,
                    p.active_border,
                    THEME.radius.pill,
                    THEME.border.button,
                    0.0,
                );
            }
        }
        false
    }

    fn label_metrics(&self) -> Option<(&str, Rect, f32, f32, f32)> {
        let Drawing::Label(text, style) = &self.drawing else {
            return None;
        };
        Some((
            text,
            self.rect.intersect(self.clip),
            style.size,
            style.slant,
            THEME.space.xs,
        ))
    }
}

/// The pointer state for an action, supplied by the caller during layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerState {
    #[default]
    Idle,
    Hovered,
    Pressed,
}

struct LayoutBuilder<'a, S, A> {
    layout: &'a mut ResolvedLayout<S, A>,
    pointer_state: &'a dyn Fn(A) -> PointerState,
}

impl<S: Copy + Eq + Hash, A: Copy + Eq> LayoutBuilder<'_, S, A> {
    fn place(
        &mut self,
        mut node: Node<S, A>,
        rect: Rect,
        parent_clip: Rect,
        inherited_tip: Option<A>,
    ) {
        let mut rect = rect;
        if let Some(overlay) = node.below
            && let Some(obstacle) = self.layout.slots.get(&overlay)
            && rect.intersect(*obstacle).has_area()
        {
            let top = (obstacle.bottom() + THEME.space.xs).min(rect.bottom());
            rect = Rect::new(rect.left(), top, rect.right(), rect.bottom());
        }
        let clip = rect.intersect(parent_clip);
        let tip = if let (Some(action), Some(text)) = (node.action, node.tip.take()) {
            if clip.has_area() {
                self.layout.tips.push((action, clip, text));
            }
            Some(action)
        } else {
            inherited_tip
        };
        if let Some(id) = node.slot {
            if clip.has_area() {
                self.layout.slots.insert(id, clip);
            }
            if let Content::Scroll { offset, row_height } = node.content {
                self.place_list(id, node.children, rect, clip, offset, row_height);
                return;
            }
        }

        let (shape, slant) = if node.surface.is_some() || matches!(node.content, Content::Panel(_))
        {
            // Limit the overhang of tall panels so narrow hosts still have space for their content.
            fitted_panel(rect, node.slant, THEME.space.md * 0.65)
        } else {
            (rect, node.slant)
        };
        let (hit_rect, hit_slant) = if node.hit_full_rect {
            (rect, 0.0)
        } else {
            (shape, slant)
        };
        if let Some(action) = node.action
            && clip.has_area()
            && hit_rect.has_area()
            && !node.disabled
        {
            self.layout.hits.push(HitRegion {
                action,
                rect: hit_rect,
                clip: if matches!(node.content, Content::Choice(..)) {
                    parent_clip
                } else {
                    clip
                },
                slant: hit_slant,
            });
        }
        if let Some(style) = node.surface {
            let colors = style.colors(self.button_state(&node));
            self.add(
                shape,
                clip,
                Drawing::Panel(
                    colors.fill,
                    colors.border,
                    THEME.radius.button,
                    colors.border_width,
                    slant,
                ),
            );
            self.place_control(&node, shape, clip, colors.text, tip);
        } else {
            match node.content {
                Content::FolderTabs(body) => {
                    let bottom = (rect.top() + 36.0).min(rect.bottom());
                    let strip = Rect::new(rect.left(), rect.top(), rect.right(), bottom);
                    let strip = inner(strip, node.padding);
                    let mut active = Vec::new();
                    for (tab, bounds) in child_layout(Flow::Row, node.children, strip, node.gap) {
                        if tab.selected {
                            active.push((tab, bounds));
                        } else {
                            self.place(tab, bounds, clip, tip);
                        }
                    }
                    let body_rect = Rect::new(rect.left(), bottom, rect.right(), rect.bottom());
                    self.place(*body, body_rect, clip, tip);
                    for (tab, bounds) in active {
                        self.place(tab, bounds, clip, tip);
                    }
                    return;
                }
                Content::Segmented => {
                    self.place_segmented(node, rect, clip, tip);
                    return;
                }
                Content::Choice(kind, _) => self.place_choice(&node, kind, rect, parent_clip, tip),
                Content::Surface {
                    fill,
                    border,
                    radius,
                } => self.add(
                    rect,
                    clip,
                    Drawing::Panel(fill, border, radius, THEME.border.panel, node.slant),
                ),
                Content::Panel(fill) => self.add(
                    shape,
                    clip,
                    Drawing::Panel(
                        fill,
                        THEME.palette.panel_border,
                        THEME.radius.panel,
                        THEME.border.panel,
                        slant,
                    ),
                ),
                Content::InlineHints(hints) => self.add(rect, clip, Drawing::InlineHints(hints)),
                Content::Divider => self.add(
                    rect,
                    clip,
                    Drawing::Panel(THEME.palette.divider, 0, 0.0, 0.0, 0.0),
                ),
                Content::Swatch(color) => {
                    let (bounds, slant) = fitted_panel(rect, node.slant, THEME.space.sm);
                    self.add(
                        bounds.inset(THEME.space.sm),
                        clip,
                        Drawing::Panel(
                            color,
                            THEME.palette.button_border,
                            THEME.radius.small,
                            THEME.border.button,
                            slant,
                        ),
                    );
                }
                Content::Label(text, size, color) => {
                    self.add_label(
                        clip,
                        rect,
                        text,
                        TextStyle {
                            size,
                            color,
                            align: node.align,
                            slant: node.slant,
                        },
                        tip,
                    );
                }
                _ => {}
            }
        }
        let content = inner(rect, node.padding);
        self.place_children(node.flow, node.children, content, clip, node.gap, tip);
    }

    fn button_state(&self, node: &Node<S, A>) -> ButtonState {
        let pointer = node.action.map(self.pointer_state).unwrap_or_default();
        if node.disabled {
            ButtonState::Disabled
        } else if pointer == PointerState::Pressed {
            ButtonState::Pressed
        } else if node.selected {
            ButtonState::Active
        } else if pointer == PointerState::Hovered {
            ButtonState::Hover
        } else {
            ButtonState::Normal
        }
    }

    fn place_segmented(&mut self, node: Node<S, A>, rect: Rect, clip: Rect, tip: Option<A>) {
        let p = &THEME.palette;
        let slant = node.slant;
        let track = inner(rect, [rect.height() * 0.5 * slant.abs(), 0.0]);
        self.add(
            track,
            clip,
            Drawing::Panel(
                p.segment_track,
                p.panel_border,
                THEME.radius.button + 1.0,
                THEME.border.panel,
                slant,
            ),
        );
        let row = inner(track, node.padding);
        let mut previous_inactive: Option<Rect> = None;
        for (item, bounds) in child_layout(Flow::Row, node.children, row, node.gap) {
            if let Some(previous) = previous_inactive
                && !item.selected
            {
                let x = (previous.right() + bounds.left()) * 0.5;
                let y = row.center_y();
                let half_height = row.height() * 0.55 * 0.5;
                self.add(
                    Rect::new(x - 0.5, y - half_height, x + 0.5, y + half_height),
                    clip,
                    Drawing::Panel(p.divider, 0, 0.0, 0.0, slant),
                );
            }
            previous_inactive = (!item.selected).then_some(bounds);
            self.place(item, bounds, clip, tip);
        }
    }

    fn place_choice(
        &mut self,
        node: &Node<S, A>,
        kind: Choice,
        rect: Rect,
        clip: Rect,
        tip: Option<A>,
    ) {
        if !rect.intersect(clip).has_area() {
            return;
        }
        let p = &THEME.palette;
        let slant = node.slant;
        let state = self.button_state(node);
        let hovered = matches!(state, ButtonState::Hover | ButtonState::Pressed);
        let color = if !node.disabled && (node.selected || hovered) {
            p.text
        } else {
            p.muted
        };
        match kind {
            Choice::FolderTab => self.paint_folder_tab(rect, clip, slant, node.selected, hovered),
            Choice::Segment => {
                let (fill, border, width) = if node.selected {
                    (p.active, p.active_border, THEME.border.active)
                } else if hovered {
                    (p.hover, 0, 0.0)
                } else {
                    (0, 0, 0.0)
                };
                if fill != 0 {
                    self.add(
                        rect,
                        clip,
                        Drawing::Panel(fill, border, THEME.radius.small, width, slant),
                    );
                }
            }
        }
        self.place_control(node, rect, clip, color, tip);
    }

    fn paint_folder_tab(
        &mut self,
        rect: Rect,
        clip: Rect,
        slant: f32,
        active: bool,
        hovered: bool,
    ) {
        let p = &THEME.palette;
        let (fill, border, overlap) = if active {
            (p.tab_surface, p.panel_border, 1.5)
        } else {
            (
                if hovered { p.hover } else { p.tab_inactive },
                p.tab_inactive_border,
                0.0,
            )
        };
        let extension = 8.0;
        // 下へ延長しても、せん断の中心の移動を相殺して見た目と当たり判定を揃える。
        let shift = extension * 0.5 * slant;
        let panel = Rect::new(
            rect.left() - shift,
            rect.top(),
            rect.right() - shift,
            rect.bottom() + extension,
        );
        let tab_clip = Rect::new(
            clip.left(),
            clip.top(),
            clip.right(),
            rect.bottom() + overlap,
        )
        .intersect(clip);
        self.add(
            panel,
            tab_clip,
            Drawing::Panel(fill, border, THEME.radius.button, THEME.border.panel, slant),
        );
        if active {
            let top = rect.top() + 1.5;
            let bottom = top + 2.5;
            let inset = 5.0;
            let shift = (rect.center_y() - (top + bottom) * 0.5) * slant;
            let accent = Rect::new(
                rect.left() + inset + shift,
                top,
                rect.right() - inset + shift,
                bottom,
            );
            let accent_clip = Rect::new(clip.left(), rect.top(), clip.right(), bottom + 1.0);
            self.add(
                accent,
                tab_clip.intersect(accent_clip),
                Drawing::Panel(p.accent, 0, 0.0, 0.0, slant),
            );
        }
    }

    fn place_list(
        &mut self,
        id: S,
        children: Vec<Node<S, A>>,
        rect: Rect,
        clip: Rect,
        offset: f32,
        height: f32,
    ) {
        // Reserve the right edge for the scroll thumb. Children shear inside their cells.
        let list_rect =
            Rect::new(rect.left(), rect.top(), rect.right() - 7.0, rect.bottom()).intersect(clip);
        let mut list = ScrollList {
            rect: list_rect,
            height,
            count: children.len(),
            scroll: 0.0,
        };
        list.scroll = list.clamp(offset);
        let visible = list.visible(list.scroll);
        for (index, node) in children.into_iter().enumerate() {
            // A captured slider still needs its track geometry after scrolling offscreen.
            if visible.contains(&index) || node.has_slider() {
                let rect = list.row(index, list.scroll);
                let rect = Rect::new(
                    rect.left(),
                    rect.top(),
                    rect.right(),
                    rect.bottom() - THEME.space.xs,
                );
                self.place(node, rect, list_rect, None);
            }
        }
        if let Some(thumb) = list.thumb() {
            self.add(
                thumb,
                clip,
                Drawing::Panel(THEME.palette.accent, 0, THEME.radius.pill, 0.0, 0.0),
            );
        }
        self.layout.lists.insert(id, list);
    }

    fn place_children(
        &mut self,
        flow: Flow,
        children: Vec<Node<S, A>>,
        rect: Rect,
        clip: Rect,
        gap: f32,
        tip: Option<A>,
    ) {
        if children.is_empty() {
            return;
        }
        for (child, bounds) in child_layout(flow, children, rect, gap) {
            if clip.has_area() || child.has_slider() {
                self.place(child, bounds, clip, tip);
            }
        }
    }

    fn place_control(
        &mut self,
        node: &Node<S, A>,
        rect: Rect,
        clip: Rect,
        color: u32,
        tip: Option<A>,
    ) {
        let slant = node.slant;
        let style = TextStyle {
            size: node.control_text_size,
            color,
            align: node.align,
            slant,
        };
        match &node.content {
            Content::Button(text) | Content::Choice(_, text) => {
                self.add_label(clip, rect, text.clone(), style, tip);
            }
            Content::Toggle(text, on) => {
                let right = (rect.right() - THEME.space.md).max(rect.left());
                let left = (right - 36.0).max(rect.left());
                let y = rect.center_y();
                self.add(
                    Rect::new(left, y - 9.0, right, y + 9.0).intersect(rect),
                    clip,
                    Drawing::Toggle(*on, slant),
                );
                let label = Rect::new(
                    rect.left() + THEME.space.xs,
                    rect.top(),
                    left - THEME.space.xs,
                    rect.bottom(),
                )
                .intersect(rect);
                self.add_label(clip, label, text.clone(), style, tip);
            }
            Content::Slider {
                label,
                value,
                amount,
            } => {
                let content = rect.inset(THEME.space.md).intersect(rect);
                let track = Rect::new(
                    content.left(),
                    rect.bottom() - 12.0,
                    content.right(),
                    rect.bottom() - 6.0,
                )
                .intersect(rect);
                if let Some(action) = node.action {
                    self.layout.tracks.push(SliderTrack {
                        action,
                        rect: track,
                    });
                }
                self.add(track, clip, Drawing::Slider(*amount, slant));
                let right = (rect.right() - 118.0).max(rect.left() + rect.width() * 0.5);
                let top = rect.top();
                let bottom = (track.top() - 1.0).max(top);
                self.add_label(
                    clip,
                    Rect::new(rect.left(), top, right, bottom),
                    label.clone(),
                    style,
                    tip,
                );
                self.add_label(
                    clip,
                    Rect::new(right, top, rect.right(), bottom),
                    value.clone(),
                    TextStyle {
                        size: THEME.text.small,
                        color: THEME.palette.accent,
                        align: Align::Right,
                        slant,
                    },
                    tip,
                );
            }
            _ => {}
        }
    }

    fn add(&mut self, rect: Rect, clip: Rect, drawing: Drawing) {
        if rect.has_area() && clip.has_area() {
            self.layout.paint.push(Paint {
                rect,
                clip,
                drawing,
                tip: None,
            });
        }
    }

    fn add_label(
        &mut self,
        clip: Rect,
        rect: Rect,
        text: String,
        style: TextStyle,
        tip: Option<A>,
    ) {
        if !text.is_empty() && rect.intersect(clip).has_area() {
            self.layout.paint.push(Paint {
                rect,
                clip,
                drawing: Drawing::Label(text, style),
                tip,
            });
        }
    }
}
