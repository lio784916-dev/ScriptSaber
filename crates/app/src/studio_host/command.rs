use scriptsaber_preview::uses_world_preview;
use scriptsaber_views::Page;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{App, Result, Studio};
use scriptsaber_studio::{
    Intent,
    ai::protocol::{self, Host, Origin},
};

// Use the host's Serde dependency to preserve the configuration's wire errors.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename = "Host")]
struct HostConfig {
    exe: String,
    pipe: String,
}

impl App {
    /// Publish one JSON reply. State changes require the publisher to accept it.
    pub fn studio_command(
        &mut self,
        command: &str,
        source: &str,
        publish: impl FnOnce(Value) -> bool,
    ) {
        let mut publish = Some(publish);
        let result = self.run_studio_command(command, source, |result| {
            if publish.take().expect("one Studio reply")(json!({"ok": true, "result": result})) {
                Ok(())
            } else {
                Err("Studio reply was not accepted".into())
            }
        });
        if let Err(error) = result
            && let Some(publish) = publish
        {
            publish(json!({"ok": false, "error": error.to_string()}));
        }
    }

    fn run_studio_command(
        &mut self,
        command: &str,
        source: &str,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<()> {
        if command == "ai-capture-begin" || (command == "ai-capture-done" && source.is_empty()) {
            let surface = if command == "ai-capture-begin" {
                if !self.page.uses_studio()
                    || self.studio.is_none()
                    || uses_world_preview(self.host)
                {
                    return Err("No Studio preview to capture".into());
                }
                Some(protocol::parse_capture_size(source)?)
            } else {
                None
            };
            publish(json!({}))?;
            if self.capture_surface != surface {
                self.capture_surface = surface;
                self.scene_dirty = true;
                self.pane_ui_dirty |= scriptsaber_abi::Pane::Main.flag();
            }
            return Ok(());
        }
        if command == "open" {
            if self.studio.as_ref().is_some_and(Studio::is_saving) {
                return Err("Wait for the Studio save to complete".into());
            }
            let name = self.studio_copy_name("saber.scriptsaber");
            let studio = Studio::new(String::new(), name, source.into(), None)?;
            publish(studio.open_reply())?;
            self.install_studio(studio);
            return Ok(());
        }
        if command == "ai-guide" && source.is_empty() {
            return publish(json!({"guide": protocol::agent_guide(&self.ai.host)}));
        }
        if command == "ai-host" {
            let config: HostConfig = serde_json::from_str(source)?;
            let host = Host::new(config.exe, config.pipe)?;
            publish(json!({"configured": true}))?;
            self.ai.host = host;
            self.ui_dirty = true;
            return Ok(());
        }
        if let Some(rest) = command.strip_prefix("language ") {
            if !source.is_empty() {
                return Err("The language command does not take source text".into());
            }
            let parts: Vec<_> = rest.split_ascii_whitespace().collect();
            let (code, save) = match parts.as_slice() {
                [code] => (*code, true),
                [code, "nosave"] => (*code, false),
                _ => return Err("Expected language <en|ja> [nosave]".into()),
            };
            let language = match code {
                "en" => scriptsaber_views::Language::En,
                "ja" => scriptsaber_views::Language::Ja,
                _ => return Err("Language must be en or ja".into()),
            };
            if save && self.settings.language != language {
                self.actions
                    .reserve(1)
                    .map_err(|_| "Too many pending requests")?;
            }
            publish(json!({"language": code}))?;
            if self.settings.language != language {
                let mut settings = self.settings.clone();
                settings.language = language;
                if let Err(error) = self.commit_settings(settings, self.parent.clone(), save) {
                    self.report_change_error(error);
                }
            }
            return Ok(());
        }
        if let Some(command) = command
            .strip_prefix("ai")
            .filter(|rest| rest.starts_with(char::is_whitespace))
        {
            return self
                .run_ai(command, Origin::Agent(source), publish)
                .map(drop);
        }
        if !source.is_empty() {
            return Err("Only the Studio open command takes source text".into());
        }
        let fields: Vec<_> = command.split_ascii_whitespace().collect();
        match fields.as_slice() {
            ["save"] => {
                let (id, work) = self.source_for_save()?;
                publish(json!({"file": id}))?;
                self.queue_source_save(id, work)?;
                self.set_page(Page::Source);
                return Ok(());
            }
            ["revert"] => {
                if self.source_is_saving() {
                    return Err("Wait for the source save to complete".into());
                }
                let clean = self.reverted_source()?;
                publish(json!({"file": clean.filename()}))?;
                self.apply_reverted_source(clean);
                return Ok(());
            }
            _ => {}
        }
        let workspace = self.layout(self.catalog_pane());
        let studio = self.studio.as_mut().ok_or("No source loaded")?;
        if matches!(
            studio.run_command(command, &fields, &workspace, &self.atlas, publish)?,
            Intent::ShowSource
        ) {
            self.set_page(Page::Source);
            self.ui_dirty = true;
        }
        Ok(())
    }
}
