use crate::settings::Settings;
use crate::{Action, App, AppError, IO_LIMIT};
use scriptsaber_abi::{ActionKind, HostKind, IoResult, MAX_SOURCE_BYTES, Pane};
use scriptsaber_authoring::catalog::{Work, valid_catalog_id};
use scriptsaber_preview::AxialDrag;
use scriptsaber_ui::editor::{LABEL_LIMIT, single_line};
use std::sync::Arc;

impl App {
    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        if self.source_is_saving() {
            return Err(AppError::InvalidState);
        }
        let settings: Settings = read_json(bytes)?;
        if !settings.valid() {
            return Err(AppError::InvalidArgument);
        }
        let parent = self.known_work(&settings.selected);
        self.commit_selection(settings, parent, false, true)?;
        self.request_missing()
    }

    pub(crate) fn commit_settings(
        &mut self,
        settings: Settings,
        parent: Option<Arc<Work>>,
        persist: bool,
    ) -> Result<(), AppError> {
        self.commit_selection(settings, parent, persist, false)
    }

    pub(crate) fn commit_selection(
        &mut self,
        settings: Settings,
        parent: Option<Arc<Work>>,
        persist: bool,
        replace_workspace: bool,
    ) -> Result<(), AppError> {
        let work = parent
            .as_ref()
            .map(|work| self.adjusted.get(&work.content_id).unwrap_or(work).clone());
        self.commit(settings, parent, work, persist, None)?;
        if replace_workspace {
            self.archive_source_workspace();
            self.reset_preview_view();
        }
        self.refresh_viewer_preview();
        Ok(())
    }

    pub(crate) fn commit(
        &mut self,
        settings: Settings,
        parent: Option<Arc<Work>>,
        work: Option<Arc<Work>>,
        persist: bool,
        adjusted_payload: Option<Vec<u8>>,
    ) -> Result<(), AppError> {
        let saved_settings = (persist && self.settings != settings)
            .then(|| serde_json::to_vec(&settings).map_err(|_| AppError::Internal))
            .transpose()?;
        self.actions
            .reserve(u32::from(saved_settings.is_some()) + u32::from(adjusted_payload.is_some()))?;
        let same_parent = self.parent.as_ref().map(|work| &work.content_id)
            == parent.as_ref().map(|work| &work.content_id);
        self.rebuild(work, &settings, same_parent)?;
        if self.settings.selected != settings.selected {
            self.assembly.reset_trials()?;
            self.axial_drag = AxialDrag::default();
        }
        self.parent = parent;
        self.settings = settings;
        if let Some(payload) = saved_settings {
            self.actions.request(ActionKind::SaveState, payload)?;
        }
        if let Some(payload) = adjusted_payload {
            self.actions.request(ActionKind::SaveAdjusted, payload)?;
        }
        Ok(())
    }

    pub fn save_source(&mut self, id: &str, bytes: &[u8]) -> Result<u32, AppError> {
        self.request_source_save(id, bytes, None)
    }

    pub(crate) fn request_source_save(
        &mut self,
        id: &str,
        bytes: &[u8],
        base: Option<&str>,
    ) -> Result<u32, AppError> {
        if !valid_catalog_id(id) || id.starts_with("builtin/") || bytes.len() > MAX_SOURCE_BYTES {
            return Err(AppError::InvalidArgument);
        }
        let source = std::str::from_utf8(bytes).map_err(|_| AppError::InvalidArgument)?;
        let mut request = serde_json::json!({ "id": id, "source": source });
        if self.host == HostKind::Web {
            if let Some(base) = base {
                request["intent"] = "update".into();
                request["base"] = base.into();
            } else {
                request["intent"] = "create".into();
            }
        }
        let payload = serde_json::to_vec(&request).map_err(|_| AppError::Internal)?;
        self.actions.request(ActionKind::SaveSource, payload)
    }

    pub fn next_action(&self) -> Option<&Action> {
        self.actions.front()
    }

    pub fn take_action(&mut self) {
        self.actions.take();
    }

    pub fn complete_io(&mut self, id: u32, result: IoResult, bytes: &[u8]) -> Result<(), AppError> {
        if bytes.len() > IO_LIMIT {
            return Err(AppError::InvalidArgument);
        }
        let kind = self.actions.complete(id)?;
        if self.complete_ai_io(id, kind, result, bytes)
            || self.complete_session_import(id, result, bytes)
        {
            return Ok(());
        }
        if self.complete_studio_io(id, kind, result, bytes)? {
            return Ok(());
        }
        if kind == ActionKind::ReadSource {
            let Some(source) = self
                .pending_sources
                .remove(&id)
                .filter(|source| self.settings.selected == *source)
            else {
                return Ok(());
            };
            if result == IoResult::Success {
                self.register_catalog_source(&source, bytes)?;
                if !self.settings_error_visible {
                    self.set_status("");
                }
                return Ok(());
            }
        }
        if kind == ActionKind::ReadClipboard {
            return Ok(());
        }
        match result {
            IoResult::Failed => {
                if let Ok(message) = std::str::from_utf8(bytes)
                    && !message.is_empty()
                {
                    self.set_status(message);
                } else if kind == ActionKind::SaveState {
                    self.message("Could not save settings", "設定を保存できませんでした");
                } else {
                    self.message("I/O error", "入出力エラー");
                }
            }
            IoResult::Canceled => self.message("Canceled", "キャンセルしました"),
            IoResult::Success if kind == ActionKind::SaveState => {
                self.message("Settings saved", "設定を保存しました")
            }
            IoResult::Success if kind == ActionKind::SaveSource => {
                self.message("Source saved", "作品を保存しました")
            }
            _ => {}
        }
        if kind == ActionKind::SaveState && result != IoResult::Success {
            self.settings_error_visible = true;
        }
        Ok(())
    }

    pub(crate) fn request(&mut self, kind: ActionKind, payload: Vec<u8>) -> Option<u32> {
        match self.actions.request(kind, payload) {
            Ok(id) => Some(id),
            Err(_) => {
                self.message("Too many pending requests", "保留中の要求が多すぎます");
                None
            }
        }
    }

    pub(crate) fn set_status(&mut self, message: &str) {
        self.settings_error_visible = false;
        self.status = single_line(message.trim(), LABEL_LIMIT);
        self.pane_ui_dirty |= if self.host == HostKind::Vr {
            Pane::Left.flag()
        } else {
            Pane::Main.flag()
        };
    }

    pub(crate) fn message(&mut self, en: &'static str, ja: &'static str) {
        self.set_status(self.settings.language.text(en, ja));
    }

    pub(crate) fn remember_swing_bpm(&mut self, bpm: f64) {
        if self.settings.swing_bpm != bpm {
            self.settings.swing_bpm = bpm;
            let payload = serde_json::to_vec(&self.settings).expect("valid settings serialize");
            self.request(ActionKind::SaveState, payload);
        }
    }

    pub(crate) fn report_trial_error(&mut self) {
        self.message(
            "Trial evaluation failed. History unchanged.",
            "試射の評価に失敗しました。履歴は変更されていません",
        );
    }

    pub(crate) fn report_change_error(&mut self, error: AppError) {
        if error == AppError::InvalidState {
            self.message("Too many pending requests", "保留中の要求が多すぎます");
        }
    }
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, AppError> {
    if bytes.len() > IO_LIMIT {
        return Err(AppError::InvalidArgument);
    }
    serde_json::from_slice(bytes).map_err(|_| AppError::InvalidArgument)
}
