use std::path::{Path, PathBuf};

use scriptsaber_studio::files;
use serde_json::{Value, json};
use studio_engine::{CommandOutput, Result, Session};

#[cfg(windows)]
mod live;
#[cfg(windows)]
pub(crate) use live::changes_session;

#[derive(Clone, Copy)]
pub enum FileKind {
    Source,
    Session,
}

impl FileKind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Source => "scriptsaber",
            Self::Session => "toml",
        }
    }

    fn matches(self, path: &Path) -> bool {
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(self.extension()))
    }

    fn require(self, path: &Path) -> BridgeResult<()> {
        if self.matches(path) {
            Ok(())
        } else {
            Err(BridgeError::new(
                "unsupported-file",
                format!("Select a .{} file.", self.extension()),
            ))
        }
    }
}

pub trait FilePicker {
    fn open(&self) -> Result<Option<PathBuf>>;
    fn save(&self, suggested_name: &str, kind: FileKind) -> Result<Option<PathBuf>>;
}

pub struct NativeSession {
    engine: Session,
    source: Option<PathBuf>,
    restored_state: Option<PathBuf>,
}

impl NativeSession {
    pub fn new(startup: Option<&Path>) -> Result<Self> {
        let (engine, source) = if let Some(path) = startup {
            FileKind::Source.require(path)?;
            let name = file_name(path)?;
            let path = files::resolve(path)?;
            let engine = Session::new(name, files::read_text(&path)?)?;
            (engine, Some(path))
        } else {
            (Session::from_example("etched-saber")?, None)
        };
        Ok(Self {
            engine,
            source,
            restored_state: None,
        })
    }

    /// Only the native host can supply a filesystem path for a dropped file.
    pub fn handle_message(
        &mut self,
        message: &str,
        picker: &impl FilePicker,
        dropped: Option<&Path>,
    ) -> String {
        let request = serde_json::from_str::<Value>(message);
        let id = request
            .as_ref()
            .ok()
            .and_then(|request| request["id"].as_u64());
        let response = match (id, request) {
            (_, Err(error)) => Err(BridgeError::request(error)),
            (None, _) => Err(BridgeError::request(
                "expected an unsigned integer request ID",
            )),
            (Some(_), Ok(request)) => self.dispatch(&request, picker, dropped),
        };
        match response {
            Ok(value) => json!({"id": id, "ok": true, "result": value}),
            Err(error) => json!({"id": id, "ok": false, "error": {
                "code": error.code, "message": error.message,
            }}),
        }
        .to_string()
    }

    fn dispatch(
        &mut self,
        request: &Value,
        picker: &impl FilePicker,
        dropped: Option<&Path>,
    ) -> BridgeResult<Value> {
        let method = string_field(request, "method")?;
        let params = &request["params"];
        if dropped.is_some() && method != "openFile" {
            return Err(BridgeError::request("only openFile accepts a dropped file"));
        }
        match method {
            "execute" => self
                .execute(string_field(params, "command")?)
                .map(Reply::web),
            "openFile" => {
                if !params.is_null() && !params.as_object().is_some_and(|fields| fields.is_empty())
                {
                    return Err(BridgeError::request("openFile takes no parameters"));
                }
                let path = match dropped {
                    Some(path) => Some(path.to_path_buf()),
                    None => picker.open().map_err(BridgeError::file)?,
                };
                path.map_or(Ok(Value::Null), |path| self.open_file(&path))
            }
            "restoreSession" => {
                self.restore(string_field(params, "toml")?, None)?;
                Ok(Value::Null)
            }
            "saveFile" => self
                .save_file(picker, string_field(params, "name")?)
                .map(Value::Bool),
            "dumpSession" => self
                .dump_session(picker, string_field(params, "name")?)
                .map(Value::Bool),
            _ => Err(BridgeError::request(format!(
                "unknown native method: {method}"
            ))),
        }
    }

    fn execute(&mut self, input: &str) -> BridgeResult<Reply> {
        self.execute_observed(input, |_, _| {})
    }

    fn execute_observed(
        &mut self,
        input: &str,
        applied: impl FnMut(&str, &str),
    ) -> BridgeResult<Reply> {
        let (command, args) = split_command(input);
        let document = self.engine.document_id();
        let has_file = self.source.is_some();
        let mut response = Reply::Empty;
        let handled = self.engine.execute_observed(
            command,
            args,
            |output| {
                response = match output {
                    CommandOutput::Text(text) => Reply::Text(text.to_owned()),
                    CommandOutput::Json(mut value) => {
                        if command == "status" {
                            value["hasFile"] = Value::Bool(has_file);
                        }
                        Reply::Json(value)
                    }
                    CommandOutput::Steps(steps) => {
                        let mut value = steps.metadata().clone();
                        value["steps"] = steps.entries().collect();
                        Reply::Json(value)
                    }
                };
                Ok(())
            },
            applied,
        );
        // A failed batch can still have switched documents in its successful prefix.
        if self.engine.document_id() != document {
            self.source = None;
            self.restored_state = None;
        }
        if handled.map_err(BridgeError::command)? {
            Ok(response)
        } else {
            Err(BridgeError::new(
                "unknown-command",
                format!("unknown logical command: {command}"),
            ))
        }
    }

    fn open_file(&mut self, path: &Path) -> BridgeResult<Value> {
        let kind = if FileKind::Source.matches(path) {
            FileKind::Source
        } else if FileKind::Session.matches(path) {
            FileKind::Session
        } else {
            return Err(BridgeError::new(
                "unsupported-file",
                "Select a .scriptsaber or .toml file.",
            ));
        };
        let name = file_name(path)?;
        let path = files::resolve(path).map_err(BridgeError::file)?;
        let text = files::read_text(&path).map_err(BridgeError::file)?;
        let kind = match kind {
            FileKind::Source => {
                self.engine
                    .open_source(name, text)
                    .map_err(BridgeError::command)?;
                self.source = Some(path);
                self.restored_state = None;
                "source"
            }
            FileKind::Session => {
                self.restore(&text, Some(path))?;
                "session"
            }
        };
        Ok(json!({"name": name, "kind": kind}))
    }

    fn restore(&mut self, toml: &str, path: Option<PathBuf>) -> BridgeResult<()> {
        let engine = Session::restore(toml).map_err(BridgeError::command)?;
        self.engine = engine;
        self.source = None;
        self.restored_state = path;
        Ok(())
    }

    fn save_file(&mut self, picker: &impl FilePicker, name: &str) -> BridgeResult<bool> {
        if self.source.is_some() {
            self.save_bound_source()?;
            return Ok(true);
        }
        let Some(path) = choose_destination(picker, name, FileKind::Source)? else {
            return Ok(false);
        };
        let name = file_name(&path)?.to_owned();
        let path = files::resolve(&path).map_err(BridgeError::file)?;
        require_distinct(
            self.restored_state.as_deref(),
            &path,
            "The source file must be different from the restored session file.",
        )?;
        let text = self.engine.current_source();
        files::write_text(&path, &text).map_err(BridgeError::file)?;
        self.engine
            .rename_document(name)
            .map_err(BridgeError::command)?;
        self.source = Some(path);
        self.engine.mark_saved(text);
        Ok(true)
    }

    fn save_bound_source(&mut self) -> BridgeResult<()> {
        let path = self.source.as_deref().ok_or_else(|| {
            BridgeError::file("No source file is bound. Use Save source in the Studio window.")
        })?;
        let text = self.engine.current_source();
        files::write_text(path, &text).map_err(BridgeError::file)?;
        self.engine.mark_saved(text);
        Ok(())
    }

    fn dump_session(&self, picker: &impl FilePicker, name: &str) -> BridgeResult<bool> {
        let toml = self.engine.snapshot().map_err(BridgeError::command)?;
        let Some(path) = choose_destination(picker, name, FileKind::Session)? else {
            return Ok(false);
        };
        let path = files::resolve(&path).map_err(BridgeError::file)?;
        require_distinct(
            self.source.as_deref(),
            &path,
            "The session file must be different from the source file.",
        )?;
        files::write_text(&path, &toml).map_err(BridgeError::file)?;
        Ok(true)
    }
}

enum Reply {
    Empty,
    Text(String),
    Json(Value),
}

impl Reply {
    fn web(self) -> Value {
        match self {
            Self::Empty => json!({"kind": "empty"}),
            Self::Text(text) => json!({"kind": "text", "text": text}),
            Self::Json(value) => json!({"kind": "json", "value": value}),
        }
    }
}

fn split_command(input: &str) -> (&str, &str) {
    let line = input.trim_end_matches(['\r', '\n']).trim_start();
    let (command, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    (command, args.trim_start())
}

fn string_field<'a>(object: &'a Value, name: &str) -> BridgeResult<&'a str> {
    object[name]
        .as_str()
        .ok_or_else(|| BridgeError::request(format!("expected a string field: {name}")))
}

fn file_name(path: &Path) -> BridgeResult<&str> {
    path.file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| BridgeError::file("expected a file with a Unicode name"))
}

fn choose_destination(
    picker: &impl FilePicker,
    name: &str,
    kind: FileKind,
) -> BridgeResult<Option<PathBuf>> {
    let suggestion: String = name
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let suggestion = suggestion.trim().trim_end_matches(['.', ' ']);
    let suggestion = if suggestion.is_empty() {
        "scriptsaber-studio"
    } else {
        suggestion
    };
    let suggestion = if kind.matches(Path::new(suggestion)) {
        suggestion.to_owned()
    } else {
        format!("{suggestion}.{}", kind.extension())
    };
    let path = picker.save(&suggestion, kind).map_err(BridgeError::file)?;
    if let Some(path) = &path {
        kind.require(path)?;
    }
    Ok(path)
}

fn require_distinct(protected: Option<&Path>, path: &Path, message: &str) -> BridgeResult<()> {
    if let Some(protected) = protected
        && files::same_file(protected, path).map_err(BridgeError::file)?
    {
        return Err(BridgeError::file(message));
    }
    Ok(())
}

type BridgeResult<T> = std::result::Result<T, BridgeError>;

#[derive(Debug)]
struct BridgeError {
    code: &'static str,
    message: String,
}

impl BridgeError {
    fn new(code: &'static str, message: impl ToString) -> Self {
        Self {
            code,
            message: message.to_string(),
        }
    }

    fn request(message: impl ToString) -> Self {
        Self::new("invalid-request", message)
    }

    fn command(message: impl ToString) -> Self {
        Self::new("command-error", message)
    }

    fn file(message: impl ToString) -> Self {
        Self::new("file-error", message)
    }
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for BridgeError {}

#[cfg(test)]
mod tests;
