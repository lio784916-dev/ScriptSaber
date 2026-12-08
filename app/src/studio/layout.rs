use crate::{
    FrameHand, Viewport,
    authoring::TempoChange,
    editor::TEXT_ROW,
    layout::{ScrollList, control_row},
    ui::Rect,
};

use super::{DisplayMode, Page};

pub(super) const GUTTER: f32 = 67.0;
const SHORTCUT_HEIGHT: f32 = 24.0;
const PREVIEW_ROW: f32 = 29.0;
const GROUP_GAP: f32 = 5.0;
const HEADING_HEIGHT: f32 = 23.0;
const SWING_HEIGHT: f32 = HEADING_HEIGHT + PREVIEW_ROW;
const TRIAL_HEIGHT: f32 = HEADING_HEIGHT + 5.0 * PREVIEW_ROW;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    Page(Page),
    Back,
    Revert,
    Save,
    Source,
    Undo,
    Redo,
    Diagnostic(usize),
    Candidate(usize),
    StepStart,
    StepBack,
    StepNext,
    StepEnd,
    StepSource,
    Display(DisplayMode),
    Tempo(TempoChange),
    Hand(FrameHand),
    Event(usize),
    ResetEvents,
    File,
    Request,
    CopyPrompt,
    CopyCommandPrompt,
    PasteSource,
    PasteCommands,
    CopySession,
    ImportSession,
}

pub(super) struct Layout {
    pub viewport: Rect,
    pub title: Rect,
    pub status: Rect,
    pub source: Rect,
    pub code: Rect,
    pub shortcuts: Rect,
    pub details: Rect,
    pub detail_list: ScrollList,
    pub preview: Rect,
    pub display_heading: Rect,
    pub step_heading: Rect,
    pub swing_heading: Rect,
    pub swing_info: Rect,
    pub trial_heading: Rect,
    pub hand_heading: Rect,
    pub combo_info: Rect,
    pub share: Rect,
    pub session_heading: Rect,
    pub controls: Vec<(Control, Rect)>,
}

impl Layout {
    pub fn new(view: Viewport, page: Page) -> Self {
        use Control::*;
        let viewport = Rect::new(0.0, 0.0, view.width, view.height);
        let outer = viewport.inset(12.0);
        let split = view.width >= 960.0;
        let right = outer.right();
        let left = outer.left();
        let width = outer.width();
        let top = outer.top();
        let bottom = outer.bottom();
        let stacked_header = view.width < 465.0;
        let action_y = if stacked_header { top + 39.0 } else { top };
        let action_width = width.min(300.0);
        let title = Rect::new(
            left,
            top,
            if stacked_header {
                right
            } else {
                right - action_width - 5.0
            },
            top + 36.0,
        );
        let status = Rect::new(left, bottom - 32.0, right, bottom);
        let body = Rect::new(left, action_y + 82.0, right, status.top() - 4.0);
        let mut layout = Self {
            viewport,
            title,
            status,
            source: Rect::default(),
            code: Rect::default(),
            shortcuts: Rect::default(),
            details: Rect::default(),
            detail_list: ScrollList {
                rect: Rect::default(),
                height: TEXT_ROW,
            },
            preview: Rect::default(),
            display_heading: Rect::default(),
            step_heading: Rect::default(),
            swing_heading: Rect::default(),
            swing_info: Rect::default(),
            trial_heading: Rect::default(),
            hand_heading: Rect::default(),
            combo_info: Rect::default(),
            share: Rect::default(),
            session_heading: Rect::default(),
            controls: Vec::new(),
        };
        let row = |x1, x2, y, height| Rect::new(x1, y, x2, y + height).intersect(viewport);
        let x = right - action_width;
        for (control, first, last) in [(Back, 0.0, 0.21), (Revert, 0.21, 0.49), (Save, 0.49, 1.0)] {
            layout.controls.push((
                control,
                row(
                    x + first * action_width,
                    x + last * action_width - 4.0,
                    action_y,
                    36.0,
                ),
            ));
        }
        let pages: &[Control] = if split {
            &[Page(super::Page::Source), Page(super::Page::Share)]
        } else {
            &[
                Page(super::Page::Source),
                Page(super::Page::Preview),
                Page(super::Page::Share),
            ]
        };
        layout.row(
            row(left, (left + 410.0).min(right), action_y + 41.0, 34.0),
            pages,
        );
        if page == super::Page::Share {
            let share = body.inset(10.0);
            layout.share = body;
            layout.controls.push((
                File,
                row(share.left(), share.right(), share.top() + 30.0, 35.0),
            ));
            layout.controls.push((
                Request,
                row(share.left(), share.right(), share.top() + 101.0, 35.0),
            ));
            let mut y = share.top() + 142.0;
            for (index, pair) in [
                [CopyPrompt, CopyCommandPrompt],
                [PasteSource, PasteCommands],
                [CopySession, ImportSession],
            ]
            .iter()
            .enumerate()
            {
                if index == 2 {
                    layout.session_heading = row(share.left(), share.right(), y + 2.0, 29.0);
                    y += 32.0;
                }
                let columns = if share.width() < 650.0 { 1 } else { 2 };
                for controls in pair.chunks(columns) {
                    layout.row(row(share.left(), share.right(), y, 34.0), controls);
                    y += 38.0;
                }
            }
            return layout;
        }
        if split || page == super::Page::Source {
            let right = if split {
                left + body.width() * 0.53 - 5.0
            } else {
                body.right()
            };
            layout.source = Rect::new(left, body.top(), right, body.bottom());
            let panel = layout.source.inset(7.0);
            let details_height = (body.height() * 0.25).clamp(106.0, 170.0);
            let code_top = panel.top() + 39.0;
            let shortcuts_bottom = (panel.bottom() - details_height).max(code_top);
            let code_bottom = if shortcuts_bottom - code_top >= TEXT_ROW + SHORTCUT_HEIGHT {
                shortcuts_bottom - SHORTCUT_HEIGHT
            } else {
                shortcuts_bottom
            };
            layout.code = Rect::new(panel.left(), code_top, panel.right(), code_bottom);
            layout.shortcuts =
                Rect::new(panel.left(), code_bottom, panel.right(), shortcuts_bottom);
            layout.details = Rect::new(
                panel.left(),
                layout.shortcuts.bottom() + 5.0,
                panel.right(),
                panel.bottom(),
            );
            layout.detail_list.rect = Rect::new(
                panel.left(),
                layout.details.top() + TEXT_ROW,
                panel.right() - 7.0,
                panel.bottom(),
            );
            layout.row(
                row(panel.left(), panel.right(), panel.top(), 34.0),
                &[Undo, Redo],
            );
            layout.controls.push((Source, layout.code));
        }
        if split || page == super::Page::Preview {
            let left = if split {
                left + body.width() * 0.53 + 5.0
            } else {
                left
            };
            layout.preview_panel(
                Rect::new(left, body.top(), body.right(), body.bottom()),
                split,
            );
        }
        layout
    }

    fn preview_panel(&mut self, pane: Rect, split: bool) {
        use Control::*;
        use TempoChange::{Faster, Slower};

        let dock_height = SWING_HEIGHT + GROUP_GAP + TRIAL_HEIGHT;
        let side_dock = !split && pane.width() >= 800.0 && pane.height() < 530.0;
        let plot_right = if side_dock {
            pane.left() + pane.width() * 0.51
        } else {
            pane.right()
        };
        let plot_row =
            |y, height| Rect::new(pane.left(), y, plot_right, y + height).intersect(pane);
        let top = pane.top();
        let display = plot_row(top, PREVIEW_ROW);
        let (heading, toggles) = if display.width() < 400.0 {
            (display, plot_row(top + PREVIEW_ROW, PREVIEW_ROW))
        } else {
            let fraction = if display.width() < 500.0 {
                68.0 / display.width()
            } else {
                0.23
            };
            split_row(display, fraction)
        };
        self.display_heading = heading;
        self.row(toggles, &DisplayMode::ALL.map(Display));

        let step_y = toggles.bottom() + GROUP_GAP;
        self.step_heading = plot_row(step_y, PREVIEW_ROW);
        self.controls.push((StepSource, self.step_heading));
        let mut y = step_y + PREVIEW_ROW;
        let columns = if plot_right - pane.left() >= 400.0 {
            4
        } else {
            2
        };
        for steps in [StepStart, StepBack, StepNext, StepEnd].chunks(columns) {
            self.row(plot_row(y, PREVIEW_ROW), steps);
            y += PREVIEW_ROW;
        }

        let preview_top = y + GROUP_GAP;
        let dock_top = if side_dock {
            top
        } else {
            (pane.bottom() - dock_height).max(preview_top + 20.0)
        };
        let preview_bottom = if side_dock {
            pane.bottom()
        } else {
            dock_top - GROUP_GAP
        };
        self.preview = plot_row(preview_top, (preview_bottom - preview_top).max(0.0));
        let dock_left = if side_dock {
            plot_right + 8.0
        } else {
            pane.left()
        };
        let dock_row =
            |y, height| Rect::new(dock_left, y, pane.right(), y + height).intersect(pane);

        (self.swing_heading, self.swing_info) = split_row(dock_row(dock_top, HEADING_HEIGHT), 0.55);
        y = dock_top + HEADING_HEIGHT;
        self.row(dock_row(y, PREVIEW_ROW), &[Tempo(Slower), Tempo(Faster)]);

        y += PREVIEW_ROW + GROUP_GAP;
        (self.trial_heading, self.combo_info) = split_row(dock_row(y, HEADING_HEIGHT), 0.45);
        y += HEADING_HEIGHT;
        let (hand, toggles) = split_row(dock_row(y, PREVIEW_ROW), 0.46);
        self.hand_heading = hand;
        self.row(toggles, &[Hand(FrameHand::Left), Hand(FrameHand::Right)]);
        for controls in [
            &[Event(0), Event(1)][..],
            &[Event(2), Event(3)],
            &[Event(5), Event(4)],
            &[ResetEvents],
        ] {
            y += PREVIEW_ROW;
            self.row(dock_row(y, PREVIEW_ROW), controls);
        }
    }

    fn row(&mut self, rect: Rect, controls: &[Control]) {
        self.controls.extend(control_row(rect, controls, |_| 1.0));
    }
}

fn split_row(rect: Rect, fraction: f32) -> (Rect, Rect) {
    let middle = rect.left() + rect.width() * fraction;
    (
        Rect::new(rect.left(), rect.top(), middle, rect.bottom()),
        Rect::new(middle, rect.top(), rect.right(), rect.bottom()),
    )
}
