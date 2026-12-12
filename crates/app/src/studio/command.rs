use scriptsaber_preview::uses_world_preview;
use serde_json::{Value, json};

use scriptsaber_authoring::diagnostic_value;

use super::{App, Result, Studio};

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
                Some(crate::ai::parse_capture_size(source)?)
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
            if self
                .studio
                .as_ref()
                .is_some_and(|studio| studio.pending_save.is_some())
            {
                return Err("Wait for the Studio save to complete".into());
            }
            let name = self.studio_copy_name("saber.scriptsaber");
            let studio = Studio::new(String::new(), name, source.into(), None)?;
            let (stop, count, _) = studio.session.selected_step();
            publish(json!({
                "diagnostics": studio.source.diagnostics.len(),
                "steps": count,
                "stop": stop,
            }))?;
            self.install_studio(studio);
            return Ok(());
        }
        if command == "ai-guide" && source.is_empty() {
            return publish(json!({"guide": crate::ai::agent_guide(&self.ai.host)}));
        }
        if command == "ai-host" {
            let host = crate::ai::Host::from_json(source)?;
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
            return self.run_ai(command, crate::ai::Origin::Agent(source), publish);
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
                self.set_page(super::Page::Source);
                return Ok(());
            }
            ["revert"] => {
                if self.source_is_saving() {
                    return Err("Wait for the source save to complete".into());
                }
                let clean = self.reverted_source()?;
                publish(json!({"file": clean.file.text}))?;
                self.apply_reverted_source(clean);
                return Ok(());
            }
            _ => {}
        }
        let workspace = self.layout(self.catalog_pane());
        let studio = self.studio.as_mut().ok_or("No source loaded")?;
        let (stop, count, _) = studio.session.selected_step();
        match fields.as_slice() {
            ["diagnostics"] => publish(Value::Array(
                studio
                    .source
                    .diagnostics
                    .iter()
                    .map(diagnostic_value)
                    .collect(),
            ))?,
            ["steps"] => {
                let mut result = studio.session.steps().into_json();
                result["stop"] = json!(stop);
                publish(result)?;
            }
            ["step", requested] => {
                let next = if *requested == "last" {
                    count
                } else {
                    requested
                        .parse()
                        .map_err(|_| "studio step requires a nonnegative step number or last")?
                };
                studio.select_step(next, &workspace, &self.atlas, |view| {
                    publish(json!({"stop": view["stop"]}))
                })?;
                self.set_page(super::Page::Source);
                self.ui_dirty = true;
            }
            _ => return Err(format!("Unknown Studio command: {command}").into()),
        }
        Ok(())
    }
}
