use serde_json::{Value, json};

use crate::authoring::diagnostic_value;

use super::{App, DisplayMode, Result, Studio};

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
            [tab @ ("edit" | "share")] => {
                publish(json!({"sourceSubPage": tab}))?;
                let page = if *tab == "share" {
                    super::SourcePage::Share
                } else {
                    super::SourcePage::Edit
                };
                studio.set_page(page);
                self.set_page(super::Page::Source);
                self.update_source_focus();
                self.ui_dirty = true;
            }
            ["step", requested] => {
                let next = if *requested == "last" {
                    count
                } else {
                    requested
                        .parse()
                        .map_err(|_| "studio step requires a nonnegative step number or last")?
                };
                studio.select_step(
                    next,
                    &super::Layout::new(&workspace, studio.page),
                    &self.atlas,
                    |view| publish(json!({"stop": view["stop"]})),
                )?;
                self.set_page(super::Page::Source);
                self.ui_dirty = true;
            }
            ["view", mode] => {
                let mode = match *mode {
                    "3d" => DisplayMode::Preview,
                    "section" => DisplayMode::Section,
                    "texture" => DisplayMode::Texture,
                    "material" => DisplayMode::Material,
                    _ => {
                        return Err("studio view requires 3d, section, texture, or material".into());
                    }
                };
                publish(json!({"displayMode": mode.key()}))?;
                studio.set_display_mode(mode);
                self.set_page(super::Page::Source);
                self.ui_dirty = true;
            }
            _ => return Err(format!("Unknown Studio command: {command}").into()),
        }
        Ok(())
    }
}
