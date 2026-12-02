use serde_json::Value;

use crate::{Result, Steps};

use super::Session;

pub enum CommandOutput<'a> {
    Text(&'a str),
    Json(Value),
    Steps(Steps<'a>),
}

impl Session {
    /// Run a logical command and pass its response, if any, to the host.
    /// Returns false for commands outside the engine's vocabulary.
    pub fn execute(
        &mut self,
        command: &str,
        arg: &str,
        publish: impl FnOnce(CommandOutput<'_>) -> Result<()>,
    ) -> Result<bool> {
        self.execute_observed(command, arg, publish, |_, _| {})
    }

    /// Observe each successfully applied logical command, including the prefix of a failed paste.
    pub fn execute_observed(
        &mut self,
        command: &str,
        arg: &str,
        publish: impl FnOnce(CommandOutput<'_>) -> Result<()>,
        mut applied: impl FnMut(&str, &str),
    ) -> Result<bool> {
        if command == "paste-commands" {
            let commands = json_string(arg, "paste-commands requires JSON_STRING")?;
            publish(CommandOutput::Json(
                self.paste_commands_observed(&commands, applied)?,
            ))?;
            return Ok(true);
        }
        let handled = self.execute_single(command, arg, publish)?;
        if handled {
            applied(command, arg);
        }
        Ok(handled)
    }

    pub(super) fn execute_single(
        &mut self,
        command: &str,
        arg: &str,
        publish: impl FnOnce(CommandOutput<'_>) -> Result<()>,
    ) -> Result<bool> {
        if !arg.is_empty()
            && matches!(
                command,
                "show"
                    | "status"
                    | "check"
                    | "diagnostics"
                    | "steps"
                    | "controls"
                    | "dump"
                    | "examples"
                    | "scene"
                    | "ai-context"
                    | "ai-prompt-snapshot"
            )
        {
            return Err(format!("unexpected argument for {command}").into());
        }
        let response = match command {
            "replace-text" => {
                let (base, replacements) = arg
                    .split_once(char::is_whitespace)
                    .filter(|(_, replacements)| !replacements.trim().is_empty())
                    .ok_or("replace-text requires BASE_REVISION JSON_ARRAY")?;
                let base = integer(base, "base revision")?;
                self.replace_text(base, replacements.trim_start())?
            }
            "cursor" => {
                let position = || -> Option<(i64, i64)> {
                    let mut fields = arg.split_whitespace();
                    let line = fields.next()?.parse().ok()?;
                    let column = fields.next()?.parse().ok()?;
                    if fields.next().is_some() {
                        return None;
                    }
                    Some((line, column))
                };
                let (line, column) =
                    position().ok_or("cursor requires two integers: line column")?;
                self.move_cursor(line, column)?;
                return Ok(true);
            }
            "show" => {
                publish(CommandOutput::Text(self.current()))?;
                return Ok(true);
            }
            "status" => self.status(),
            "check" => self.check()?,
            "diagnostics" => self.diagnostics(),
            "complete" => {
                let offset = if arg.is_empty() {
                    None
                } else {
                    Some(integer(arg.trim_end(), "byte offset")?)
                };
                self.complete(offset)?
            }
            "steps" => {
                publish(CommandOutput::Steps(self.steps()))?;
                return Ok(true);
            }
            "step" => {
                let requested = if arg.is_empty() {
                    None
                } else {
                    Some(
                        arg.trim_end()
                            .parse()
                            .map_err(|_| "step requires a nonnegative integer stop number")?,
                    )
                };
                self.step(requested, |view| publish(CommandOutput::Json(view)))?;
                return Ok(true);
            }
            "controls" => self.controls()?,
            "begin-drag" => {
                let [base, displayed, stop, step, role] =
                    arguments(arg, "begin-drag requires BASE DISPLAY STOP STEP ROLE")?;
                let base = integer(base, "base revision")?;
                let displayed = integer(displayed, "displayed revision")?;
                let stop = integer(stop, "stop")?;
                let step = integer(step, "control step")?;
                self.begin_drag(base, displayed, stop, step, role)?
            }
            "preview-drag" => {
                let [id, sequence, x, y] =
                    arguments(arg, "preview-drag requires ID SEQUENCE X_MM Y_MM")?;
                let id = integer(id, "edit ID")?;
                let sequence = integer(sequence, "sequence")?;
                self.preview_drag(id, sequence, [millimeters(x)?, millimeters(y)?])?
            }
            "commit-edit" => {
                let [id, sequence] = arguments(arg, "commit-edit requires ID SEQUENCE")?;
                let id = integer(id, "edit ID")?;
                let sequence = integer(sequence, "sequence")?;
                self.commit_edit(id, sequence)?
            }
            "cancel-edit" => self.cancel_edit(integer(arg.trim_end(), "edit ID")?)?,
            "undo" => self.undo(integer(arg.trim_end(), "base revision")?)?,
            "redo" => self.redo(integer(arg.trim_end(), "base revision")?)?,
            "camera" => self.camera_command(arg)?,
            "pose" => self.pose_command(arg)?,
            "speed" => self.speed_command(arg)?,
            "frame" => self.frame_command(arg)?,
            "swing" => self.swing_command(arg)?,
            "motion" => self.motion_command(arg)?,
            "scene" => self.render_scene().to_json(),
            "examples" => Self::examples_json(),
            "example" => {
                let name = arg.trim();
                if name.is_empty() {
                    return Err("example requires a name".into());
                }
                self.open_example(name)?;
                self.status()
            }
            "ai-context" => {
                publish(CommandOutput::Text(&self.ai_context()?))?;
                return Ok(true);
            }
            "ai-prompt-snapshot" => self.ai_prompt_snapshot()?,
            "paste-source" => {
                let mut input = arg.trim_start();
                let mut base = self.revision;
                if !input.is_empty() && !input.starts_with('"') {
                    let (revision, payload) = input
                        .split_once(char::is_whitespace)
                        .ok_or("paste-source requires [BASE_REVISION] JSON_STRING")?;
                    base = integer(revision, "base revision")?;
                    input = payload.trim_start();
                }
                self.paste_source(
                    base,
                    &json_string(input, "paste-source requires [BASE_REVISION] JSON_STRING")?,
                )?
            }
            "dump" => {
                publish(CommandOutput::Text(&self.snapshot()?))?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        publish(CommandOutput::Json(response))?;
        Ok(true)
    }
}

fn json_string(input: &str, usage: &str) -> Result<String> {
    if input.is_empty() {
        return Err(usage.into());
    }
    serde_json::from_str(input).map_err(|error| format!("{usage}: {error}").into())
}

fn arguments<'a, const N: usize>(arg: &'a str, usage: &str) -> Result<[&'a str; N]> {
    arg.split_whitespace()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| usage.into())
}

fn integer<T: std::str::FromStr>(field: &str, name: &str) -> Result<T> {
    field
        .parse()
        .map_err(|_| format!("{name} requires a nonnegative integer").into())
}

fn millimeters(field: &str) -> Result<Option<f64>> {
    if field == "-" {
        return Ok(None);
    }
    Ok(Some(
        field
            .parse()
            .map_err(|_| "expected a position in millimeters or -")?,
    ))
}
