use scriptsaber_core::{
    FrameHand,
    analysis::{
        Dimension, ValueType,
        completion::{ParameterForm, ParameterHint},
    },
};

use crate::{
    App, HostKind,
    editor::{Editor, FONT_SIZE, LABEL_LIMIT, TEXT_ROW, single_line},
    settings::Language,
    ui::{Painter, Rect, UiMesh, ellipsize, rgba},
};

use super::{
    DisplayMode, Page, Studio,
    layout::{Control, Layout},
    section::Plane,
    source::text_left,
};

const BACKGROUND: u32 = rgba(0x101720);
const PANEL: u32 = rgba(0x1c2632);
const FIELD: u32 = rgba(0x0c1219);
const BUTTON: u32 = rgba(0x34465b);
const HOVER: u32 = rgba(0x465e75);
const ACTIVE: u32 = rgba(0x36688a);
const ACCENT: u32 = rgba(0x8dd2fa);
const TEXT: u32 = rgba(0xf1f6fb);
pub(super) const MUTED: u32 = rgba(0xb5c5d4);
const ERROR: u32 = rgba(0xf3ad95);
const TOGGLE: u32 = rgba(0x24384a);
const DESTRUCTIVE: u32 = rgba(0x663738);
const DESTRUCTIVE_HOVER: u32 = rgba(0x804646);
pub(super) const BUTTON_PADDING: f32 = 3.0;
pub(super) const HEADING_SIZE: f32 = 17.0;
const SHORTCUT_SIZE: f32 = 16.5;
const SHORTCUT_PADDING: f32 = 6.0;
const SHORTCUT_GAP: f32 = 8.0;

impl App {
    pub(crate) fn render_studio(&mut self) {
        let studio = self.studio.as_mut().expect("rendering Studio");
        let layout = Layout::new(self.views[crate::Pane::Main as usize], studio.page);
        if layout.code.height() > 0.0 {
            studio
                .source
                .layout(&studio.session, layout.code, &self.atlas);
        }
        let mut painter = Painter {
            mesh: UiMesh::default(),
            atlas: &mut self.atlas,
            clip: layout.viewport,
        };
        studio.draw(&mut painter, &layout, self.settings.language, self.host);
        self.meshes[crate::Pane::Main as usize] = painter.mesh;
    }
}

impl Studio {
    pub(super) fn control_size(control: Control, rect: Rect) -> f32 {
        if matches!(control, Control::Display(_)) && rect.width() < 98.0 {
            15.0
        } else if matches!(control, Control::Display(_)) && rect.width() < 120.0 {
            18.0
        } else {
            FONT_SIZE
        }
    }

    pub(super) fn control_caption(control: Control, language: Language) -> Option<&'static str> {
        use Control::*;
        let tr = |en, ja| language.text(en, ja);
        Some(match control {
            Page(super::Page::Source) => tr("Source", "ソース"),
            Page(super::Page::Preview) => tr("Preview", "プレビュー"),
            Page(super::Page::Share) => tr("Share", "共有"),
            Back => tr("Back", "戻る"),
            Revert => tr("Revert", "破棄"),
            Save => tr("Save & apply", "保存して適用"),
            Undo => tr("Undo", "元に戻す"),
            Redo => tr("Redo", "やり直す"),
            StepStart => tr("First", "先頭"),
            StepBack => tr("Previous", "前へ"),
            StepNext => tr("Next", "次へ"),
            StepEnd => tr("Last", "末尾"),
            Display(DisplayMode::Section) => tr("XY section", "XY 断面"),
            Display(DisplayMode::Preview) => tr("3D preview", "3D 表示"),
            Display(DisplayMode::Texture) => tr("Texture", "テクスチャ"),
            Display(DisplayMode::Material) => tr("Material", "材質"),
            Tempo(change) => change.caption(language),
            Hand(FrameHand::Left) => tr("Left", "左手"),
            Hand(FrameHand::Right) => tr("Right", "右手"),
            Event(0) => tr("Note cut", "成功カット"),
            Event(1) => tr("Wrong direction", "方向違い"),
            Event(2) => tr("Wrong hand", "手違い"),
            Event(3) => tr("Bomb", "ボム"),
            Event(4) => tr("Full combo", "フルコンボ"),
            Event(_) => tr("Combo +1", "コンボ +1"),
            ResetEvents => tr("Clear trial history", "試射履歴を消去"),
            CopyPrompt => tr("Copy prompt for source", "本文用プロンプトをコピー"),
            CopyCommandPrompt => tr("Copy prompt for commands", "コマンド用プロンプトをコピー"),
            PasteSource => tr("Paste source reply", "本文の回答を貼り付け"),
            PasteCommands => tr("Paste command reply", "コマンドの回答を貼り付け"),
            CopySession => tr("Copy session TOML", "セッション TOML をコピー"),
            ImportSession => tr("Import session TOML", "セッション TOML を読み込む"),
            _ => return None,
        })
    }

    pub(super) fn step_caption(&self, language: Language) -> String {
        let (stop, steps, _) = self.session.selected_step();
        let mut caption = format!("{} {stop}/{steps}", language.text("Step", "ステップ"));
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

    fn draw(
        &mut self,
        painter: &mut Painter<'_>,
        layout: &Layout,
        language: Language,
        host: HostKind,
    ) {
        let tr = |en, ja| language.text(en, ja);
        let (_, _, stale) = self.session.selected_step();
        let view = self.session.view_settings();
        let screenshot_status = self.preview.frame_error.as_deref().unwrap_or("");
        let status = if self.status.is_empty() {
            if stale {
                tr(
                    "Showing the last valid geometry",
                    "直近の有効な形状を表示中",
                )
            } else {
                screenshot_status
            }
        } else {
            &self.status
        };
        painter.fill(layout.viewport, BACKGROUND);
        painter.fill(layout.source, PANEL);
        painter.fill(layout.preview, FIELD);
        painter.fill(layout.share, PANEL);
        painter.fill(layout.status, PANEL);
        let name = format!(
            "Studio  /  {}",
            single_line(self.session.name(), LABEL_LIMIT)
        );
        text(painter, layout.title, &name, ACCENT);
        text(
            painter,
            layout.status,
            &single_line(status, LABEL_LIMIT),
            if self.preview.frame_error.is_some() {
                ERROR
            } else {
                MUTED
            },
        );

        for &(control, rect) in &layout.controls {
            use Control::*;
            if matches!(control, File | Request) {
                let editor = if control == File {
                    &self.file
                } else {
                    &self.request
                };
                painter.fill(rect, FIELD);
                let placeholder = (self.focus != Some(control)).then_some("");
                painter.edit_field(rect, editor, placeholder, TEXT, ACCENT);
                continue;
            }
            let Some(caption) = Self::control_caption(control, language) else {
                continue;
            };
            let selected = match control {
                Page(page) => self.page == page,
                Display(mode) => mode == self.display_mode,
                Hand(hand) => self.hand == hand,
                _ => false,
            };
            self.button(painter, rect, control, caption, selected);
        }

        if self.page == Page::Share {
            let rect = layout.share.inset(10.0);
            for (y, label) in [
                (0.0, tr("Save as", "保存するファイル名")),
                (71.0, tr("AI request", "AI に相談する内容")),
            ] {
                text(
                    painter,
                    Rect::new(
                        rect.left(),
                        rect.top() + y,
                        rect.right(),
                        rect.top() + y + 29.0,
                    ),
                    label,
                    ACCENT,
                );
            }
            text(
                painter,
                layout.session_heading,
                tr("Session sharing", "セッション共有"),
                ACCENT,
            );
            return;
        }
        let mut tip = None;
        if layout.code.height() > 0.0 {
            let caret = self.draw_source(painter, layout);
            let shortcuts = layout.shortcuts;
            let mut x = shortcuts.left() + SHORTCUT_PADDING;
            for hint in self.shortcut_hints(language, host) {
                let width = painter.atlas.measure(hint, SHORTCUT_SIZE);
                if x + width > shortcuts.right() - SHORTCUT_PADDING {
                    break;
                }
                painter.text(
                    hint,
                    [x, shortcuts.baseline(SHORTCUT_SIZE)],
                    SHORTCUT_SIZE,
                    MUTED,
                    shortcuts,
                );
                x += width + SHORTCUT_GAP;
            }
            tip = self.draw_details(painter, layout, language);
            if let Some(caret) = caret {
                self.draw_signature(painter, layout.code, caret);
            }
        }
        if layout.preview.height() > 0.0 {
            heading(painter, layout.display_heading, tr("Display", "表示"), true);
            heading(
                painter,
                layout.step_heading,
                &self.step_caption(language),
                true,
            );
            heading(
                painter,
                layout.swing_heading,
                tr("Swing playback", "スイング再生"),
                true,
            );
            heading(
                painter,
                layout.swing_info,
                &view.swing.tempo_label(language),
                true,
            );
            heading(
                painter,
                layout.trial_heading,
                tr("Trial events", "試射"),
                true,
            );
            let combo = format!("{} {}", tr("Combo", "現在コンボ"), self.session.combo());
            heading(painter, layout.combo_info, &combo, true);
            heading(
                painter,
                layout.hand_heading,
                tr("Trial hand", "試射する手"),
                false,
            );
            if self.display_mode == DisplayMode::Section {
                if let Some(section) = &self.session.scene().section {
                    let plane = self
                        .drag
                        .as_ref()
                        .map_or_else(|| Plane::new(layout.preview, section), |drag| drag.plane);
                    plane.draw(painter, layout.preview, section, stale);
                } else {
                    let help = tr(
                        "Select a path or primitive step.",
                        "パスか基本図形のステップを選択してください",
                    );
                    text(
                        painter,
                        Rect::new(
                            layout.preview.left(),
                            layout.preview.top(),
                            layout.preview.right(),
                            layout.preview.top() + 30.0,
                        ),
                        help,
                        MUTED,
                    );
                }
            } else if self.display_mode == DisplayMode::Texture {
                self.texture.draw(
                    painter,
                    layout.preview,
                    self.session.inspected_texture(),
                    language,
                );
            } else if self.display_mode == DisplayMode::Material {
                self.draw_material_caption(painter, layout.preview, language);
            }
        }
        if let Some((anchor, text)) = tip {
            self.diagnostic_tip
                .draw(painter, layout.source, anchor, &text);
        } else {
            self.diagnostic_tip.reset();
        }
    }

    fn draw_material_caption(&self, painter: &mut Painter<'_>, pane: Rect, language: Language) {
        let caption = Rect::new(
            pane.left(),
            pane.top(),
            pane.right(),
            DisplayMode::Material.scene_clip(pane).top(),
        );
        let Some(material) = self.session.inspected_material() else {
            text(
                painter,
                caption,
                language.text("No materials", "材質はありません"),
                MUTED,
            );
            return;
        };
        let value = material.value;
        let lighting = if value.lighting_enabled {
            ""
        } else {
            language.text("  Unlit", "  無照明")
        };
        let values = format!(
            " · metallic {} roughness {} fresnel {} emission {}{lighting}",
            value.metallic, value.roughness, value.fresnel, value.emission,
        );
        let available = (caption.width() - 2.0 * BUTTON_PADDING).max(0.0);
        let values_width = painter.atlas.measure(&values, 1.0);
        let name_width = painter.atlas.measure(&material.name, 1.0);
        let size = ((available - 1.0) / (values_width + name_width.min(values_width * 0.45)))
            .clamp(8.0, 16.0);
        let name = ellipsize(
            painter.atlas,
            &material.name,
            (available - painter.atlas.measure(&values, size)).max(0.0),
            size,
        );
        painter.label(
            &format!("{name}{values}"),
            caption,
            BUTTON_PADDING,
            size,
            MUTED,
        );
    }

    fn button(
        &self,
        painter: &mut Painter<'_>,
        rect: Rect,
        control: Control,
        label: &str,
        selected: bool,
    ) -> bool {
        let color = if self.pending_save.is_some() {
            FIELD
        } else if control == Control::ResetEvents {
            if self.pressed == Some(control) || self.hover == Some(control) {
                DESTRUCTIVE_HOVER
            } else {
                DESTRUCTIVE
            }
        } else if self.pressed == Some(control) || selected || matches!(control, Control::Save) {
            ACTIVE
        } else if self.hover == Some(control) {
            HOVER
        } else if matches!(
            control,
            Control::Page(_) | Control::Display(_) | Control::Hand(_)
        ) {
            TOGGLE
        } else {
            BUTTON
        };
        painter.fill(rect, color);
        painter.label(
            label,
            rect,
            BUTTON_PADDING,
            Self::control_size(control, rect),
            TEXT,
        )
    }

    /// Draws the source text and returns the caret's row-height anchor when it is visible.
    pub(super) fn shortcut_hints(
        &self,
        language: Language,
        host: HostKind,
    ) -> impl Iterator<Item = &'static str> + use<> {
        let tr = |en, ja| language.text(en, ja);
        let hints = if !self.source.composing.is_empty() {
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
                "Ctrl+Space Complete\tCtrl/Cmd+Z/Y Undo/Redo\tCtrl/Cmd+A Select all",
                "Ctrl+Space 補完\tCtrl/Cmd+Z/Y 取り消し/やり直し\tCtrl/Cmd+A 全選択",
            )
        } else {
            tr(
                "Ctrl+Space Complete\tCtrl+Z/Y Undo/Redo\tCtrl+A Select all",
                "Ctrl+Space 補完\tCtrl+Z/Y 取り消し/やり直し\tCtrl+A 全選択",
            )
        };
        hints.split('\t')
    }

    fn draw_source(&self, painter: &mut Painter<'_>, layout: &Layout) -> Option<Rect> {
        let rect = layout.code;
        let mut caret_anchor = None;
        let previous_clip = painter.clip;
        painter.clip = rect;
        painter.fill(rect, FIELD);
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
        for (index, row) in display.rows.iter().enumerate().take(end).skip(visible) {
            let y = rect.top() + index as f32 * TEXT_ROW - self.source.scroll;
            let (start, end) = (row.start, row.end);
            let row_rect = Rect::new(x, y, rect.right(), y + TEXT_ROW);
            let baseline = row_rect.baseline(FONT_SIZE);
            let caret_on_row = self.focus == Some(Control::Source) && index == caret_row;
            if caret_on_row {
                painter.fill(row_rect, rgba(0x192a36));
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
            let color = if row.comment { MUTED } else { TEXT };
            let comp_start = preedit.start.max(start);
            let comp_end = preedit.end.min(end);
            if comp_start < comp_end {
                let left = x_at(painter, comp_start);
                let right = x_at(painter, comp_end);
                painter.text(
                    &source[start..comp_start],
                    [x, baseline],
                    FONT_SIZE,
                    color,
                    content,
                );
                painter.text(
                    &source[comp_start..comp_end],
                    [left, baseline],
                    FONT_SIZE,
                    ACCENT,
                    content,
                );
                painter.text(
                    &source[comp_end..end],
                    [right, baseline],
                    FONT_SIZE,
                    color,
                    content,
                );
                painter.fill(
                    Rect::new(left, baseline + 4.0, right, baseline + 6.0),
                    ACCENT,
                );
            } else {
                painter.text(
                    &source[start..end],
                    [x, baseline],
                    FONT_SIZE,
                    color,
                    content,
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
        painter.fill(bounds, ACCENT);
        painter.fill(bounds.inset(1.0), rgba(0x172838));
        let clip = bounds.inset(4.0);
        for (index, row) in rows.iter().enumerate() {
            let y = bounds.top() + 4.0 + index as f32 * TEXT_ROW;
            let baseline = Rect::new(0.0, y, 0.0, y + TEXT_ROW).baseline(FONT_SIZE);
            let mut x = bounds.left() + 8.0;
            for (segment, color) in row {
                painter.text(segment, [x, baseline], FONT_SIZE, *color, clip);
                x += Editor::measure(segment, painter.atlas);
            }
        }
        if let Some(detail) = detail {
            let y = bounds.top() + 4.0 + rows.len() as f32 * TEXT_ROW;
            let baseline = Rect::new(0.0, y, 0.0, y + TEXT_ROW).baseline(FONT_SIZE);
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

    fn draw_details(
        &self,
        painter: &mut Painter<'_>,
        layout: &Layout,
        language: Language,
    ) -> Option<(Rect, String)> {
        let tr = |en, ja| language.text(en, ja);
        let count = self.source.diagnostics.len();
        let heading = match &self.source.completion {
            Some(completion) => {
                let title = tr("Completion", "入力補完");
                format!("{title}  {}", completion.candidates.len())
            }
            None => format!("{}  {count}", tr("Diagnostics", "診断")),
        };
        let rect = layout.details;
        text(
            painter,
            Rect::new(rect.left(), rect.top(), rect.right(), rect.top() + TEXT_ROW),
            &heading,
            if count == 0 { ACCENT } else { ERROR },
        );
        let tip_control = match self.hover {
            Some(control @ Control::Diagnostic(_)) => Some(control),
            _ => self.diagnostic_focus,
        };
        let mut tip = None;
        let previous = painter.clip;
        painter.clip = layout.detail_list.rect;
        for (control, rect) in self.detail_rows(layout) {
            let (label, selected) = match control {
                Control::Candidate(index) => {
                    let candidate = &self.source.completion.as_ref().unwrap().candidates[index];
                    (
                        candidate.label.clone(),
                        self.source.keyboard_completion && self.source.candidate == index,
                    )
                }
                Control::Diagnostic(index) => {
                    let diagnostic = &self.source.diagnostics[index];
                    (
                        format!(
                            "{}:{}  {}",
                            diagnostic.line, diagnostic.column, diagnostic.message
                        ),
                        self.diagnostic_focus == Some(control),
                    )
                }
                _ => unreachable!(),
            };
            if self.button(painter, rect, control, &label, selected) && tip_control == Some(control)
            {
                tip = Some((rect.intersect(layout.detail_list.rect), label));
            }
        }
        painter.clip = previous;
        if let Some(thumb) = layout
            .detail_list
            .thumb(self.source.detail_scroll, self.detail_count())
        {
            painter.fill(thumb, ACCENT);
        }
        tip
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

pub(super) fn text(painter: &mut Painter<'_>, rect: Rect, text: &str, color: u32) {
    painter.label(text, rect, 6.0, FONT_SIZE, color);
}

pub(super) fn heading(painter: &mut Painter<'_>, rect: Rect, label: &str, divided: bool) {
    if divided {
        painter.fill(
            Rect::new(rect.left(), rect.top(), rect.right(), rect.top() + 1.0).intersect(rect),
            BUTTON,
        );
    }
    painter.label(label, rect, BUTTON_PADDING, HEADING_SIZE, ACCENT);
}
