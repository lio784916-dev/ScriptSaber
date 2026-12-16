mod ai;
mod command;

use std::sync::Arc;

use scriptsaber_abi::{ActionKind, HostKind, IoResult, MAX_SOURCE_BYTES, Pane};
use scriptsaber_authoring::{
    NEW_SOURCE_TEMPLATE, Result,
    catalog::{Entry, Work},
};
use scriptsaber_preview::uses_world_preview;
use scriptsaber_views::{Layout, Page, SlotId};

use scriptsaber_studio::{self as studio, Intent, Studio, source_filename};

use crate::{App, AppError, Input, viewer::catalog_label};

struct StudioSource<'a> {
    entry: Option<&'a Entry>,
    source: Option<Arc<str>>,
    base: Option<Arc<str>>,
}

fn unsaved_studio(name: String, source: Arc<str>) -> Result<Studio> {
    Studio::new(String::new(), name, source.clone(), source, None)
}

impl App {
    pub(crate) fn source_is_saving(&self) -> bool {
        self.studio.as_ref().is_some_and(Studio::is_saving)
    }

    pub(crate) fn ensure_source_workspace(&mut self) {
        if self.page.uses_studio()
            && self.studio.is_none()
            && let Ok(studio) = self.current_studio()
        {
            self.attach_studio(studio);
        }
    }

    fn current_studio(&self) -> Result<Studio> {
        let id = self.settings.selected.clone();
        let StudioSource {
            entry,
            source,
            base,
        } = self.studio_saved_source(&id);
        let source = source.ok_or("No source loaded")?;
        let name = entry.map_or("saber.scriptsaber", |entry| entry.name.as_str());
        let name = if entry.is_some_and(|entry| !entry.builtin) {
            id.clone()
        } else {
            self.studio_copy_name(name)
        };
        let draft = self.drafts.get(&id);
        Studio::new(id, name, source, base.ok_or("No source loaded")?, draft)
    }

    pub(crate) fn source_replacement_error(&self) -> Option<&'static str> {
        let language = self.settings.language;
        if self.source_is_saving() {
            return Some(language.text(
                "Wait for the source save to complete",
                "作品の保存完了をお待ちください",
            ));
        }
        if self
            .studio
            .as_ref()
            .is_some_and(|studio| studio.origin().is_empty() && studio.dirty())
        {
            return Some(language.text(
                "Save or revert the current new source first",
                "新規作品を保存するか変更を破棄してください",
            ));
        }
        None
    }

    pub(crate) fn new_source(&mut self) -> Result<()> {
        if let Some(error) = self.source_replacement_error() {
            return Err(error.into());
        }
        let name = self.studio_copy_name("saber.scriptsaber");
        self.install_studio(unsaved_studio(name, NEW_SOURCE_TEMPLATE.into())?);
        Ok(())
    }

    pub(crate) fn refit_source(&mut self, pane: Pane) {
        let layout = self.layout(pane);
        let editor_pane = self.catalog_pane();
        if let Some(studio) = &mut self.studio {
            studio.fit_viewport(&layout, &self.atlas, editor_pane);
        }
    }

    pub(crate) fn update_source_focus(&mut self) {
        self.text_focused = match self.page {
            Page::Source => self.studio.as_ref().is_some_and(Studio::has_focus),
            Page::Ai => self.ai.is_focused(),
            _ => false,
        };
    }

    fn studio_saved_source(&self, id: &str) -> StudioSource<'_> {
        let entry = self
            .catalog
            .index(id)
            .map(|index| &self.catalog.entries[index]);
        let text = |work: &Work| {
            Arc::<str>::from(std::str::from_utf8(&work.source).expect("validated UTF-8 source"))
        };
        let invalid = entry.and_then(|entry| entry.invalid.clone());
        let source = invalid
            .clone()
            .or_else(|| self.assembly.work.as_deref().map(text));
        let base = invalid
            .or_else(|| self.parent.as_deref().map(text))
            .or_else(|| source.clone());
        StudioSource {
            entry,
            source,
            base,
        }
    }

    fn install_studio(&mut self, studio: Studio) {
        self.archive_source_workspace();
        self.reset_preview_view();
        self.set_page(Page::Source);
        self.attach_studio(studio);
    }

    fn attach_studio(&mut self, mut studio: Studio) {
        self.ai.cancel_paste();
        studio.set_editor_focus(self.page == Page::Source);
        self.studio = Some(studio);
        self.update_source_focus();
        self.scene_dirty = true;
        self.ui_dirty = true;
    }

    fn studio_file_entry(&self, id: &str) -> Option<&Entry> {
        self.catalog.entries.iter().find(|entry| {
            if self.host == HostKind::Web {
                entry.id == id
            } else {
                entry.id.eq_ignore_ascii_case(id)
            }
        })
    }

    fn studio_copy_name(&self, name: &str) -> String {
        let stem = name
            .strip_suffix(".scriptsaber")
            .filter(|name| !name.is_empty())
            .unwrap_or("saber");
        let mut count = 1;
        loop {
            let name = if count == 1 {
                format!("{stem}-edit.scriptsaber")
            } else {
                format!("{stem}-edit-{count}.scriptsaber")
            };
            if self.studio_file_entry(&name).is_none() {
                return name;
            }
            count += 1;
        }
    }

    pub(crate) fn archive_source_workspace(&mut self) {
        self.ai.cancel_paste();
        if let Some(studio) = self.studio.take() {
            if !studio.origin().is_empty() {
                if let Some(draft) = studio.draft() {
                    self.drafts.insert(studio.origin().to_owned(), draft);
                } else {
                    self.drafts.remove(studio.origin());
                }
            }
            self.update_source_focus();
            self.ui_dirty = true;
            self.scene_dirty = true;
        }
    }

    pub(crate) fn invalidate_source_workspace(&mut self) {
        if self
            .studio
            .as_ref()
            .is_some_and(|studio| !studio.origin().is_empty() && !studio.is_saving())
        {
            self.archive_source_workspace();
        }
    }

    fn reverted_source(&self) -> Result<Studio> {
        let studio = self.studio.as_ref().ok_or("No source loaded")?;
        let (source, base) = if studio.origin() == self.settings.selected {
            let saved = self.studio_saved_source(studio.origin());
            (saved.source, saved.base)
        } else {
            (None, None)
        };
        studio.reverted(
            source,
            base,
            self.settings
                .language
                .text("Changes reverted", "変更を破棄しました"),
        )
    }

    fn apply_reverted_source(&mut self, clean: Studio) {
        let origin = clean.origin().to_owned();
        self.install_studio(clean);
        self.drafts.remove(&origin);
    }

    pub(crate) fn remember_invalid(&mut self, index: usize, bytes: &[u8]) {
        self.catalog.entries[index].invalid = if bytes.len() <= MAX_SOURCE_BYTES {
            std::str::from_utf8(bytes).ok().map(Arc::from)
        } else {
            None
        };
        if self.catalog.entries[index].id == self.settings.selected {
            self.invalidate_source_workspace();
        }
    }

    pub(crate) fn studio_input(
        &mut self,
        input: Input,
        modifiers: scriptsaber_ui::Modifiers,
        workspace: &Layout,
    ) {
        let editor_pane = self.catalog_pane();
        let studio = self.studio.as_mut().expect("source input has a workspace");
        let pane = workspace.pane;
        self.pane_ui_dirty |= pane.flag();
        // Press/release and text commands can change focus, steps, or status on another pane.
        self.ui_dirty |= !matches!(
            input,
            Input::Move(_) | Input::Scroll { .. } | Input::FocusLost
        );
        let dragging_preview = pane == Pane::Main && studio.is_dragging();
        let input = match input {
            Input::Move(position) => studio::Input::Move(position),
            Input::Press(position) => studio::Input::Press(position),
            Input::Release(position) => studio::Input::Release(position),
            Input::Scroll { position, delta_y } => studio::Input::Scroll { position, delta_y },
            Input::Key(key) => studio::Input::Key(key),
            Input::Select(direction) => studio::Input::Select(direction),
            Input::Text(text) => studio::Input::Text(text),
            Input::Preedit(text) => studio::Input::Preedit(text),
            Input::FocusLost => studio::Input::FocusLost,
            Input::RotationAxis { .. } | Input::ZoomAxis { .. } => return,
        };
        let outcome = studio.input(input, modifiers, workspace, &self.atlas, editor_pane);
        if studio.preview_needs_refresh() {
            self.pane_ui_dirty |= Pane::Main.flag();
        }
        if dragging_preview {
            self.pane_ui_dirty |= editor_pane.flag();
        }
        match outcome {
            Ok(Intent::Revert | Intent::Save) => {
                let result = if matches!(outcome, Ok(Intent::Revert)) {
                    self.reverted_source()
                        .map(|clean| self.apply_reverted_source(clean))
                } else {
                    self.finish_studio()
                };
                if let Err(error) = result {
                    self.studio.as_mut().unwrap().set_status(error.to_string());
                }
            }
            Ok(Intent::ShowSource) => self.set_page(Page::Source),
            Ok(Intent::Copy(text)) => {
                let result = self.request(ActionKind::WriteClipboard, text.into_bytes());
                let studio = self.studio.as_mut().unwrap();
                studio.begin_copy(result);
                let status = if result.is_some() {
                    self.settings
                        .language
                        .text("Clipboard copy requested", "クリップボードへコピーします")
                } else {
                    &self.status
                }
                .to_owned();
                studio.set_status(status);
            }
            Ok(Intent::ReadClipboard(paste)) => {
                if let Some(id) = self.request(ActionKind::ReadClipboard, Vec::new()) {
                    let studio = self.studio.as_mut().unwrap();
                    studio.begin_paste(id, paste);
                }
            }
            Err(error) => {
                studio.set_status(error.to_string());
                self.ui_dirty = true;
            }
            Ok(Intent::None) => {}
        }
        self.update_source_focus();
    }

    pub(crate) fn advance_source_preview(&mut self, dt: f32) {
        if self.page.uses_studio()
            && let Some(studio) = &mut self.studio
        {
            studio.advance_preview(dt, self.swing);
        }
    }

    pub(crate) fn step_source_preview(&mut self) {
        let surface =
            self.preview_surface(self.layout(Pane::Main).slot(SlotId::SourcePreviewContent));
        if self.page.uses_studio()
            && let Some(studio) = &mut self.studio
            && let Some(error_changed) = studio.rebuild_preview(
                self.scene_dirty,
                surface,
                self.preview_hand,
                &self.axial_drag,
            )
        {
            self.ui_dirty |= error_changed;
            self.scene_dirty = true;
        }
    }

    fn source_save_name<'a>(&self, studio: &'a Studio) -> &'a str {
        if self.host == HostKind::Web {
            studio.filename()
        } else {
            studio.filename().trim()
        }
    }

    fn source_for_save(&self) -> Result<(String, Arc<Work>)> {
        let studio = self.studio.as_ref().ok_or("No source loaded")?;
        self.source_for_save_as(studio, self.source_save_name(studio))
    }

    fn source_for_save_as(&self, studio: &Studio, id: &str) -> Result<(String, Arc<Work>)> {
        if studio.is_saving() {
            return Err("Wait for the source save to complete".into());
        }
        if !source_filename(id) {
            return Err("Set a valid .scriptsaber filename in the filename field.".into());
        }
        let entry = self.studio_file_entry(id);
        if entry.is_some_and(|entry| entry.builtin || entry.id != studio.origin()) {
            return Err(
                "That file already exists. Choose another filename in the filename field.".into(),
            );
        }
        let work = studio.save_work()?;
        self.actions
            .reserve(1)
            .map_err(|_| "Could not queue the source save.")?;
        Ok((entry.map_or(id, |entry| entry.id.as_str()).to_owned(), work))
    }

    fn finish_studio(&mut self) -> Result<()> {
        let (id, work) = self.source_for_save()?;
        self.queue_source_save(id, work).map(drop)
    }

    fn queue_source_save(&mut self, id: String, work: Arc<Work>) -> Result<u32> {
        let studio = self.studio.as_ref().unwrap();
        let base = (studio.origin() == id).then(|| studio.base_source().to_owned());
        let action = self
            .request_source_save(&id, &work.source, base.as_deref())
            .map_err(|_| "Could not queue the source save.")?;
        let studio = self.studio.as_mut().unwrap();
        studio.begin_save(
            action,
            id,
            work,
            self.settings.language.text("Saving…", "保存中…"),
        );
        Ok(action)
    }

    fn commit_studio(&mut self, id: String, work: Arc<Work>) -> Result<()> {
        let mut studio = self.studio.take().expect("source save has a workspace");
        let mut settings = self.settings.clone();
        settings.selected.clone_from(&id);
        if let Err(error) = self.commit_settings(settings, Some(work.clone()), true) {
            self.studio = Some(studio);
            return Err(format!("Could not apply saved work ({error:?}): {}", self.status).into());
        }
        if let Some(index) = self.catalog.index(&id) {
            self.catalog.entries[index].describe(&work, catalog_label);
        } else {
            self.catalog
                .entries
                .push(Entry::external(&id, &work, catalog_label));
        }
        self.catalog.sources.insert(id.clone(), work);
        self.pending_sources.retain(|_, pending| pending != &id);
        self.drafts.remove(studio.origin());
        self.drafts.remove(&id);
        studio.mark_saved(
            id,
            self.settings
                .language
                .text("Saved and applied", "保存して適用しました"),
        );
        self.studio = Some(studio);
        self.message("Source saved and applied", "作品を保存して適用しました");
        Ok(())
    }

    pub(crate) fn export_session(&mut self) {
        let outcome = (|| {
            if self.studio.is_none() {
                let studio = self.current_studio()?;
                self.attach_studio(studio);
            }
            self.studio.as_ref().unwrap().snapshot()
        })();
        match outcome {
            Ok(snapshot) => {
                let action = self.request(ActionKind::WriteClipboard, snapshot.into_bytes());
                self.studio.as_mut().unwrap().begin_copy(action);
            }
            Err(error) => self.set_status(&error.to_string()),
        }
    }

    pub(crate) fn complete_session_import(
        &mut self,
        id: u32,
        result: IoResult,
        bytes: &[u8],
    ) -> bool {
        if self.pending_session_import != Some(id) {
            return false;
        }
        self.pending_session_import = None;
        let outcome = (|| -> Result<()> {
            match result {
                IoResult::Success => {}
                IoResult::Canceled => return Err("Session import canceled".into()),
                IoResult::Failed => {
                    return Err("Could not read the session TOML from the clipboard".into());
                }
            }
            if uses_world_preview(self.host) || self.source_is_saving() {
                return Err(
                    "Cannot import a session while saving or outside the desktop or web workspace"
                        .into(),
                );
            }
            let (studio, swing) =
                Studio::restore(std::str::from_utf8(bytes)?, self.studio.as_ref())?;
            self.swing = swing;
            if let Some(bpm) = self.swing.bpm() {
                self.remember_swing_bpm(bpm);
            }
            self.install_studio(studio);
            self.message("Session imported", "セッションを読み込みました");
            Ok(())
        })();
        if let Err(error) = outcome {
            self.set_status(&error.to_string());
        }
        true
    }

    pub(crate) fn complete_studio_io(
        &mut self,
        id: u32,
        kind: ActionKind,
        result: IoResult,
        bytes: &[u8],
    ) -> std::result::Result<bool, AppError> {
        let workspace = (kind == ActionKind::ReadClipboard && self.studio.is_some())
            .then(|| self.layout(self.catalog_pane()));
        let Some(studio) = &mut self.studio else {
            return Ok(false);
        };
        let error = || {
            std::str::from_utf8(bytes)
                .ok()
                .filter(|text| !text.is_empty())
                .unwrap_or("I/O canceled or failed")
        };
        if let Some((filename, work)) = studio.take_save(id) {
            let chat = self
                .actions
                .chat_save
                .take_if(|action| *action == id)
                .is_some();
            let outcome = if result == IoResult::Success {
                self.commit_studio(filename.clone(), work)
            } else {
                Err(error().into())
            };
            if let Err(error) = &outcome {
                self.studio.as_mut().unwrap().set_status(error.to_string());
            }
            if chat {
                self.finish_chat_save(filename, outcome);
            }
        } else {
            let pasted = workspace.is_some_and(|workspace| {
                let text = if result == IoResult::Success {
                    std::str::from_utf8(bytes).map_err(Box::<dyn std::error::Error>::from)
                } else {
                    Err(error().into())
                };
                studio.complete_paste(id, text, &workspace, &self.atlas)
            });
            if !pasted {
                if kind != ActionKind::WriteClipboard {
                    return Ok(false);
                }
                if !studio.take_copy(id) {
                    return Ok(true);
                }
                let status = if result == IoResult::Success {
                    self.settings
                        .language
                        .text("Copied to clipboard", "クリップボードにコピーしました")
                        .to_owned()
                } else {
                    error().to_owned()
                };
                studio.set_status(status);
            }
        }
        self.update_source_focus();
        self.ui_dirty = true;
        Ok(true)
    }
}
