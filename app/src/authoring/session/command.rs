use serde_json::Value;

use crate::authoring::{Result, Steps};

use super::Session;

pub enum CommandOutput<'a> {
    Text(&'a str),
    Json(Value),
    Steps(Steps<'a>),
}

/// The access an Engine command needs to a Studio session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandAccess {
    Read,
    Update,
}

/// Returns the access of a logical command. Unknown names belong to the host or are invalid.
/// Mixed commands take their access from the form of their arguments.
pub fn command_access(name: &str, args: &str) -> Option<CommandAccess> {
    Some(Command::parse(name, args)?.access())
}

#[derive(Clone, Copy)]
enum CommandKind {
    ReplaceText,
    Cursor,
    Show,
    Status,
    Check,
    Diagnostics,
    Complete,
    Steps,
    Step,
    Controls,
    BeginDrag,
    PreviewDrag,
    CommitEdit,
    CancelEdit,
    Undo,
    Redo,
    Pose,
    Speed,
    Tempo,
    SamplePreview,
    Events,
    Scene,
    Examples,
    Example,
    AiContext,
    AiPromptSnapshot,
    PasteSource,
    PasteCommands,
    Dump,
}

#[derive(Clone, Copy)]
pub(super) struct Command<'a> {
    kind: CommandKind,
    name: &'a str,
    args: &'a str,
}

impl<'a> Command<'a> {
    pub(super) fn parse(name: &'a str, args: &'a str) -> Option<Self> {
        use CommandKind::*;
        let kind = match name {
            "replace-text" => ReplaceText,
            "cursor" => Cursor,
            "show" => Show,
            "status" => Status,
            "check" => Check,
            "diagnostics" => Diagnostics,
            "complete" => Complete,
            "steps" => Steps,
            "step" => Step,
            "controls" => Controls,
            "begin-drag" => BeginDrag,
            "preview-drag" => PreviewDrag,
            "commit-edit" => CommitEdit,
            "cancel-edit" => CancelEdit,
            "undo" => Undo,
            "redo" => Redo,
            "pose" => Pose,
            "speed" => Speed,
            "tempo" => Tempo,
            "sample-preview" => SamplePreview,
            "events" => Events,
            "scene" => Scene,
            "examples" => Examples,
            "example" => Example,
            "ai-context" => AiContext,
            "ai-prompt-snapshot" => AiPromptSnapshot,
            "paste-source" => PasteSource,
            "paste-commands" => PasteCommands,
            "dump" => Dump,
            _ => return None,
        };
        Some(Self { kind, name, args })
    }

    fn access(self) -> CommandAccess {
        use CommandAccess::{Read, Update};
        use CommandKind::*;
        match self.kind {
            Show | Status | Check | Diagnostics | Complete | Steps | Controls | SamplePreview
            | Scene | Examples | AiContext | AiPromptSnapshot | Dump => Read,

            ReplaceText | Cursor | Step | BeginDrag | PreviewDrag | CommitEdit | CancelEdit
            | Undo | Redo | Example | PasteSource | PasteCommands => Update,

            Tempo | Events => view_access(self.args.split_whitespace()),
            Pose | Speed => view_access(self.args.split_whitespace().skip(1)),
        }
    }
}

fn view_access<'a>(mut fields: impl Iterator<Item = &'a str>) -> CommandAccess {
    match (fields.next(), fields.next()) {
        (None | Some("get"), None) => CommandAccess::Read,
        _ => CommandAccess::Update,
    }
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
        let Some(request) = Command::parse(command, arg) else {
            return Ok(false);
        };
        if matches!(request.kind, CommandKind::PasteCommands) {
            let commands = json_string(arg, "paste-commands requires JSON_STRING")?;
            publish(CommandOutput::Json(
                self.paste_commands_observed(&commands, applied)?,
            ))?;
            return Ok(true);
        }
        let handled = self.execute_single(request, publish)?;
        if handled {
            applied(command, arg);
        }
        Ok(handled)
    }

    pub(super) fn execute_single(
        &mut self,
        command: Command<'_>,
        publish: impl FnOnce(CommandOutput<'_>) -> Result<()>,
    ) -> Result<bool> {
        use CommandKind::*;
        let Command {
            kind,
            name,
            args: arg,
        } = command;
        if !arg.is_empty()
            && matches!(
                kind,
                Show | Status
                    | Check
                    | Diagnostics
                    | Steps
                    | Controls
                    | Dump
                    | Examples
                    | Scene
                    | AiContext
                    | AiPromptSnapshot
            )
        {
            return Err(format!("unexpected argument for {name}").into());
        }
        let response = match kind {
            ReplaceText => {
                let (base, replacements) = arg
                    .split_once(char::is_whitespace)
                    .filter(|(_, replacements)| !replacements.trim().is_empty())
                    .ok_or("replace-text requires BASE_REVISION JSON_ARRAY")?;
                let base = integer(base, "base revision")?;
                self.replace_text(base, replacements.trim_start())?
            }
            Cursor => {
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
            Show => {
                publish(CommandOutput::Text(self.current()))?;
                return Ok(true);
            }
            Status => self.status(),
            Check => self.check()?,
            Diagnostics => self.diagnostics(),
            Complete => {
                let offset = if arg.is_empty() {
                    None
                } else {
                    Some(integer(arg.trim_end(), "byte offset")?)
                };
                self.complete(offset)?
            }
            Steps => {
                publish(CommandOutput::Steps(self.steps()))?;
                return Ok(true);
            }
            Step => {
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
            Controls => self.controls()?,
            BeginDrag => {
                let [base, displayed, stop, step, role] =
                    arguments(arg, "begin-drag requires BASE DISPLAY STOP STEP ROLE")?;
                let base = integer(base, "base revision")?;
                let displayed = integer(displayed, "displayed revision")?;
                let stop = integer(stop, "stop")?;
                let step = integer(step, "control step")?;
                self.begin_drag(base, displayed, stop, step, role)?
            }
            PreviewDrag => {
                let [id, sequence, x, y] =
                    arguments(arg, "preview-drag requires ID SEQUENCE X_MM Y_MM")?;
                let id = integer(id, "edit ID")?;
                let sequence = integer(sequence, "sequence")?;
                self.preview_drag(id, sequence, [millimeters(x)?, millimeters(y)?])?
            }
            CommitEdit => {
                let [id, sequence] = arguments(arg, "commit-edit requires ID SEQUENCE")?;
                let id = integer(id, "edit ID")?;
                let sequence = integer(sequence, "sequence")?;
                self.commit_edit(id, sequence)?
            }
            CancelEdit => self.cancel_edit(integer(arg.trim_end(), "edit ID")?)?,
            Undo => self.undo(integer(arg.trim_end(), "base revision")?)?,
            Redo => self.redo(integer(arg.trim_end(), "base revision")?)?,
            Pose => self.pose_command(arg)?,
            Speed => self.speed_command(arg)?,
            Tempo => self.tempo_command(arg)?,
            SamplePreview => self.sample_preview_command(arg)?,
            Events => self.events_command(arg)?,
            Scene => self.render_scene().to_json(),
            Examples => Self::examples_json(),
            Example => {
                let name = arg.trim();
                if name.is_empty() {
                    return Err("example requires a name".into());
                }
                self.open_example(name)?;
                self.status()
            }
            AiContext => {
                publish(CommandOutput::Text(&self.ai_context()?))?;
                return Ok(true);
            }
            AiPromptSnapshot => self.ai_prompt_snapshot()?,
            PasteSource => {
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
            Dump => {
                publish(CommandOutput::Text(&self.snapshot()?))?;
                return Ok(true);
            }
            PasteCommands => return Ok(false),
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
