use super::{
    painter::{Align, Painter, Rect, TextStyle},
    theme::{ButtonState, ButtonStyle, THEME},
    views::{Page, SlotId, UiAction},
};
use crate::Pane;
use std::collections::HashMap;

#[derive(Clone, Copy, Default)]
pub(crate) struct ScrollList {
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
pub(crate) struct HitRegion {
    pub action: UiAction,
    pub rect: Rect,
    pub clip: Rect,
    pub slant: f32,
}

impl HitRegion {
    pub fn contains(self, point: [f32; 2]) -> bool {
        self.clip.contains(point) && self.rect.contains_slanted(point, self.slant)
    }
}

#[derive(Default)]
pub(crate) struct SlotRects(HashMap<SlotId, Rect>);

impl SlotRects {
    pub fn get(&self, id: SlotId) -> Rect {
        self.0.get(&id).copied().unwrap_or_default()
    }
}

struct SliderTrack {
    action: UiAction,
    rect: Rect,
}

pub(crate) struct ResolvedLayout {
    pub pane: Pane,
    pub page: Page,
    pub viewport: Rect,
    pub hits: Vec<HitRegion>,
    pub slots: SlotRects,
    lists: HashMap<SlotId, ScrollList>,
    tracks: Vec<SliderTrack>,
    paint: Vec<Paint>,
    overlay: usize,
    overlay_hits: usize,
    pointer: Interaction,
    studio_pointer: Interaction,
    tips: Vec<(UiAction, Rect, String)>,
}

impl ResolvedLayout {
    pub fn new(
        base: Node,
        overlay: Option<Node>,
        viewport: Rect,
        pane: Pane,
        page: Page,
        pointer: Interaction,
        studio_pointer: Interaction,
    ) -> Self {
        let mut layout = Self {
            pane,
            page,
            viewport,
            hits: Vec::new(),
            slots: SlotRects::default(),
            lists: HashMap::new(),
            tracks: Vec::new(),
            paint: Vec::new(),
            overlay: 0,
            overlay_hits: 0,
            pointer,
            studio_pointer,
            tips: Vec::new(),
        };
        if let Some(overlay) = overlay {
            layout.place(overlay, viewport, viewport, None);
        }
        let overlay_paint = layout.paint.len();
        let overlay_hits = layout.hits.len();
        layout.place(base, viewport, viewport, None);
        layout.paint.rotate_left(overlay_paint);
        layout.hits.rotate_left(overlay_hits);
        layout.overlay = layout.paint.len() - overlay_paint;
        layout.overlay_hits = layout.hits.len() - overlay_hits;
        layout
    }

    pub fn slot(&self, id: SlotId) -> Rect {
        self.slots.get(id)
    }

    pub fn list(&self, id: SlotId) -> ScrollList {
        self.lists.get(&id).copied().unwrap_or_default()
    }

    pub fn hit(&self, point: [f32; 2]) -> Option<UiAction> {
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.contains(point))
            .map(|hit| hit.action)
    }

    pub fn hit_overlay(&self, point: [f32; 2]) -> Option<UiAction> {
        self.hits[self.overlay_hits..]
            .iter()
            .rev()
            .find(|hit| hit.contains(point))
            .map(|hit| hit.action)
    }

    pub fn amount(&self, action: UiAction, x: f32) -> Option<f32> {
        let track = self
            .tracks
            .iter()
            .find(|track| track.action == action)?
            .rect;
        (track.width() > 0.0).then(|| ((x - track.left()) / track.width()).clamp(0.0, 1.0))
    }

    pub fn paint_base(
        &self,
        painter: &mut Painter<'_>,
        target: Option<UiAction>,
    ) -> Option<(Rect, &str)> {
        painter.fill(self.viewport, THEME.palette.bg);
        self.draw(painter, &self.paint[..self.overlay], target)
    }

    pub fn paint_overlay(&self, painter: &mut Painter<'_>) {
        self.draw(painter, &self.paint[self.overlay..], None);
    }

    fn draw(
        &self,
        painter: &mut Painter<'_>,
        commands: &[Paint],
        target: Option<UiAction>,
    ) -> Option<(Rect, &str)> {
        let mut clipped = false;
        let previous = painter.clip;
        for command in commands {
            painter.clip = command.clip;
            let cut = command.draw(painter);
            clipped |= cut && command.tip.is_some() && command.tip == target;
        }
        painter.clip = previous;
        if clipped {
            let (_, rect, text) = self
                .tips
                .iter()
                .find(|(action, _, _)| Some(*action) == target)?;
            Some((*rect, text))
        } else {
            None
        }
    }

    #[cfg(test)]
    pub fn hit_layers(&self) -> [&[HitRegion]; 2] {
        [
            &self.hits[..self.overlay_hits],
            &self.hits[self.overlay_hits..],
        ]
    }

    #[cfg(test)]
    pub fn labels(&self) -> impl Iterator<Item = (&str, Rect, f32, f32, f32)> {
        self.paint.iter().filter_map(Paint::label_metrics)
    }

    #[cfg(test)]
    pub fn action_rect(&self, action: UiAction) -> Option<Rect> {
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

enum Content {
    Empty,
    Panel(u32),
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

pub(crate) struct Node {
    flow: Flow,
    content: Content,
    children: Vec<Node>,
    size: [Option<f32>; 2],
    padding: [f32; 2],
    gap: f32,
    grow: f32,
    align: Align,
    slant: f32,
    surface: Option<ButtonStyle>,
    selected: bool,
    disabled: bool,
    action: Option<UiAction>,
    slot: Option<SlotId>,
    tip: Option<String>,
    below: Option<SlotId>,
}

impl Node {
    fn new(content: Content) -> Self {
        Self {
            flow: Flow::Column,
            content,
            children: Vec::new(),
            size: [None; 2],
            padding: [0.0; 2],
            gap: 0.0,
            grow: 1.0,
            align: Align::Left,
            slant: THEME.slant.ui,
            surface: None,
            selected: false,
            disabled: false,
            action: None,
            slot: None,
            tip: None,
            below: None,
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
    pub fn action(mut self, action: UiAction) -> Self {
        self.action = Some(action);
        self
    }
    pub fn slot(mut self, id: SlotId) -> Self {
        self.slot = Some(id);
        self
    }
    /// Reserve vertical space for an overlay that physically occludes this slot.
    pub fn below(mut self, overlay: SlotId) -> Self {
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
    pub fn children(mut self, children: impl IntoIterator<Item = Node>) -> Self {
        self.children = children.into_iter().collect();
        self
    }
}

pub(crate) fn row(children: impl IntoIterator<Item = Node>) -> Node {
    let mut node = column(children);
    node.flow = Flow::Row;
    node
}
pub(crate) fn column(children: impl IntoIterator<Item = Node>) -> Node {
    Node::new(Content::Empty).children(children)
}
pub(crate) fn stack(children: impl IntoIterator<Item = Node>) -> Node {
    let mut node = column(children);
    node.flow = Flow::Stack;
    node
}
pub(crate) fn panel(children: impl IntoIterator<Item = Node>) -> Node {
    Node::new(Content::Panel(THEME.palette.panel)).children(children)
}
pub(crate) fn field(id: SlotId) -> Node {
    Node::new(Content::Panel(THEME.palette.field))
        .slot(id)
        .slant(THEME.slant.editor)
}
pub(crate) fn scroll_list(
    id: SlotId,
    offset: f32,
    row_height: f32,
    children: impl IntoIterator<Item = Node>,
) -> Node {
    Node::new(Content::Scroll { offset, row_height })
        .slot(id)
        .children(children)
}
pub(crate) fn label(text: impl Into<String>, size: f32, color: u32) -> Node {
    Node::new(Content::Label(text.into(), size, color))
}
pub(crate) fn button(text: impl Into<String>) -> Node {
    Node::new(Content::Button(text.into()))
        .align_x(Align::Center)
        .style(ButtonStyle::Secondary)
}
pub(crate) fn tab(text: impl Into<String>, selected: bool) -> Node {
    button(text).style(ButtonStyle::Tab).selected(selected)
}
pub(crate) fn toggle(text: impl Into<String>, checked: bool) -> Node {
    Node::new(Content::Toggle(text.into(), checked)).style(ButtonStyle::Toggle)
}
pub(crate) fn slider(text: impl Into<String>, value: impl Into<String>, amount: f32) -> Node {
    Node::new(Content::Slider {
        label: text.into(),
        value: value.into(),
        amount,
    })
    .style(ButtonStyle::Ghost)
}
pub(crate) fn color_swatch(color: u32) -> Node {
    Node::new(Content::Swatch(color))
}
pub(crate) fn divider() -> Node {
    Node::new(Content::Divider).height(1.0)
}
pub(crate) fn spacer() -> Node {
    Node::new(Content::Empty)
}
pub(crate) fn slot(id: SlotId) -> Node {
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

struct Paint {
    rect: Rect,
    clip: Rect,
    tip: Option<UiAction>,
    drawing: Drawing,
}

enum Drawing {
    Panel(u32, u32, f32, f32, f32),
    Label(String, TextStyle),
    InlineHints(Vec<&'static str>),
    Toggle(bool, f32),
    Slider(f32, f32),
}

impl Paint {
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

    #[cfg(test)]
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

#[derive(Clone, Copy, Default)]
pub(crate) struct Interaction {
    pub hover: Option<UiAction>,
    pub pressed: Option<UiAction>,
}

impl ResolvedLayout {
    fn place(
        &mut self,
        mut node: Node,
        rect: Rect,
        parent_clip: Rect,
        inherited_tip: Option<UiAction>,
    ) {
        let mut rect = rect;
        if let Some(overlay) = node.below
            && let Some(obstacle) = self.slots.0.get(&overlay)
            && rect.intersect(*obstacle).has_area()
        {
            let top = (obstacle.bottom() + THEME.space.xs).min(rect.bottom());
            rect = Rect::new(rect.left(), top, rect.right(), rect.bottom());
        }
        let clip = rect.intersect(parent_clip);
        let tip = if let (Some(action), Some(text)) = (node.action, node.tip.take()) {
            if clip.has_area() {
                self.tips.push((action, clip, text));
            }
            Some(action)
        } else {
            inherited_tip
        };
        if let Some(id) = node.slot {
            if clip.has_area() {
                self.slots.0.insert(id, clip);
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
        let (hit_rect, hit_slant) = if matches!(
            node.action,
            Some(UiAction::Studio(
                super::views::StudioAction::Source
                    | super::views::StudioAction::File
                    | super::views::StudioAction::Request
            ))
        ) {
            (rect, THEME.slant.editor)
        } else {
            (shape, slant)
        };
        if let Some(action) = node.action
            && clip.has_area()
            && hit_rect.has_area()
            && !node.disabled
        {
            self.hits.push(HitRegion {
                action,
                rect: hit_rect,
                clip,
                slant: hit_slant,
            });
        }
        if let Some(style) = node.surface {
            let pointer = if matches!(node.action, Some(UiAction::Studio(_))) {
                self.studio_pointer
            } else {
                self.pointer
            };
            let state = if node.disabled {
                ButtonState::Disabled
            } else if node.action.is_some() && pointer.pressed == node.action {
                ButtonState::Pressed
            } else if node.selected {
                ButtonState::Active
            } else if node.action.is_some() && pointer.hover == node.action {
                ButtonState::Hover
            } else {
                ButtonState::Normal
            };
            let colors = style.colors(state);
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

    fn place_list(
        &mut self,
        id: SlotId,
        children: Vec<Node>,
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
            if visible.contains(&index)
                || (node.action.is_some() && matches!(node.content, Content::Slider { .. }))
            {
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
        self.lists.insert(id, list);
    }

    fn place_children(
        &mut self,
        flow: Flow,
        children: Vec<Node>,
        rect: Rect,
        clip: Rect,
        gap: f32,
        tip: Option<UiAction>,
    ) {
        if children.is_empty() || !clip.has_area() {
            return;
        }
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
        for child in children {
            let mut size: [f32; 2] =
                std::array::from_fn(|i| child.size[i].unwrap_or(lengths[i]).min(lengths[i]));
            let mut start = origin;
            if !matches!(flow, Flow::Stack) {
                size[axis] = child.size[axis].map_or(unit * child.grow, |size| size * scale);
                start[axis] = cursor;
                cursor += size[axis] + gap;
            }
            self.place(
                child,
                Rect::new(start[0], start[1], start[0] + size[0], start[1] + size[1]),
                clip,
                tip,
            );
        }
    }

    fn place_control(
        &mut self,
        node: &Node,
        rect: Rect,
        clip: Rect,
        color: u32,
        tip: Option<UiAction>,
    ) {
        let slant = node.slant;
        let style = TextStyle {
            size: THEME.text.control,
            color,
            align: node.align,
            slant,
        };
        match &node.content {
            Content::Button(text) => self.add_label(clip, rect, text.clone(), style, tip),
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
                    self.tracks.push(SliderTrack {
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
            self.paint.push(Paint {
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
        tip: Option<UiAction>,
    ) {
        if !text.is_empty() && rect.intersect(clip).has_area() {
            self.paint.push(Paint {
                rect,
                clip,
                drawing: Drawing::Label(text, style),
                tip,
            });
        }
    }
}
