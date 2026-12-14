use scriptsaber_abi::{ActionKind, HostKind, IoResult, Pane};

use scriptsaber_ui::{
    Key,
    editor::{
        Editor, LABEL_LIMIT, single_line,
        text_area::{TextArea, TextInput},
    },
    painter::Painter,
    theme::THEME,
};
use serde::Deserialize;
use serde_json::json;

use crate::{App, IO_LIMIT, Input};
use scriptsaber_views::{AiAction, Language, Layout, SlotId, UiAction};

use scriptsaber_studio::ai::protocol::{Activity, Host, Origin, capture_rect, chat_guide};

#[derive(Default)]
pub(crate) struct State {
    pub host: Host,
    agent: bool,
    focus: Option<AiAction>,
    command: TextInput<IO_LIMIT>,
    request: Editor,
    result: TextArea,
    result_kind: ResultKind,
    prompt: TextArea,
    activity: TextArea,
    log: Activity,
    pending_read: Option<(u32, bool, Option<scriptsaber_studio::PasteTarget>)>,
    pending_capture: Option<u32>,
    capture_size: Option<[u32; 2]>,
    pending_copy: Option<u32>,
}

#[derive(Default, PartialEq, Eq)]
enum ResultKind {
    #[default]
    Empty,
    Text,
    Error,
    Capturing,
    Saving,
    Image,
}

#[derive(Deserialize)]
struct CaptureSize {
    width: u32,
    height: u32,
}

impl State {
    pub fn is_agent(&self, host: HostKind) -> bool {
        host == HostKind::Desktop && self.agent
    }

    pub fn has_result(&self) -> bool {
        matches!(
            self.result_kind,
            ResultKind::Text | ResultKind::Error | ResultKind::Image
        )
    }

    pub fn is_focused(&self) -> bool {
        self.focus.is_some()
    }

    pub fn capturing_preview(&self) -> bool {
        self.pending_capture.is_some()
    }

    pub fn blur(&mut self) {
        self.focus = None;
        self.command.preedit.clear();
        self.request.preedit.clear();
        self.cancel_paste();
    }

    pub(crate) fn cancel_paste(&mut self) {
        self.pending_read = None;
    }

    #[cfg(test)]
    pub(crate) fn activity_for_test(&self) -> &std::collections::VecDeque<String> {
        self.log.history_for_test()
    }

    pub fn record_agent_activity(&mut self, name: &str, detail: &str) {
        self.activity.replace(self.log.record(name, detail));
        self.activity.scroll = f32::MAX;
    }

    pub fn draw(
        &mut self,
        painter: &mut Painter<'_>,
        layout: &Layout,
        host: HostKind,
        lang: Language,
    ) {
        let p = &THEME.palette;
        if self.is_agent(host) {
            painter.edit_field(
                layout.slot(SlotId::AiRequest),
                &self.request,
                (self.focus != Some(AiAction::Request)).then_some(""),
                p.text,
                p.accent,
            );
            self.refresh_prompt();
            self.prompt
                .draw(painter, layout.slot(SlotId::AiPrompt), p.text);
            let activity = layout.slot(SlotId::AiActivity);
            if self.activity.text.is_empty() {
                painter.label(
                    lang.text("No agent activity yet", "実行履歴はまだありません"),
                    activity,
                    8.0,
                    THEME.text.small,
                    p.muted,
                );
            } else {
                self.activity.draw(painter, activity, p.text);
            }
        } else {
            self.command.draw(
                painter,
                layout.slot(SlotId::AiCommand),
                self.focus == Some(AiAction::Command),
            );
            let color = if self.result_kind == ResultKind::Error {
                p.error
            } else {
                p.text
            };
            self.result
                .draw(painter, layout.slot(SlotId::AiResult), color);
        }
    }

    fn refresh_prompt(&mut self) {
        let prompt = self.host.prompt(&self.request.text);
        if self.prompt.text != prompt {
            self.prompt.replace(prompt);
        }
    }

    fn result(&mut self, text: String, kind: ResultKind) {
        self.pending_capture = None;
        self.result.replace(text);
        self.result_kind = kind;
    }
}

impl App {
    pub(crate) fn ai_input(&mut self, input: &Input, layout: &Layout) {
        let state = &mut self.ai;
        if matches!(
            input,
            Input::Text(_) | Input::Preedit(_) | Input::Key(_) | Input::Select(_)
        ) {
            state.cancel_paste();
        }
        let rect = layout.slot(SlotId::AiCommand);
        let mut copy = None;
        let mut paste = false;
        match input {
            Input::FocusLost | Input::Key(Key::Escape) => state.blur(),
            Input::Press([x, y]) => {
                let point = [x * layout.viewport.width(), y * layout.viewport.height()];
                let focus = state.focus;
                state.blur();
                match layout.hit(point) {
                    Some(UiAction::Ai(AiAction::Command)) => {
                        state.command.click(rect, point, &self.atlas);
                        state.focus = Some(AiAction::Command);
                    }
                    Some(UiAction::Ai(AiAction::Request)) => {
                        state.request.focus_pointer(
                            layout.slot(SlotId::AiRequest),
                            point[0],
                            focus == Some(AiAction::Request),
                            &self.atlas,
                        );
                        state.focus = Some(AiAction::Request);
                    }
                    _ => {}
                }
            }
            Input::Scroll {
                position: [x, y],
                delta_y,
            } => {
                let point = [x * layout.viewport.width(), y * layout.viewport.height()];
                for (slot, area) in [
                    (SlotId::AiCommand, &mut state.command.area),
                    (SlotId::AiResult, &mut state.result),
                    (SlotId::AiPrompt, &mut state.prompt),
                    (SlotId::AiActivity, &mut state.activity),
                ] {
                    let rect = layout.slot(slot);
                    if rect.contains(point) {
                        let composing = (slot == SlotId::AiCommand)
                            .then_some((state.command.caret, state.command.preedit.as_str()));
                        area.layout(rect, composing, &self.atlas);
                        area.scroll_by(*delta_y, rect);
                        break;
                    }
                }
            }
            _ if state.focus == Some(AiAction::Command) => match input {
                Input::Text(text) => state.command.insert(text, rect, &self.atlas),
                Input::Preedit(text) => {
                    state.command.preedit = single_line(text, LABEL_LIMIT);
                    state.command.reveal(rect, &self.atlas);
                }
                Input::Key(Key::Paste) if state.command.preedit.is_empty() => paste = true,
                Input::Key(key) => copy = state.command.key(*key, rect, &self.atlas),
                Input::Select(direction) => {
                    state.command.navigate(*direction, true, rect, &self.atlas)
                }
                _ => {}
            },
            _ if state.focus == Some(AiAction::Request) => match input {
                Input::Text(text) => state.request.insert(text),
                Input::Preedit(text) => state.request.preedit = single_line(text, LABEL_LIMIT),
                Input::Key(key) if state.request.preedit.is_empty() => match key {
                    Key::Home => state.request.caret = 0,
                    Key::End => state.request.caret = state.request.text.len(),
                    Key::Left => state.request.caret = state.request.previous(),
                    Key::Right => state.request.caret = state.request.next(),
                    Key::Backspace => state.request.backspace(),
                    Key::Delete => state.request.delete(),
                    Key::Enter => state.blur(),
                    Key::Copy => copy = Some(state.request.text.clone()),
                    Key::Paste => paste = true,
                    _ => {}
                },
                _ => {}
            },
            _ => return,
        }
        if paste {
            self.read_ai_clipboard(false);
        }
        if let Some(copy) = copy {
            self.copy_ai_text(copy);
        }
        self.update_source_focus();
        self.pane_ui_dirty |= Pane::Main.flag();
    }

    pub(crate) fn activate_ai(&mut self, action: AiAction) {
        use AiAction::*;
        match action {
            Chat | Agent => {
                self.ai.blur();
                self.ai.agent = action == Agent;
                self.update_source_focus();
            }
            CopyGuide => self.copy_ai_text(chat_guide(self.settings.language)),
            CopyPrompt => {
                self.ai.refresh_prompt();
                self.copy_ai_text(self.ai.prompt.text.clone());
            }
            PasteRun => self.read_ai_clipboard(true),
            Run => self.run_chat_command(),
            Clear => {
                self.ai.pending_read = None;
                self.ai.command.replace(String::new());
            }
            CopyResult if self.ai.result_kind == ResultKind::Image => {
                let rect = self.ai.capture_size.map_or_else(
                    || self.layout(Pane::Main).slot(SlotId::Preview),
                    capture_rect,
                );
                if rect.has_area() {
                    self.copy_ai_preview(rect.0, self.ai.capture_size);
                }
            }
            CopyResult if self.ai.has_result() => self.copy_ai_text(self.ai.result.text.clone()),
            CopyResult | Command | Request => {}
        }
        self.ui_dirty = true;
    }

    fn read_ai_clipboard(&mut self, run: bool) {
        self.ai.pending_read = self
            .request(ActionKind::ReadClipboard, Vec::new())
            .map(|id| {
                (
                    id,
                    run,
                    self.studio.as_ref().map(|studio| studio.paste_target()),
                )
            });
    }

    fn copy_ai_text(&mut self, text: String) {
        self.ai.pending_copy = self.request(ActionKind::WriteClipboard, text.into_bytes());
    }

    fn run_chat_command(&mut self) {
        self.ai.pending_read = None;
        let command = self.ai.command.area.text.clone();
        self.run_chat(&command);
    }

    fn run_chat(&mut self, command: &str) {
        let mut response = None;
        let outcome = if self.actions.reserve(1).is_ok() {
            self.run_ai(command, Origin::Chat, |reply| {
                response = Some(reply);
                Ok(())
            })
        } else {
            Err("Too many pending requests".into())
        };
        match outcome {
            Ok(Some(capture)) => self.copy_ai_preview(capture.rect, capture.size),
            Ok(None) => {
                let Some(reply) = response else {
                    debug_assert!(self.actions.chat_save.is_some());
                    self.ai.result(
                        self.settings.language.text("Saving…", "保存中…").to_owned(),
                        ResultKind::Saving,
                    );
                    return;
                };
                let text = serde_json::to_string_pretty(&reply).expect("AI result serializes");
                self.ai.result(text.clone(), ResultKind::Text);
                self.copy_ai_text(text);
            }
            Err(error) => {
                let text = serde_json::to_string_pretty(&json!({"error": error.to_string()}))
                    .expect("AI error serializes");
                self.ai.result(text.clone(), ResultKind::Error);
                self.copy_ai_text(text);
            }
        }
        self.ui_dirty = true;
    }

    pub(crate) fn finish_chat_save(
        &mut self,
        file: String,
        outcome: scriptsaber_authoring::Result<()>,
    ) {
        // A newer command owns the result area and the clipboard.
        if self.ai.result_kind != ResultKind::Saving {
            return;
        }
        let (reply, kind) = match outcome {
            Ok(()) => (json!({"file": file, "saved": true}), ResultKind::Text),
            Err(error) => (json!({"error": error.to_string()}), ResultKind::Error),
        };
        let text = serde_json::to_string_pretty(&reply).expect("AI result serializes");
        self.ai.result(text.clone(), kind);
        self.copy_ai_text(text);
    }

    fn copy_ai_preview(&mut self, rect: [f32; 4], size: Option<[u32; 2]>) {
        let mut payload = json!({"rect": rect});
        if let Some(size) = size {
            payload["size"] = json!(size);
        }
        if let Some(id) = self.request(ActionKind::CapturePreview, payload.to_string().into_bytes())
        {
            let text = self
                .settings
                .language
                .text("Capturing preview…", "プレビューを撮影中…");
            self.ai.result(text.to_owned(), ResultKind::Capturing);
            self.ai.pending_capture = Some(id);
            self.ai.capture_size = size;
        }
    }

    pub(crate) fn complete_ai_io(
        &mut self,
        id: u32,
        kind: ActionKind,
        result: IoResult,
        bytes: &[u8],
    ) -> bool {
        if kind == ActionKind::CapturePreview {
            if self.ai.pending_capture == Some(id) {
                let tr = |en, ja| self.settings.language.text(en, ja);
                if result == IoResult::Success {
                    let size = serde_json::from_slice::<CaptureSize>(bytes)
                        .ok()
                        .filter(|size| size.width > 0 && size.height > 0)
                        .map_or_else(String::new, |size| {
                            format!(" ({}x{})", size.width, size.height)
                        });
                    let text = format!(
                        "{}{size}{}",
                        tr("Preview captured", "プレビュー画像を撮影しました"),
                        tr(" — copied to clipboard", " — コピー済み")
                    );
                    self.ai.result(text, ResultKind::Image);
                } else {
                    let fallback = tr("Preview capture failed", "プレビューを撮影できませんでした");
                    let message = std::str::from_utf8(bytes)
                        .ok()
                        .filter(|text| !text.is_empty())
                        .unwrap_or(fallback);
                    self.ai.result(message.to_owned(), ResultKind::Error);
                    self.copy_ai_text(message.to_owned());
                }
                self.ui_dirty = true;
            }
            return true;
        }
        if kind == ActionKind::WriteClipboard && self.ai.pending_copy == Some(id) {
            self.ai.pending_copy = None;
            if result != IoResult::Success {
                self.message(
                    "Could not copy to clipboard",
                    "クリップボードにコピーできませんでした",
                );
            }
            return true;
        }
        let Some((_, run, target)) = self.ai.pending_read.take_if(|(action, _, _)| *action == id)
        else {
            return false;
        };
        if target != self.studio.as_ref().map(|studio| studio.paste_target()) {
            return true;
        }
        if result == IoResult::Success
            && let Ok(text) = std::str::from_utf8(bytes)
        {
            if run {
                self.ai.command.replace(text.to_owned());
                self.run_chat_command();
            } else if self.ai.focus == Some(AiAction::Request) {
                self.ai.request.insert(text);
            } else if self.ai.focus == Some(AiAction::Command) {
                let rect = self.layout(Pane::Main).slot(SlotId::AiCommand);
                self.ai.command.insert(text, rect, &self.atlas);
            }
        } else if run {
            let message = self.settings.language.text(
                "Could not read a UTF-8 command from the clipboard",
                "クリップボードからコマンドを読み込めませんでした",
            );
            self.ai.result(message.to_owned(), ResultKind::Error);
            self.copy_ai_text(message.to_owned());
        }
        self.ui_dirty = true;
        true
    }
}
