use std::path::Path;

use scriptsaber_studio::{files, live::Response};
use serde_json::{Value, json};

use super::{BridgeError, FileKind, NativeSession, Reply, split_command};

pub(crate) fn changes_session(input: &str) -> bool {
    let (command, args) = split_command(input);
    match command {
        "camera" | "frame" | "swing" => !matches!(args.trim(), "" | "get"),
        "pose" | "speed" => {
            let mut fields = args.split_whitespace();
            fields.next();
            !matches!((fields.next(), fields.next()), (None | Some("get"), None))
        }
        "replace-text" | "undo" | "redo" | "begin-drag" | "preview-drag" | "commit-edit"
        | "cancel-edit" | "cursor" | "step" | "example" | "paste-source" | "paste-commands"
        | "save" | "restore" => true,
        _ => false,
    }
}

impl NativeSession {
    pub(crate) fn live_query(&mut self, input: &str) -> Response {
        response(self.execute(input))
    }

    pub(crate) fn live_change(&mut self, input: &str, token: u32) -> (Response, Option<Value>) {
        let (command, args) = split_command(input);
        let document = self.engine.document_id();
        let cursor = self.engine.status()["cursor"].clone();
        let mut cursor_requested = false;
        let mut camera_mode = None;
        let result = match command {
            "save" if args.trim().is_empty() => self.save_bound_source().map(|()| Reply::Empty),
            "save" => Err(BridgeError::request("save takes no arguments")),
            "restore" => self.live_restore(args).map(|()| {
                camera_mode = Some("explicit");
                Reply::Empty
            }),
            _ => self.execute_observed(input, |name, args| match name {
                "cursor" => cursor_requested = true,
                "camera" => match args.split_whitespace().next() {
                    Some("set") => camera_mode = Some("explicit"),
                    Some("reset") => camera_mode = Some("auto"),
                    _ => {}
                },
                _ => {}
            }),
        };
        // A failing paste can leave a committed prefix, including a document switch.
        let update = (result.is_ok() || command == "paste-commands").then(|| {
            let document_changed = command == "restore" || document != self.engine.document_id();
            let cursor_changed = cursor_requested || cursor != self.engine.status()["cursor"];
            let mut notice = json!({
                "event": "liveChanged",
                "token": token,
                "documentChanged": document_changed,
                "cursorChanged": cursor_changed,
            });
            if let Some(camera_mode) = camera_mode {
                notice["cameraMode"] = json!(camera_mode);
            }
            if document_changed {
                let example = (command != "restore")
                    .then(|| self.engine.name().strip_suffix(".scriptsaber"))
                    .flatten();
                notice["example"] = json!(example);
            }
            notice
        });
        (response(result), update)
    }

    fn live_restore(&mut self, args: &str) -> super::BridgeResult<()> {
        if args.trim().is_empty() {
            return Err(BridgeError::request("restore requires a .toml file path"));
        }
        let path = Path::new(args.trim_end());
        FileKind::Session.require(path)?;
        let path = files::resolve(path).map_err(BridgeError::file)?;
        let toml = files::read_text(&path).map_err(BridgeError::file)?;
        self.restore(&toml, Some(path))
    }
}

fn response(result: super::BridgeResult<Reply>) -> Response {
    match result {
        Ok(Reply::Empty) => Response::Empty,
        Ok(Reply::Text(text)) => Response::Text(text),
        Ok(Reply::Json(value)) => Response::Json(value),
        Err(error) => Response::Error(error.message),
    }
}
