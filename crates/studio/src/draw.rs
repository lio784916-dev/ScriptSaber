use scriptsaber_abi::{HostKind, Pane};
use scriptsaber_model::catalog::{ParameterForm, ParameterHint};
use scriptsaber_model::{Dimension, ValueType};

use scriptsaber_ui::{
    editor::{Editor, FONT_SIZE, LABEL_LIMIT, TEXT_ROW, single_line},
    engine::PointerState,
    painter::{Painter, Rect},
    theme::THEME,
};

use scriptsaber_views::{DetailItem, Language, Layout, SlotId, SourceView};

use super::{DisplayMode, Studio, StudioAction, section::Plane, source::text_left, syntax};

pub(super) const MUTED: u32 = THEME.palette.muted;
const ERROR: u32 = THEME.palette.error;
const ACCENT: u32 = THEME.palette.accent;
const TEXT: u32 = THEME.palette.text;
const ACTIVE: u32 = THEME.palette.active;
pub(super) const BUTTON_PADDING: f32 = THEME.space.xs;
pub(super) const HEADING_SIZE: f32 = THEME.text.subtitle;

impl Studio {
    pub fn pointer_state(&self, pane: Pane, action: StudioAction) -> PointerState {
        let pointer = self.pointers[pane as usize];
        if pointer.pressed == Some(action) {
            PointerState::Pressed
        } else if pointer.hover == Some(action) {
            PointerState::Hovered
        } else {
            PointerState::Idle
        }
    }

    pub fn diagnostic_target(&self, pane: Pane) -> Option<StudioAction> {
        self.pointers[pane as usize]
            .hover
            .filter(|action| matches!(action, StudioAction::Diagnostic(_)))
            .or(self.diagnostic_focus)
    }

    pub fn view_model(&self, language: Language, host: HostKind, editor: bool) -> SourceView {
        let tr = |en, ja| language.text(en, ja);
        let stale = self.session.selected_step().2;
        let frame_error = self.preview.frame_error.as_deref();
        let status = if !self.status.is_empty() {
            &self.status
        } else if stale {
            tr(
                "Showing the last valid geometry",
                "直近の有効な形状を表示中",
            )
        } else {
            frame_error.unwrap_or("")
        };
        let status = if self.dirty() {
            format!("* {}  {status}", self.file.text)
        } else {
            status.to_owned()
        };
        let count = self.source.diagnostics.len();
        let (detail_heading, details) = if !editor {
            (String::new(), Vec::new())
        } else if let Some(completion) = &self.source.completion {
            (
                format!(
                    "{}  {}",
                    tr("Completion", "入力補完"),
                    completion.candidates.len()
                ),
                completion
                    .candidates
                    .iter()
                    .enumerate()
                    .map(|(index, candidate)| DetailItem {
                        action: StudioAction::Candidate(index),
                        label: candidate.label.clone(),
                        selected: self.source.keyboard_completion && self.source.candidate == index,
                    })
                    .collect(),
            )
        } else {
            (
                format!("{}  {count}", tr("Diagnostics", "診断")),
                self.source
                    .diagnostics
                    .iter()
                    .enumerate()
                    .map(|(index, diagnostic)| {
                        let action = StudioAction::Diagnostic(index);
                        DetailItem {
                            action,
                            label: format!(
                                "{}:{}  {}",
                                diagnostic.line, diagnostic.column, diagnostic.message
                            ),
                            selected: self.diagnostic_focus == Some(action),
                        }
                    })
                    .collect(),
            )
        };
        SourceView {
            value_mode: self.value_mode,
            display: self.display_mode(),
            available_modes: DisplayMode::ALL.map(|mode| self.has_mode_data(mode)),
            section_is_rz: self
                .session
                .scene()
                .section
                .as_ref()
                .is_some_and(|section| section.plane == scriptsaber_lang::SectionPlane::Rz),
            step: self.step_caption(language),
            isolated: self.isolate_step,
            status: single_line(&status, LABEL_LIMIT),
            status_color: if frame_error.is_some() { ERROR } else { MUTED },
            shortcuts: if editor {
                self.shortcut_hints(language, host).collect()
            } else {
                Vec::new()
            },
            detail_heading,
            detail_color: if count == 0 { ACCENT } else { ERROR },
            detail_scroll: self.source.detail_scroll,
            details,
        }
    }

    pub fn draw_detail_tip(
        &mut self,
        painter: &mut Painter<'_>,
        panel: Rect,
        tip: Option<(Rect, &str)>,
    ) {
        if let Some((anchor, text)) = tip {
            self.diagnostic_tip.draw(painter, panel, anchor, text);
        } else {
            self.diagnostic_tip.reset();
        }
    }

    pub(super) fn step_caption(&self, language: Language) -> String {
        let (stop, steps, _) = self.session.selected_step();
        let mut caption = format!("{stop}/{steps}");
        if let Some(step) = self.session.selected_operation() {
            use std::fmt::Write as _;
            let line = match language {
                Language::En => format!("line {}", step.line),
                Language::Ja => format!("{} 行", step.line),
            };
            let _ = write!(caption, " · {line} · {} {}", step.operation, step.target);
        }
        caption
    }

    pub fn draw_slots(&mut self, painter: &mut Painter<'_>, layout: &Layout, language: Language) {
        let code = layout.slot(SlotId::CodeEditor);
        if code.has_area() {
            self.source.layout(&self.session, code, painter.atlas);
            self.source.detail_scroll = layout.list(SlotId::DetailList).scroll;
            self.reveal_step(code, painter.atlas);
            if let Some(caret) = self.draw_source(painter, code) {
                self.draw_signature(painter, code, caret);
            }
            if let Some(edit) = &self.literal {
                edit.ui.draw(painter, code, language == Language::En);
            }
        }
        let filename = layout.slot(SlotId::FileInput);
        if filename.has_area() {
            let placeholder = (self.focus != Some(StudioAction::File)).then_some("");
            painter.edit_field(filename, &self.file, placeholder, TEXT, ACCENT);
        }

        let stale = self.session.selected_step().2;
        let preview = layout.slot(SlotId::SourcePreviewContent);
        if preview.height() > 0.0 {
            if self.display_mode() == DisplayMode::Section {
                if let Some(section) = &self.session.scene().section {
                    let plane = self
                        .drag
                        .as_ref()
                        .map_or_else(|| Plane::new(preview, section), |drag| drag.plane);
                    plane.draw(painter, preview, section, stale);
                }
            } else if self.display_mode() == DisplayMode::Texture
                && let Some(texture) = self.session.step_texture()
            {
                self.texture.draw(painter, preview, texture);
            } else if self.display_mode() == DisplayMode::Material {
                let caption = layout.slot(SlotId::MaterialCaption);
                if caption.has_area() {
                    self.draw_material_caption(painter, caption, language);
                }
            }
        }
    }

    fn draw_material_caption(&self, painter: &mut Painter<'_>, caption: Rect, language: Language) {
        let Some(material) = self.session.step_material() else {
            return;
        };
        let value = material.value;
        let unlit = if value.unlit {
            language.text("  Unlit", "  無照明")
        } else {
            ""
        };
        let name = format!("{}{unlit}", material.name);
        let surface = format!("metallic {}  roughness {}", value.metallic, value.roughness);
        let response = format!("fresnel {}  emission {}", value.fresnel, value.emission);
        let values = format!("{surface}  {response}");
        let padding = THEME.space.xs;
        let available = (caption.width() - 2.0 * padding).max(0.0);
        let lines: &[&str] = if painter.atlas.measure(&values, 10.0) <= available {
            &[&name, &values]
        } else {
            &[&name, &surface, &response]
        };
        let height = caption.height() / lines.len() as f32;
        let size = height.min(10.0);
        for (index, line) in lines.iter().enumerate() {
            let top = caption.top() + index as f32 * height;
            let rect = Rect::new(caption.left(), top, caption.right(), top + height);
            painter.label(line, rect, padding, size, MUTED);
        }
    }

    pub(super) fn shortcut_hints(
        &self,
        language: Language,
        host: HostKind,
    ) -> impl Iterator<Item = &'static str> + use<> {
        let tr = |en, ja| language.text(en, ja);
        let hints = if self.literal.is_some() {
            tr(
                "Enter Apply\tEsc Cancel\tShift Fine",
                "Enter 確定\tEsc 取消\tShift 微調整",
            )
        } else if self.value_mode {
            tr(
                "Text locked\tClick a value\tDrag numbers",
                "本文ロック中\t値をクリック\t数値をドラッグ",
            )
        } else if !self.source.composing.is_empty() {
            tr("Esc Cancel composition", "Esc 変換取り消し")
        } else if self.source.keyboard_completion {
            tr(
                "↑↓ Select\tEnter/Tab Accept\tEsc Back to text",
                "↑↓ 選択\tEnter/Tab 確定\tEsc 本文へ",
            )
        } else if self.source.completion.is_some() {
            tr(
                "Ctrl+Space Select a suggestion\tEsc Close",
                "Ctrl+Space 候補を選ぶ\tEsc 閉じる",
            )
        } else if matches!(host, HostKind::Web) {
            tr(
                "Ctrl+Space Complete\tF2 Edit value\tCtrl/Cmd+Z/Y Undo/Redo\tCtrl/Cmd+A Select all",
                "Ctrl+Space 補完\tF2 値編集\tCtrl/Cmd+Z/Y 取り消し/やり直し\tCtrl/Cmd+A 全選択",
            )
        } else {
            tr(
                "Ctrl+Space Complete\tF2 Edit value\tCtrl+Z/Y Undo/Redo\tCtrl+A Select all",
                "Ctrl+Space 補完\tF2 値編集\tCtrl+Z/Y 取り消し/やり直し\tCtrl+A 全選択",
            )
        };
        hints.split('\t')
    }

    /// Returns the caret anchor when the caret is visible.
    fn draw_source(&self, painter: &mut Painter<'_>, rect: Rect) -> Option<Rect> {
        let mut caret_anchor = None;
        let previous_clip = painter.clip;
        painter.clip = rect;

        let x = text_left(rect);
        let content = Rect::new(x, rect.top(), rect.right(), rect.bottom());
        let display = &self.source.display;
        let source = display.text(self.session.editor_source());
        let preedit = display.composition_range();
        let caret = display.to_display(self.session.editor_cursor());
        let caret_row = self.source.caret_row(&self.session);
        let visible = (self.source.scroll / TEXT_ROW).floor() as usize;
        let end = visible + (rect.height() / TEXT_ROW).ceil() as usize + 1;
        let selection = if self.drag.is_none() {
            let range = self.source.range(&self.session);
            let start = display.to_display(range.start);
            let end = if !range.is_empty() && range.end == preedit.start {
                range.end
            } else {
                display.to_display(range.end)
            };
            start..end
        } else {
            caret..caret
        };
        let operation = self
            .session
            .selected_operation()
            .filter(|_| !self.session.selected_step().2);
        let first = display.rows.get(visible).map_or(0, |row| row.start);
        let offset = source[..first].rfind('\n').map_or(0, |index| index + 1);
        let mut tokens = syntax::tokens(&source[offset..]).peekable();
        for (index, row) in display.rows.iter().enumerate().take(end).skip(visible) {
            let y = rect.top() + index as f32 * TEXT_ROW - self.source.scroll;
            let (start, end) = (row.start, row.end);
            let row_rect = Rect::new(x, y, rect.right(), y + TEXT_ROW);
            let baseline = painter.atlas.baseline(row_rect, FONT_SIZE);
            let caret_on_row = self.focus == Some(StudioAction::Source) && index == caret_row;
            if caret_on_row {
                painter.fill(row_rect, THEME.palette.caret_row);
            }
            let diagnostic = self.drag.is_none()
                && self.source.diagnostics.iter().any(|diag| {
                    if let Some(number) = row.number {
                        return diag.line == number;
                    }
                    let first = display.to_display(diag.range.start);
                    let last = display.to_display(diag.range.end);
                    if first == last {
                        (start..end).contains(&first)
                    } else {
                        first < end && last > start
                    }
                });
            if let Some(number) = row.number {
                let label = number.to_string();
                let number_x = x - 6.0 - Editor::measure(&label, painter.atlas);
                painter.text(
                    &label,
                    [number_x, baseline],
                    FONT_SIZE,
                    if diagnostic { ERROR } else { MUTED },
                    Rect::new(rect.left(), rect.top(), x, rect.bottom()),
                );
            } else if diagnostic {
                painter.fill(
                    Rect::new(x - 7.0, y + 9.0, x - 4.0, y + TEXT_ROW - 9.0),
                    ERROR,
                );
            }
            let x_at = |painter: &Painter<'_>, offset: usize| {
                x + Editor::measure(&source[start..offset], painter.atlas)
            };
            painter.clip = content;
            if self.value_mode && self.drag.is_none() {
                let literals = &self.source.literals;
                let first = literals.partition_point(|lit| lit.range.end <= start);
                for lit in literals[first..]
                    .iter()
                    .take_while(|lit| lit.range.start < end)
                {
                    let left = x_at(painter, lit.range.start.max(start));
                    let right = x_at(painter, lit.range.end.min(end));
                    painter.fill(
                        Rect::new(left, y + TEXT_ROW - 2., right, y + TEXT_ROW),
                        ACCENT,
                    );
                }
            }
            let selected_start = selection.start.max(start);
            let selected_end = selection.end.min(end);
            let newline_selected = row.newline && selection.start <= end && selection.end > end;
            if selected_start < selected_end || newline_selected {
                let left = x_at(painter, selected_start);
                let extension = if newline_selected {
                    FONT_SIZE * 0.4
                } else {
                    0.0
                };
                let right = x_at(painter, selected_end) + extension;
                painter.fill(Rect::new(left, y + 1.0, right, y + TEXT_ROW - 1.0), ACTIVE);
            }
            if let Some(step) = operation {
                let first = display.to_display(step.call_span.start).max(start);
                let last = display.to_display(step.call_span.end).min(end);
                if first < last {
                    painter.fill(
                        Rect::new(
                            x_at(painter, first),
                            baseline + 2.0,
                            x_at(painter, last),
                            baseline + 4.0,
                        ),
                        ACCENT,
                    );
                }
            }
            let comp_start = preedit.start.max(start);
            let comp_end = preedit.end.min(end);
            let mut x_run = x;
            while let Some((range, color)) = tokens.peek() {
                let left = offset + range.start;
                let right = offset + range.end;
                if left >= end {
                    break;
                }
                let left = left.max(start);
                let mut paint_run = |from, to, color| {
                    if from < to {
                        let text = &source[from..to];
                        painter.text(text, [x_run, baseline], FONT_SIZE, color, content);
                        x_run += Editor::measure(text, painter.atlas);
                    }
                };
                let clipped_right = right.min(end);
                if left < comp_end && clipped_right > comp_start {
                    paint_run(left, clipped_right.min(comp_start), *color);
                    paint_run(left.max(comp_start), clipped_right.min(comp_end), ACCENT);
                    paint_run(left.max(comp_end), clipped_right, *color);
                } else {
                    paint_run(left, clipped_right, *color);
                }
                if right > end {
                    break;
                }
                tokens.next();
            }
            if comp_start < comp_end {
                painter.fill(
                    Rect::new(
                        x_at(painter, comp_start),
                        baseline + 4.0,
                        x_at(painter, comp_end),
                        baseline + 6.0,
                    ),
                    ACCENT,
                );
            }
            if caret_on_row {
                let caret_x = x_at(painter, caret.clamp(start, end));
                let caret_rect = Rect::new(caret_x, y + 2.0, caret_x + 1.5, y + TEXT_ROW - 2.0);
                painter.fill(caret_rect, ACCENT);
                caret_anchor = Some(Rect::new(caret_x, y, caret_x + 1.5, y + TEXT_ROW));
            }
            painter.clip = rect;
        }
        painter.clip = previous_clip;
        caret_anchor.filter(|_| self.drag.is_none())
    }

    /// Draws the enclosing call's expected arguments next to the caret,
    /// highlighting the argument being edited and describing it on a second line.
    fn draw_signature(&self, painter: &mut Painter<'_>, code: Rect, caret: Rect) {
        let Some(signature) = &self.source.signature else {
            return;
        };
        let mut segments = vec![(format!("{}(", signature.operation), MUTED)];
        for (index, parameter) in signature.parameters.iter().enumerate() {
            if index > 0 {
                segments.push((", ".to_owned(), MUTED));
            }
            let syntax = match parameter.form {
                ParameterForm::PositionalRest => {
                    format!("{}: {}…", parameter.name, type_label(parameter))
                }
                ParameterForm::Positional | ParameterForm::PositionalOrNamed => {
                    format!("{}: {}", parameter.name, type_label(parameter))
                }
                _ => format!("{} = {}", parameter.name, type_label(parameter)),
            };
            let syntax = if parameter.optional {
                format!("[{syntax}]")
            } else {
                syntax
            };
            let color = if signature.active_parameter == Some(index) {
                ACCENT
            } else {
                TEXT
            };
            segments.push((syntax, color));
        }
        segments.push((")".to_owned(), MUTED));

        let outer = code.inset(4.0);
        if !outer.has_area() {
            return;
        }
        let width = outer.width().min(640.0);
        let available = (width - 16.0).max(0.0);
        let mut rows: Vec<Vec<(String, u32)>> = vec![Vec::new()];
        let mut row_width = 0.0;
        for (segment, color) in segments {
            let measured = Editor::measure(&segment, painter.atlas);
            if row_width > 0.0 && row_width + measured > available {
                rows.push(Vec::new());
                row_width = 0.0;
            }
            row_width += measured;
            rows.last_mut().unwrap().push((segment, color));
        }
        let detail = signature
            .active_parameter
            .and_then(|index| signature.parameters.get(index))
            .and_then(range_label);
        let lines = rows.len() + usize::from(detail.is_some());
        let height = lines as f32 * TEXT_ROW + 8.0;
        let left = caret.left().clamp(outer.left(), outer.right() - width);
        let above = caret.top() - height - 2.0;
        let top = if above >= outer.top() {
            above
        } else {
            (caret.bottom() + 2.0).min(outer.bottom() - height)
        };
        let bounds = Rect::new(left, top, left + width, top + height);
        let previous = painter.clip;
        painter.clip = code;
        painter.panel(
            bounds,
            THEME.palette.tooltip_bg,
            ACCENT,
            THEME.radius.small,
            THEME.border.panel,
            THEME.slant.editor,
        );
        let clip = bounds.inset(4.0);
        for (index, row) in rows.iter().enumerate() {
            let y = bounds.top() + 4.0 + index as f32 * TEXT_ROW;
            let baseline = painter
                .atlas
                .baseline(Rect::new(0.0, y, 0.0, y + TEXT_ROW), FONT_SIZE);
            let mut x = bounds.left() + 8.0;
            for (segment, color) in row {
                painter.text(segment, [x, baseline], FONT_SIZE, *color, clip);
                x += Editor::measure(segment, painter.atlas);
            }
        }
        if let Some(detail) = detail {
            let y = bounds.top() + 4.0 + rows.len() as f32 * TEXT_ROW;
            let baseline = painter
                .atlas
                .baseline(Rect::new(0.0, y, 0.0, y + TEXT_ROW), FONT_SIZE);
            painter.text(
                &detail,
                [bounds.left() + 8.0, baseline],
                FONT_SIZE,
                MUTED,
                clip,
            );
        }
        painter.clip = previous;
    }
}

fn type_label(parameter: &ParameterHint) -> String {
    match parameter.alternative_type {
        Some(alternative) => format!(
            "{} or {}",
            parameter.value_type.label(),
            alternative.label()
        ),
        None => parameter.value_type.label().to_owned(),
    }
}

/// Describes the accepted range of a numeric argument in source units.
fn range_label(parameter: &ParameterHint) -> Option<String> {
    let range = parameter.range?;
    let unit = match parameter.value_type {
        ValueType::Number(Dimension::Length) => "m",
        ValueType::Number(Dimension::Angle) => "deg",
        ValueType::Number(Dimension::Time) => "s",
        _ => "",
    };
    let name = parameter.name;
    let lower = range.min.map(|min| {
        let op = if range.min_inclusive { "<=" } else { "<" };
        format!("{min}{unit} {op} ")
    });
    let upper = range.max.map(|max| {
        let op = if range.max_inclusive { "<=" } else { "<" };
        format!(" {op} {max}{unit}")
    });
    Some(format!(
        "{}{name}{}",
        lower.unwrap_or_default(),
        upper.unwrap_or_default()
    ))
}

pub(super) fn heading(painter: &mut Painter<'_>, rect: Rect, label: &str, divided: bool) {
    if divided {
        painter.fill(
            Rect::new(rect.left(), rect.top(), rect.right(), rect.top() + 1.0).intersect(rect),
            THEME.palette.divider,
        );
    }
    painter.label(label, rect, BUTTON_PADDING, HEADING_SIZE, ACCENT);
}
