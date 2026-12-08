use crate::{
    Pane,
    editor::TEXT_ROW,
    layout::{Layout as WorkspaceLayout, ScrollList, control_row, row},
    ui::Rect,
};

use super::{DisplayMode, SourcePage};

pub(super) const GUTTER: f32 = 67.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    Page(SourcePage),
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
    pub pane: Pane,
    pub viewport: Rect,
    pub status: Rect,
    pub source: Rect,
    pub code: Rect,
    pub shortcuts: Rect,
    pub details: Rect,
    pub detail_list: ScrollList,
    pub preview: Rect,
    pub step_heading: Rect,
    pub share: Rect,
    pub session_heading: Rect,
    pub controls: Vec<(Control, Rect)>,
}

impl Layout {
    pub fn new(workspace: &WorkspaceLayout, page: SourcePage) -> Self {
        use Control::*;

        let mut layout = Self {
            pane: workspace.pane,
            viewport: workspace.viewport,
            status: Rect::default(),
            source: Rect::default(),
            code: Rect::default(),
            shortcuts: Rect::default(),
            details: Rect::default(),
            detail_list: ScrollList {
                rect: Rect::default(),
                height: TEXT_ROW,
            },
            preview: workspace.preview,
            step_heading: Rect::default(),
            share: Rect::default(),
            session_heading: Rect::default(),
            controls: Vec::new(),
        };
        let preview_controls = workspace.source_preview_controls;
        if preview_controls.width() > 0.0 && preview_controls.height() > 0.0 {
            let top = preview_controls.top();
            layout.row(
                row(preview_controls, top, 32.0),
                &DisplayMode::ALL.map(Display),
            );
            layout.row(
                row(preview_controls, top + 35.0, 32.0),
                &[StepStart, StepBack, StepNext, StepEnd],
            );
            layout.step_heading = row(preview_controls, top + 70.0, 30.0);
            layout.controls.push((StepSource, layout.step_heading));
        }

        let body = workspace.tab_body;
        if body.width() <= 0.0 || body.height() <= 0.0 {
            return layout;
        }
        let top = body.top();
        let bottom = body.bottom();
        let actions = Rect::new(
            body.left(),
            top,
            body.right() - body.width() * 0.17 - 4.0,
            top + 34.0,
        )
        .intersect(body);
        layout.row(
            actions,
            &[
                Page(SourcePage::Edit),
                Page(SourcePage::Share),
                Save,
                Revert,
            ],
        );
        layout.status = row(body, (bottom - 28.0).max(top + 38.0), 28.0);
        let panel = Rect::new(
            body.left(),
            top + 39.0,
            body.right(),
            layout.status.top() - 4.0,
        )
        .intersect(body);
        if page == SourcePage::Share {
            layout.share = panel;
            let share = panel.inset(9.0).intersect(panel);
            let y = share.top();
            layout.controls.push((File, row(share, y + 27.0, 34.0)));
            layout.controls.push((Request, row(share, y + 91.0, 34.0)));
            layout.row(
                row(share, y + 132.0, 34.0),
                &[CopyPrompt, CopyCommandPrompt],
            );
            layout.row(row(share, y + 168.0, 34.0), &[PasteSource, PasteCommands]);
            layout.session_heading = row(share, y + 207.0, 29.0);
            layout.row(row(share, y + 237.0, 34.0), &[CopySession, ImportSession]);
        } else {
            layout.source = panel;
            let panel = panel.inset(7.0).intersect(panel);
            let code_top = panel.top() + 37.0;
            let details_height = (panel.height() * 0.25).clamp(82.0, 144.0);
            let shortcuts_bottom = (panel.bottom() - details_height).max(code_top);
            let code_bottom = (shortcuts_bottom - 24.0).max(code_top);
            layout.code = row(panel, code_top, code_bottom - code_top);
            layout.shortcuts = row(panel, code_bottom, shortcuts_bottom - code_bottom);
            layout.details = row(panel, shortcuts_bottom + 4.0, details_height);
            layout.detail_list.rect = Rect::new(
                panel.left(),
                layout.details.top() + TEXT_ROW,
                panel.right() - 7.0,
                layout.details.bottom(),
            )
            .intersect(layout.details);
            layout.row(row(panel, panel.top(), 34.0), &[Undo, Redo]);
            layout.controls.push((Source, layout.code));
        }
        layout
    }

    fn row(&mut self, rect: Rect, controls: &[Control]) {
        self.controls.extend(control_row(rect, controls, |_| 1.0));
    }
}
