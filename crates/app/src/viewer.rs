use crate::io::read_json;
use crate::settings::Settings;
use crate::widgets::{Adjustment, Widget};
use crate::{App, AppError};
use scriptsaber_abi::{ActionKind, Pane};
use scriptsaber_authoring::catalog::Work;
use scriptsaber_authoring::content::HANDS;
use scriptsaber_authoring::{Swing, adjusted};
use scriptsaber_preview::{Display, Focus, Placement, viewer_pose};
use scriptsaber_studio as studio;
use scriptsaber_ui::editor::{LABEL_LIMIT, single_line};
use scriptsaber_views::{Page, SlotId};
use std::sync::Arc;

impl App {
    pub fn sync_catalog(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        self.catalog
            .sync(read_json(bytes)?, catalog_label)
            .map_err(|_| AppError::InvalidArgument)?;
        // Row indices belong to the old catalog even if queuing the next read fails.
        self.clear_pointer();
        self.ui_dirty = true;
        self.pending_sources
            .retain(|_, id| self.catalog.index(id).is_some());
        let parent = self.known_work(&self.settings.selected);
        self.commit_settings(self.settings.clone(), parent, false)?;
        self.request_missing()
    }

    pub fn register_catalog_source(&mut self, id: &str, bytes: &[u8]) -> Result<(), AppError> {
        let index = self
            .catalog
            .index(id)
            .filter(|&index| !self.catalog.entries[index].builtin)
            .ok_or(AppError::NotFound)?;
        let work = Work::read(bytes).map_err(|error| {
            self.remember_invalid(index, bytes);
            if self.settings.selected == id {
                self.set_status(&error.to_string());
            }
            AppError::InvalidSource
        })?;
        if self.settings.selected == id {
            self.commit_settings(self.settings.clone(), Some(work.clone()), false)?;
            if self.catalog.entries[index].invalid.is_some() {
                self.invalidate_source_workspace();
            }
        }
        self.pending_sources.retain(|_, pending| pending != id);
        self.catalog.entries[index].describe(&work, catalog_label);
        self.catalog.sources.insert(id.to_owned(), work);
        self.ui_dirty = true;
        Ok(())
    }

    /// Reconcile only after a complete enumeration. Unreadable files still have names.
    pub fn sync_adjusted(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        let parents: std::collections::HashSet<String> = read_json(bytes)?;
        if parents.iter().any(|id| !adjusted::valid_parent_id(id)) {
            return Err(AppError::InvalidArgument);
        }
        if let Some(parent) = &self.parent
            && self.adjusted.contains_key(&parent.content_id)
            && !parents.contains(&parent.content_id)
        {
            self.rebuild(Some(parent.clone()), &self.settings.clone(), true)?;
            self.refresh_viewer_preview();
        }
        let before = self.adjusted.len();
        self.adjusted.retain(|id, _| parents.contains(id));
        self.ui_dirty |= self.adjusted.len() != before;
        Ok(())
    }

    pub fn register_adjusted_source(
        &mut self,
        parent_content_id: &str,
        bytes: &[u8],
    ) -> Result<(), AppError> {
        if !adjusted::valid_parent_id(parent_content_id) {
            return Err(AppError::InvalidArgument);
        }
        let work = Work::read(bytes).map_err(|_| AppError::InvalidSource)?;
        if adjusted::parent_id(&work.definition).as_deref() != Some(parent_content_id) {
            return Err(AppError::InvalidSource);
        }
        if self
            .parent
            .as_ref()
            .is_some_and(|parent| parent.content_id == parent_content_id)
        {
            self.rebuild(Some(work.clone()), &self.settings.clone(), true)?;
            self.refresh_viewer_preview();
        }
        self.ui_dirty |= self
            .adjusted
            .insert(parent_content_id.to_owned(), work)
            .is_none();
        Ok(())
    }

    pub fn catalog_json(&self) -> Result<Vec<u8>, AppError> {
        serde_json::to_vec(&self.catalog.entries).map_err(|_| AppError::Internal)
    }

    pub fn viewer_json(&self) -> Result<Vec<u8>, AppError> {
        let source = self.studio.as_ref();
        serde_json::to_vec(&serde_json::json!({
            "settings": self.settings,
            "contentId": self.assembly.work.as_ref().map(|work| &work.content_id),
            "adjusted": self.parent.as_ref().is_some_and(|work| self.adjusted.contains_key(&work.content_id)),
            "page": self.page.key(),
            "scroll": self.scroll[self.page as usize],
            "status": self.status,
            "swingPlayback": self.swing.json(),
            "source": source.map(studio::Studio::status),
        })).map_err(|_| AppError::Internal)
    }

    pub fn select_source(&mut self, id: &str) -> Result<(), AppError> {
        let row = self.catalog.index(id).ok_or(AppError::NotFound)?;
        let changed = self.settings.selected != id;
        let replace_workspace = changed
            || self
                .studio
                .as_ref()
                .is_some_and(|studio| studio.standalone_name().is_some());
        if replace_workspace && let Some(reason) = self.source_replacement_error() {
            self.set_status(reason);
            return Err(AppError::InvalidState);
        }
        self.apply_selection(id, row, changed, replace_workspace)
            .inspect_err(|&error| self.report_change_error(error))
    }

    fn apply_selection(
        &mut self,
        id: &str,
        row: usize,
        changed: bool,
        replace_workspace: bool,
    ) -> Result<(), AppError> {
        let should_read = !self.catalog.entries[row].builtin
            && !self.pending_sources.values().any(|pending| pending == id);
        self.actions
            .reserve(u32::from(changed) + u32::from(should_read))?;
        let mut settings = self.settings.clone();
        settings.selected = id.to_owned();
        self.commit_selection(settings, self.catalog.work(row), true, replace_workspace)?;
        self.scroll[Page::Adjustments as usize] = 0.0;
        if should_read {
            self.request_source(id)?;
        } else {
            self.set_status("");
        }
        Ok(())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<(), AppError> {
        let mut settings = self.settings.clone();
        settings.enabled = enabled;
        self.commit_settings(settings, self.parent.clone(), true)
    }

    pub(crate) fn known_work(&self, id: &str) -> Option<Arc<Work>> {
        self.catalog.work(self.catalog.index(id)?)
    }

    pub(crate) fn request_missing(&mut self) -> Result<(), AppError> {
        let id = self.settings.selected.clone();
        if self.parent.is_none()
            && self.catalog.index(&id).is_some()
            && !self.pending_sources.values().any(|pending| pending == &id)
        {
            self.request_source(&id)?;
        }
        Ok(())
    }

    fn request_source(&mut self, id: &str) -> Result<(), AppError> {
        let action = self
            .actions
            .request(ActionKind::ReadSource, id.as_bytes().to_vec())?;
        self.pending_sources.insert(action, id.to_owned());
        self.message("Loading…", "読み込み中…");
        Ok(())
    }

    pub(crate) fn rebuild(
        &mut self,
        work: Option<Arc<Work>>,
        settings: &Settings,
        same_parent: bool,
    ) -> Result<(), AppError> {
        let source_changed = self.assembly.work.as_ref().map(|work| &work.content_id)
            != work.as_ref().map(|work| &work.content_id);
        if let Err((error, message)) =
            self.assembly
                .rebuild(work, settings.enabled, settings.mask(), same_parent)
        {
            self.set_status(&message);
            return Err(error);
        }
        if source_changed {
            self.invalidate_source_workspace();
        }
        self.ui_dirty = true;
        self.scene_dirty = true;
        Ok(())
    }

    pub(crate) fn commit_adjustment(
        &mut self,
        settings: Settings,
        source: Option<String>,
    ) -> Result<(), AppError> {
        let Some(parent) = self.parent.clone() else {
            return self.commit_settings(settings, None, true);
        };
        let work = source
            .as_deref()
            .map(|source| {
                Work::read(source.as_bytes()).map_err(|error| {
                    self.set_status(&error.to_string());
                    AppError::InvalidSource
                })
            })
            .transpose()?;
        let payload = serde_json::to_vec(&serde_json::json!({
            "parentContentId": parent.content_id,
            "source": source.as_deref().unwrap_or_default(),
        }))
        .map_err(|_| AppError::Internal)?;
        self.commit(
            settings,
            Some(parent.clone()),
            work.clone().or_else(|| Some(parent.clone())),
            true,
            Some(payload),
        )?;
        self.refresh_viewer_preview();
        if let Some(work) = work {
            self.adjusted.insert(parent.content_id.clone(), work);
        } else {
            self.adjusted.remove(&parent.content_id);
        }
        Ok(())
    }

    pub(crate) fn refresh_viewer_preview(&mut self) {
        let layout = self.layout(Pane::Main);
        let clip = layout.slot(if layout.page.uses_studio() {
            SlotId::SourcePreviewContent
        } else {
            SlotId::Preview
        });
        let surface = self.preview_surface(clip);
        let fit_trails = surface.world || matches!(self.swing, Swing::Playing(_));
        let assembly = &self.assembly;
        self.preview.rebuild(
            &assembly.content,
            Placement {
                display: Display::Viewer,
                hands: HANDS.map(viewer_pose),
                hand: self.preview_hand,
                swing: self.swing,
                axial_drag: &self.axial_drag,
                surface,
                blade_length: assembly.blade_length,
                fit_trails,
                focus: &Focus::All,
                isolate: false,
                highlight: None,
            },
            |hand, speed| assembly.preview_paints(hand, assembly.trial_time(), speed),
        );
    }

    pub(crate) fn adjust_widget(&mut self, widget: &Widget, amount: Option<f32>) {
        if let Widget::Event(index) = *widget {
            if amount.is_none() {
                let mut settings = self.settings.clone();
                settings.events[index] = !settings.events[index];
                match self.commit_settings(settings, self.parent.clone(), true) {
                    Ok(()) => self.set_status(""),
                    Err(error) => self.report_change_error(error),
                }
            }
            return;
        }
        let value = match (*widget, amount) {
            (
                Widget::Slider {
                    range: [min, max],
                    step,
                    ..
                },
                Some(amount),
            ) => Some(if amount >= 1.0 {
                max
            } else {
                (min + ((max - min) * f64::from(amount) / step).round() * step).clamp(min, max)
            }),
            (_, None) => None,
            _ => return,
        };
        self.apply_widget_adjustment(widget, value);
    }

    pub(crate) fn apply_widget_adjustment(&mut self, widget: &Widget, value: Option<f64>) {
        let (Some(parent), Some(work)) = (&self.parent, &self.assembly.work) else {
            return;
        };
        let mut values = work.definition.adjustments();
        let mut parameters = work.definition.parameter_values().to_vec();
        match (*widget, value) {
            (Widget::Slider { adjustment, .. }, Some(value)) => {
                let scale = (value / 100.0) as f32;
                match adjustment {
                    Adjustment::Scale(key) => *key.field(&mut values) = scale,
                    Adjustment::Color(channel) => {
                        if let Some(color) = &mut values.trail_color {
                            color[channel] = value.round() as u8;
                        }
                    }
                    Adjustment::Parameter(index) => parameters[index] = value,
                }
            }
            (Widget::TrailVisible, None) => values.show_trail = !values.show_trail,
            (Widget::TrailColor, None) => {
                values.trail_color = values
                    .trail_color
                    .is_none()
                    .then_some(self.preview_player_colors[1]);
            }
            _ => return,
        }
        if values == work.definition.adjustments()
            && parameters == work.definition.parameter_values()
        {
            return;
        }
        match adjusted::source(work, parent, values, &parameters) {
            Ok(source) => match self.commit_adjustment(self.settings.clone(), source) {
                Ok(()) => self.set_status(""),
                Err(error) => self.report_change_error(error),
            },
            Err(error) => self.set_status(&error.to_string()),
        }
    }
}

pub(crate) fn catalog_label(label: &str) -> String {
    single_line(label, LABEL_LIMIT)
}
