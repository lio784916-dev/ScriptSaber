use std::fmt::Write;

use scriptsaber_core::analysis::analyze;
use serde_json::{Value, json};

use crate::authoring::Result;

use super::{
    CommandOutput, Session, authoring::diagnostic_values, command::Command, document_lines,
};

impl Session {
    pub(super) fn ai_prompt_snapshot(&self) -> Result<Value> {
        if self.drag.is_some() {
            return Err("commit or cancel the active edit before preparing an AI prompt".into());
        }
        let source = self.current();
        let diagnostics = diagnostic_values(&analyze(source));
        let displayed = &self.preview.displayed;
        let view = self.view_settings();
        Ok(json!({
            "documentName": self.name(),
            "source": source,
            "currentRevision": self.revision,
            "diagnostics": diagnostics,
            "commandContext": {
                "cursor": {"line": self.line, "column": self.column},
                "stop": displayed.stop(),
                "displayedRevision": displayed.revision,
                "view": {
                    "left": view.left.json(),
                    "right": view.right.json(),
                },
            },
        }))
    }

    pub(crate) fn ai_prompt(&self, request: &str, commands: bool) -> Result<String> {
        let state = self.ai_prompt_snapshot()?;
        let mut prompt = String::from("# ScriptSaber Studio\n\n## Request\n\n");
        let request = request.trim();
        prompt.push_str(if request.is_empty() {
            "Repair the diagnostics while preserving the intended shape and materials."
        } else {
            request
        });
        prompt.push_str("\n\n## Reply format\n\n");
        if commands {
            writeln!(
                &mut prompt,
                "Return one logical command per line, optionally in a single Markdown code block labeled scriptsaber-commands. Use replace-text {} [{{\"start\":0,\"end\":0,\"text\":\"…\"}}] with half-open byte ranges in the original UTF-8 source, including its line endings and BOM. Source byte length is {}. A separator newline added by Markdown is outside those bytes. Put related replacements in one array. Use step NUMBER to select a geometry stop.",
                self.revision,
                self.current().len()
            )?;
        } else {
            prompt.push_str("Return the complete source in one Markdown code block labeled scriptsaber. Preserve unrelated code and comments, and include no surrounding prose.\n");
        }
        prompt.push_str("\n## ScriptSaber v1 syntax\n\n");
        prompt.push_str(include_str!("dsl-reference.txt"));
        prompt.push_str("\n## Verified examples\n\n");
        for example in super::builtin_examples()
            .iter()
            .filter(|example| example.source != self.current())
            .take(2)
        {
            writeln!(&mut prompt, "### {}\n", example.name)?;
            append_code_block(&mut prompt, "scriptsaber", example.source);
        }
        prompt.push_str("\n## Diagnostics and editing state\n\n");
        let current = state.get("commandContext").cloned().unwrap_or_default();
        append_code_block(
            &mut prompt,
            "json",
            &serde_json::to_string_pretty(&json!({
                "documentName": self.name(),
                "currentRevision": self.revision,
                "sourceByteLength": self.current().len(),
                "diagnostics": state["diagnostics"],
                "commandContext": current,
            }))?,
        );
        prompt.push_str("\n## Current source\n\n");
        append_code_block(&mut prompt, "scriptsaber", self.current());
        Ok(prompt)
    }

    pub(crate) fn paste_command_reply(&mut self, input: &str) -> Result<Value> {
        self.paste_commands(pasted_block(input, &["scriptsaber-commands", "commands"])?)
    }

    pub fn ai_context(&self) -> Result<String> {
        let snapshot = self.snapshot()?;
        let mut state = self.status();
        state["view"] = self.view.json();
        state["diagnostics"] = self.diagnostics()["diagnostics"].take();
        let state = serde_json::to_string_pretty(&state)?;
        let mut context = String::from("# ScriptSaber Studio session\n\n## Current source\n\n");
        append_code_block(&mut context, "scriptsaber", self.current());
        context.push_str("\n## Editing state and diagnostics\n\n");
        append_code_block(&mut context, "json", &state);
        context.push_str("\n## Restore session\n\n");
        append_code_block(&mut context, "toml", &snapshot);
        Ok(context)
    }

    /// Replace the document body as a single undoable edit.
    pub fn paste_source(&mut self, base_revision: u64, input: &str) -> Result<Value> {
        self.require_revision(base_revision)?;
        let source = pasted_source(input)?;
        self.replace(source)?;
        Ok(self.displayed_stop())
    }

    /// Apply logical commands in order. Source edits share one undo entry up to any
    /// explicit history move or document switch. The first error reports its
    /// one-based line, leaving the successful prefix applied and undoable.
    pub fn paste_commands(&mut self, input: &str) -> Result<Value> {
        self.paste_commands_observed(input, |_, _| {})
    }

    pub(super) fn paste_commands_observed(
        &mut self,
        input: &str,
        mut applied: impl FnMut(&str, &str),
    ) -> Result<Value> {
        let mut replies = Vec::new();
        let mut history_start = self.undo.len();
        for (line, command) in document_lines(input).enumerate() {
            let command = command.trim_start();
            if command.is_empty() {
                continue;
            }
            let (name, args) = command
                .split_once(char::is_whitespace)
                .unwrap_or((command, ""));
            let args = args.trim_start();
            let history_boundary = matches!(name, "undo" | "redo" | "example");
            if history_boundary {
                self.group_history_since(history_start);
            }
            let mut reply = Value::Null;
            let handled = Command::parse(name, args).map_or(Ok(false), |request| {
                self.execute_single(request, |output| {
                    reply = output_value(output);
                    Ok(())
                })
            });
            if history_boundary {
                history_start = self.undo.len();
            }
            let line = line + 1;
            let error = match handled {
                Ok(true) => {
                    applied(name, args);
                    replies.push(json!({"line": line, "command": name, "result": reply}));
                    continue;
                }
                Ok(false) => format!("unknown logical command: {name}"),
                Err(error) => error.to_string(),
            };
            self.group_history_since(history_start);
            return Err(format!("paste-commands line {line}: {error}").into());
        }
        self.group_history_since(history_start);
        Ok(json!({"commands": replies}))
    }
}

fn output_value(output: CommandOutput<'_>) -> Value {
    match output {
        CommandOutput::Text(text) => json!(text),
        CommandOutput::Json(value) => value,
        CommandOutput::Steps(steps) => steps.into_json(),
    }
}

fn append_code_block(out: &mut String, language: &str, body: &str) {
    let longest = body
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    writeln!(out, "{fence}{language}").expect("write to String");
    out.push_str(body);
    if !body.is_empty() && !body.ends_with(['\r', '\n']) {
        out.push('\n');
    }
    writeln!(out, "{fence}").expect("write to String");
}

fn pasted_source(input: &str) -> Result<&str> {
    pasted_block(input, &["scriptsaber", ".scriptsaber"])
}

fn pasted_block<'a>(input: &'a str, labels: &[&str]) -> Result<&'a str> {
    let mut blocks = Vec::new();
    let mut open = None;
    let mut offset = 0;
    for line in document_lines(input) {
        let start = offset;
        let end = start + line.len();
        let remaining = &input[end..];
        offset = end
            + if remaining.starts_with("\r\n") {
                2
            } else {
                usize::from(!remaining.is_empty())
            };
        let line = if start == 0 {
            line.strip_prefix('\u{feff}').unwrap_or(line)
        } else {
            line
        };
        let Some((length, label)) = code_fence(line) else {
            continue;
        };
        if let Some((opening_length, language, body_start)) = open {
            if length >= opening_length && label.is_empty() {
                blocks.push((language, &input[body_start..start]));
                open = None;
            }
        } else if !label.contains('`') {
            let language = label.split_whitespace().next().unwrap_or("");
            open = Some((length, language, offset));
        }
    }
    if open.is_some() {
        return Err("the pasted Markdown code block is missing a closing fence".into());
    }
    let mut marked = blocks.iter().filter(|(language, _)| {
        labels
            .iter()
            .any(|label| language.eq_ignore_ascii_case(label))
    });
    match (marked.next(), marked.next(), blocks.as_slice()) {
        (Some((_, source)), None, _) | (None, None, [(_, source)]) => Ok(source),
        (None, None, []) => Ok(input),
        _ => Err(format!(
            "the paste has multiple candidate code blocks; label one {}",
            labels[0]
        )
        .into()),
    }
}

fn code_fence(line: &str) -> Option<(usize, &str)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let length = trimmed.bytes().take_while(|&byte| byte == b'`').count();
    (length >= 3).then(|| (length, trimmed[length..].trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_ambiguous_or_unclosed_sources_without_modifying_the_document() {
        let mut session = Session::from_example("etched-saber").unwrap();
        for paste in ["```\nfoo\n```\n```\nbar\n```", "```scriptsaber\nfoo"] {
            let before = session.snapshot().unwrap();
            assert!(session.paste_source(1, paste).is_err());
            assert_eq!(session.snapshot().unwrap(), before);
        }
    }

    #[test]
    fn command_failure_keeps_the_applied_prefix_and_skips_later_lines() {
        let mut session = Session::from_example("etched-saber").unwrap();
        let commands = json!("speed left 2\nspeed right 6\npose right invalid\nspeed right reset");
        let mut applied = Vec::new();
        let error = session
            .execute_observed(
                "paste-commands",
                &commands.to_string(),
                |_| Ok(()),
                |command, args| applied.push((command.to_owned(), args.to_owned())),
            )
            .unwrap_err();
        assert!(error.to_string().starts_with("paste-commands line 3:"));
        assert_eq!(
            applied,
            [
                ("speed".to_owned(), "left 2".to_owned()),
                ("speed".to_owned(), "right 6".to_owned())
            ]
        );
        assert_eq!(session.view_settings().left.speed_mps, 2.0);
        assert_eq!(session.view_settings().right.speed_mps, 6.0);
    }

    #[test]
    fn a_pasted_prefix_has_one_history_entry_and_keeps_earlier_history_separate() {
        let mut session = Session::from_example("etched-saber").unwrap();
        let original = session.current_source();
        session.step(Some(4), |_| Ok(())).unwrap();
        session
            .replace_text(1, r#"[{"start":0,"end":0,"text":"// prior\n"}]"#)
            .unwrap();
        let prior = session.current_source();
        let error = session
            .paste_commands(concat!(
                "replace-text 2 [{\"start\":0,\"end\":0,\"text\":\"// first\\n\"}]\n",
                "speed right 6\n",
                "replace-text 3 [{\"start\":0,\"end\":0,\"text\":\"// second\\n\"}]\n",
                "replace-text 3 []\n",
                "speed right reset",
            ))
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("line 4: base revision 3 is stale")
        );
        let edited = session.current_source();
        assert!(edited.starts_with("// second\n// first\n// prior\n"));
        assert_eq!(session.undo(4).unwrap()["stop"], 4);
        assert_eq!(session.current(), &*prior);
        assert_eq!(session.undo(6).unwrap()["stop"], 4);
        assert_eq!(session.current(), &*original);
        session.redo(7).unwrap();
        assert_eq!(session.redo(8).unwrap()["stop"], 4);
        assert_eq!(session.current(), &*edited);
        assert_eq!(session.view_settings().right.speed_mps, 6.0);
    }

    #[test]
    fn an_explicit_history_move_finishes_the_pending_paste_group() {
        let mut session = Session::new("test.scriptsaber", "test").unwrap();
        let results = session
            .paste_commands(concat!(
                "paste-source 1 \"first\"\n",
                "paste-source 2 \"second\"\n",
                "undo 3\n",
                "show\n",
                "redo 5\n",
                "paste-source 7 \"third\"",
            ))
            .unwrap();
        assert_eq!(results["commands"][3]["result"], "test");
        assert_eq!(session.current(), "third");
        session.undo(8).unwrap();
        assert_eq!(session.current(), "second");
        session.undo(9).unwrap();
        assert_eq!(session.current(), "test");
    }
}
