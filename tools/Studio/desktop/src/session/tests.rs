use std::{cell::RefCell, fs};

use super::*;

#[derive(Default)]
struct Picker {
    opened: Option<PathBuf>,
    saved: Option<PathBuf>,
    suggestions: RefCell<Vec<String>>,
}

impl FilePicker for Picker {
    fn open(&self) -> Result<Option<PathBuf>> {
        Ok(self.opened.clone())
    }

    fn save(&self, suggested_name: &str, kind: FileKind) -> Result<Option<PathBuf>> {
        assert!(kind.matches(Path::new(suggested_name)));
        self.suggestions.borrow_mut().push(suggested_name.into());
        Ok(self.saved.clone())
    }
}

fn message(
    session: &mut NativeSession,
    request: Value,
    picker: &Picker,
    drop: Option<&Path>,
) -> Value {
    let reply: Value =
        serde_json::from_str(&session.handle_message(&request.to_string(), picker, drop)).unwrap();
    assert_eq!(reply["id"], request["id"]);
    reply
}

fn call(session: &mut NativeSession, method: &str, params: Value, picker: &Picker) -> Value {
    message(
        session,
        json!({"id": 19, "method": method, "params": params}),
        picker,
        None,
    )
}

fn execute(session: &mut NativeSession, line: &str) -> Value {
    call(
        session,
        "execute",
        json!({"command": line}),
        &Picker::default(),
    )
}

fn result(reply: Value) -> Value {
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}

fn command(session: &mut NativeSession, line: &str) -> Value {
    result(execute(session, line))
}

fn show(session: &mut NativeSession) -> String {
    command(session, "show")["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn status(session: &mut NativeSession) -> Value {
    command(session, "status")["value"].clone()
}

fn append(session: &mut NativeSession, suffix: &str) {
    let revision = status(session)["revision"].as_u64().unwrap();
    let end = show(session).len();
    let edits = json!([{"start": end, "end": end, "text": suffix}]);
    assert_eq!(
        command(session, &format!("replace-text {revision} {edits}"))["kind"],
        "json"
    );
}

#[test]
fn command_round_trip_and_toml_restore_keep_the_live_session_coherent() {
    let picker = Picker::default();
    let mut session = NativeSession::new(None).unwrap();
    assert_eq!(status(&mut session)["name"], "etched-saber.scriptsaber");
    assert_eq!(status(&mut session)["hasFile"], false);
    let original = show(&mut session);
    assert_eq!(
        command(&mut session, " \tcursor 1 1\r\n"),
        json!({"kind": "empty"})
    );
    append(&mut session, "\n// Edited\n");
    let edited = show(&mut session);
    assert_eq!(edited, format!("{original}\n// Edited\n"));
    let after_edit = status(&mut session);
    assert_eq!(after_edit["dirty"], true);
    assert_eq!(after_edit["canUndo"], true);
    let scene = command(&mut session, "scene");
    assert_eq!(
        scene["value"]["source"]["currentRevision"],
        after_edit["revision"]
    );
    assert!(command(&mut session, "steps")["value"]["steps"].is_array());

    command(&mut session, &format!("undo {}", after_edit["revision"]));
    assert_eq!(show(&mut session), original);
    let after_undo = status(&mut session);
    assert_eq!(after_undo["canRedo"], true);
    command(&mut session, &format!("redo {}", after_undo["revision"]));
    assert_eq!(show(&mut session), edited);

    let toml = command(&mut session, "dump")["text"].clone();
    assert_eq!(
        execute(&mut session, "replace-text oops []")["error"]["code"],
        "command-error"
    );
    assert_eq!(
        execute(&mut session, "foo")["error"]["code"],
        "unknown-command"
    );
    assert_eq!(
        call(&mut session, "execute", json!({}), &picker)["error"]["code"],
        "invalid-request"
    );
    assert_eq!(
        call(
            &mut session,
            "restoreSession",
            json!({"toml": "broken"}),
            &picker
        )["error"]["code"],
        "command-error"
    );
    let invalid: Value = serde_json::from_str(&session.handle_message("[", &picker, None)).unwrap();
    assert_eq!(invalid["id"], Value::Null);
    assert_eq!(invalid["error"]["code"], "invalid-request");
    assert_eq!(command(&mut session, "dump")["text"], toml);

    command(&mut session, "example blade-and-grip");
    assert_ne!(show(&mut session), edited);
    assert_eq!(
        result(call(
            &mut session,
            "restoreSession",
            json!({"toml": toml}),
            &picker
        )),
        Value::Null
    );
    assert_eq!(show(&mut session), edited);
    let restored = status(&mut session);
    assert_eq!(restored["name"], "etched-saber.scriptsaber");
    assert_eq!(restored["dirty"], true);
    assert_eq!(command(&mut session, "dump")["text"], toml);
}

#[test]
fn direct_save_keeps_exact_bytes_and_failed_open_or_save_keeps_the_file_association() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("元のファイル.SCRIPTSABER");
    let original = "\u{feff}// 刃\r\nblade {\r\n    let body = box(1mm, 1mm, 1mm)\r\n}\r\n";
    fs::write(&path, original).unwrap();
    let mut session = NativeSession::new(Some(&path)).unwrap();
    assert_eq!(status(&mut session)["name"], "元のファイル.SCRIPTSABER");
    assert_eq!(status(&mut session)["hasFile"], true);
    assert_eq!(show(&mut session), original);
    let invalid = dir.path().join("invalid.scriptsaber");
    fs::write(&invalid, [0xff]).unwrap();
    let picker = Picker {
        opened: Some(invalid),
        ..Picker::default()
    };

    append(&mut session, "// 改行\r\n");
    let edited = show(&mut session);
    let before = status(&mut session);
    assert_eq!(
        call(&mut session, "openFile", Value::Null, &picker)["error"]["code"],
        "file-error"
    );
    assert_eq!(
        call(&mut session, "openFile", json!({"path": path}), &picker)["error"]["code"],
        "invalid-request"
    );
    assert_eq!(status(&mut session), before);

    let original_permissions = fs::metadata(&path).unwrap().permissions();
    let mut read_only = original_permissions.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&path, read_only).unwrap();
    let failed = call(
        &mut session,
        "saveFile",
        json!({"name": "ignored"}),
        &picker,
    );
    fs::set_permissions(&path, original_permissions).unwrap();
    assert_eq!(failed["error"]["code"], "file-error");
    assert_eq!(status(&mut session), before);
    assert_eq!(fs::read(&path).unwrap(), original.as_bytes());

    assert_eq!(
        result(call(
            &mut session,
            "saveFile",
            json!({"name": "ignored"}),
            &picker
        )),
        true
    );
    assert_eq!(
        fs::read(&path).unwrap(),
        format!("{original}// 改行\r\n").as_bytes()
    );
    assert_eq!(fs::read(&path).unwrap(), edited.as_bytes());
    assert_eq!(status(&mut session)["dirty"], false);
    assert_eq!(status(&mut session)["revision"], before["revision"]);
    assert!(picker.suggestions.borrow().is_empty());
}

#[test]
fn examples_and_restores_detach_source_and_save_as_uses_the_selected_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.scriptsaber");
    let original = include_str!("../../../../../examples/compact-prism-core.scriptsaber");
    fs::write(&path, original).unwrap();
    let mut session = NativeSession::new(None).unwrap();
    let cancel = Picker::default();
    let dropped = message(
        &mut session,
        json!({"id": 2, "method": "openFile"}),
        &cancel,
        Some(&path),
    );
    assert_eq!(
        result(dropped),
        json!({"name": "original.scriptsaber", "kind": "source"})
    );

    let batch = json!("example compact-prism-core\nunknown-command");
    let error = execute(&mut session, &format!("paste-commands {batch}"));
    assert_eq!(error["error"]["code"], "command-error");
    assert_eq!(
        status(&mut session)["name"],
        "compact-prism-core.scriptsaber"
    );
    append(&mut session, "\n// example edit\n");
    let before = status(&mut session);
    assert_eq!(
        result(call(
            &mut session,
            "saveFile",
            json!({"name": "compact-prism-core.scriptsaber"}),
            &cancel
        )),
        false
    );
    assert_eq!(status(&mut session), before);
    assert_eq!(
        &*cancel.suggestions.borrow(),
        &["compact-prism-core.scriptsaber"]
    );

    let snapshot = dir.path().join("checkpoint.toml");
    let dump = Picker {
        saved: Some(snapshot.clone()),
        ..Picker::default()
    };
    let toml = command(&mut session, "dump")["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        result(call(
            &mut session,
            "dumpSession",
            json!({"name": "checkpoint"}),
            &dump
        )),
        true
    );
    assert_eq!(fs::read_to_string(&snapshot).unwrap(), toml);
    assert_eq!(&*dump.suggestions.borrow(), &["checkpoint.toml"]);

    let selected = Picker {
        opened: Some(path.clone()),
        ..Picker::default()
    };
    assert_eq!(
        result(call(&mut session, "openFile", Value::Null, &selected))["kind"],
        "source"
    );
    let alias = dir.path().join("source-alias.toml");
    fs::hard_link(&path, &alias).unwrap();
    let attempt = Picker {
        saved: Some(alias),
        ..Picker::default()
    };
    assert_eq!(
        call(
            &mut session,
            "dumpSession",
            json!({"name": "alias"}),
            &attempt
        )["error"]["code"],
        "file-error"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), original);

    let dropped = message(
        &mut session,
        json!({"id": 3, "method": "openFile"}),
        &cancel,
        Some(&snapshot),
    );
    assert_eq!(
        result(dropped),
        json!({"name": "checkpoint.toml", "kind": "session"})
    );
    assert_eq!(command(&mut session, "dump")["text"], toml);
    assert_eq!(status(&mut session)["dirty"], true);
    let alias = dir.path().join("session-alias.scriptsaber");
    fs::hard_link(&snapshot, &alias).unwrap();
    let attempt = Picker {
        saved: Some(alias),
        ..Picker::default()
    };
    assert_eq!(
        call(&mut session, "saveFile", json!({"name": "alias"}), &attempt)["error"]["code"],
        "file-error"
    );
    assert_eq!(fs::read_to_string(&snapshot).unwrap(), toml);
    assert_eq!(status(&mut session)["dirty"], true);

    append(&mut session, "\n// preserved history\n");
    let renamed = dir.path().join("new-name.scriptsaber");
    let save_as = Picker {
        saved: Some(renamed.clone()),
        ..Picker::default()
    };
    assert_eq!(
        result(call(
            &mut session,
            "saveFile",
            json!({"name": "../other"}),
            &save_as
        )),
        true
    );
    assert_eq!(&*save_as.suggestions.borrow(), &[".._other.scriptsaber"]);
    assert_eq!(fs::read_to_string(&renamed).unwrap(), show(&mut session));
    let saved = status(&mut session);
    assert_eq!(saved["name"], "new-name.scriptsaber");
    assert_eq!(saved["hasFile"], true);
    assert_eq!(saved["dirty"], false);
    assert_eq!(saved["canUndo"], true);
    command(&mut session, &format!("undo {}", saved["revision"]));
    assert_eq!(status(&mut session)["dirty"], true);
    assert_eq!(
        result(call(
            &mut session,
            "saveFile",
            json!({"name": "ignored"}),
            &cancel
        )),
        true
    );
    assert_eq!(fs::read_to_string(renamed).unwrap(), show(&mut session));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}
