use std::slice;

use studio_engine::builtin_examples;

use super::*;

fn allocate(bytes: &[u8]) -> u32 {
    let handle = studio_alloc_v1(bytes.len().try_into().unwrap());
    assert_ne!(handle, 0);
    assert_eq!(studio_buffer_kind_v1(handle), Kind::Input as u32);
    assert_eq!(studio_buffer_len_v1(handle), bytes.len());
    if !bytes.is_empty() {
        let destination = studio_buffer_ptr_v1(handle);
        assert!(!destination.is_null());
        // The live input allocation is writable for exactly `bytes.len()` bytes.
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), destination, bytes.len()) };
    }
    handle
}

fn release(handle: u32) {
    assert_eq!(studio_free_v1(handle), 1);
}

fn receive(handle: u32, kind: Kind) -> String {
    assert_ne!(handle, 0);
    assert_eq!(studio_buffer_kind_v1(handle), kind as u32);
    let len = studio_buffer_len_v1(handle);
    let address = studio_buffer_ptr_v1(handle);
    let text = if len == 0 {
        assert!(address.is_null());
        String::new()
    } else {
        assert!(!address.is_null());
        // Copy the live response bytes before freeing the allocation.
        let bytes = unsafe { slice::from_raw_parts(address, len) };
        str::from_utf8(bytes).unwrap().to_owned()
    };
    release(handle);
    text
}

fn example(name: &str) -> u32 {
    let name = allocate(name.as_bytes());
    let reply = studio_session_example_v1(name);
    release(name);
    receive(reply, Kind::Session).parse().unwrap()
}

fn execute(session: u32, line: &str, kind: Kind) -> String {
    let command = allocate(line.as_bytes());
    let response = studio_execute_v1(session, command);
    release(command);
    receive(response, kind)
}

#[test]
fn opens_and_switches_built_in_examples() {
    let session = example("etched-saber");
    let mut expected = Session::from_example("etched-saber").unwrap();
    assert_eq!(builtin_examples().len(), 4);
    assert_eq!(
        execute(session, "examples", Kind::Json),
        Session::examples_json().to_string()
    );
    assert_eq!(execute(session, "show", Kind::Text), expected.current());
    assert_eq!(
        execute(session, "steps", Kind::Json),
        expected.steps().to_string()
    );
    expected.open_example("blade-and-grip").unwrap();
    assert_eq!(
        execute(session, "example blade-and-grip", Kind::Json),
        expected.status().to_string()
    );
    assert_eq!(execute(session, "show", Kind::Text), expected.current());
    assert!(receive(studio_session_drop_v1(session), Kind::Empty).is_empty());
}

#[test]
fn replaces_text_and_exposes_completion_diagnostics_scene_and_history() {
    let session = example("etched-saber");
    let mut expected = Session::from_example("etched-saber").unwrap();
    let original = execute(session, "show", Kind::Text);
    let final_stop = expected.steps().entries().count();
    expected.step(Some(final_stop), |_| Ok(())).unwrap();
    execute(session, &format!("step {final_stop}"), Kind::Json);
    let original_scene = expected.render_scene();
    assert!(!original_scene.hands[0].meshes.is_empty());
    assert_eq!(
        execute(session, "scene", Kind::Json),
        original_scene.to_json().to_string()
    );

    let body = "section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
    let start = original.find(body).unwrap();
    let end = start + body.len();
    let draft = "section.";
    let replacements = format!(r#"[{{"start":{start},"end":{end},"text":"{draft}"}}]"#);
    let expected_edit = expected.replace_text(1, &replacements).unwrap();
    assert_eq!(
        execute(
            session,
            &format!("replace-text 1 {replacements}"),
            Kind::Json
        ),
        expected_edit.to_string()
    );
    let offset = start + draft.len();
    let completion = expected.complete(Some(offset)).unwrap();
    assert_eq!(completion["candidates"][0]["label"], "extrude");
    assert_eq!(
        execute(session, &format!("complete {offset}"), Kind::Json),
        completion.to_string()
    );
    let analysis = expected.diagnostics();
    assert!(!analysis["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(
        execute(session, "diagnostics", Kind::Json),
        analysis.to_string()
    );
    assert_eq!(
        execute(session, "scene", Kind::Json),
        expected.render_scene().to_json().to_string()
    );
    assert_eq!(execute(session, "show", Kind::Text), expected.current());

    assert_eq!(
        execute(session, "undo 2", Kind::Json),
        expected.undo(2).unwrap().to_string()
    );
    assert_eq!(execute(session, "show", Kind::Text), original);
    assert_eq!(
        execute(session, "redo 3", Kind::Json),
        expected.redo(3).unwrap().to_string()
    );
    assert_eq!(execute(session, "show", Kind::Text), expected.current());
    assert!(receive(studio_session_drop_v1(session), Kind::Empty).is_empty());
}

#[test]
fn reads_files_as_strict_utf8_and_preserves_source_bytes() {
    let name = allocate("作例.scriptsaber".as_bytes());
    let source = "\u{feff}// 日本語と😀\r\nblade { let core = box(52mm, 32mm, 700mm) }\r\n";
    let data = allocate(source.as_bytes());
    let session: u32 = receive(studio_session_new_v1(name, data), Kind::Session)
        .parse()
        .unwrap();
    release(data);
    let status = Session::new("作例.scriptsaber", source).unwrap().status();
    assert_eq!(execute(session, "status", Kind::Json), status.to_string());

    let malformed = allocate(b"//\n\xf0\x28\x8c\xbc");
    assert_eq!(
        receive(studio_session_new_v1(name, malformed), Kind::InvalidUtf8),
        "invalid UTF-8 in source at byte 3"
    );
    release(malformed);
    release(name);

    let show = allocate(b"show");
    let reply = studio_execute_v1(session, show);
    release(show);
    assert!(receive(studio_session_drop_v1(session), Kind::Empty).is_empty());
    assert_eq!(receive(reply, Kind::Text).as_bytes(), source.as_bytes());
}

#[test]
fn errors_do_not_break_live_sessions_or_reuse_closed_handles() {
    let open = example("blade-and-grip");
    let other = example("compact-prism-core");
    let initial = execute(open, "show", Kind::Text);
    let command = allocate(b"show");
    assert!(!receive(studio_execute_v1(command, command), Kind::InvalidSession).is_empty());
    assert!(!receive(studio_execute_v1(open, other), Kind::InvalidBuffer).is_empty());
    release(command);
    assert!(!receive(studio_execute_v1(open, command), Kind::InvalidBuffer).is_empty());
    assert_eq!(studio_free_v1(command), 0);
    assert_eq!(studio_buffer_kind_v1(command), 0);
    assert_eq!(studio_buffer_len_v1(command), 0);
    assert!(studio_buffer_ptr_v1(command).is_null());

    let malformed = allocate(b"s\xffhow");
    assert_eq!(
        receive(studio_execute_v1(open, malformed), Kind::InvalidUtf8),
        "invalid UTF-8 in command at byte 1"
    );
    release(malformed);
    let name = allocate(b"unknown");
    assert!(receive(studio_session_example_v1(name), Kind::CommandError).contains("unknown"));
    release(name);
    assert!(execute(open, "invalid", Kind::UnknownCommand).contains("invalid"));
    assert!(execute(open, "replace-text 42 []", Kind::CommandError).contains("revision"));
    assert!(execute(open, "replace-text 1 [", Kind::CommandError).contains("JSON"));
    assert!(execute(open, "cursor 1 1", Kind::Empty).is_empty());
    assert_eq!(execute(open, "show", Kind::Text), initial);

    assert!(receive(studio_session_drop_v1(open), Kind::Empty).is_empty());
    let new = example("blade-and-grip");
    assert_ne!(open, new);
    assert!(!receive(studio_session_drop_v1(open), Kind::InvalidSession).is_empty());
    assert!(!execute(open, "show", Kind::InvalidSession).is_empty());
    assert_eq!(execute(new, "show", Kind::Text), initial);
    assert!(receive(studio_session_drop_v1(other), Kind::Empty).is_empty());
    assert!(receive(studio_session_drop_v1(new), Kind::Empty).is_empty());
}

#[test]
fn restores_session_from_toml_snapshot_and_rejects_invalid_toml() {
    let source = example("etched-saber");
    execute(source, "step 13", Kind::Json);
    execute(source, "speed right 6.5", Kind::Json);
    execute(source, "frame on", Kind::Json);
    let dumped = execute(source, "dump", Kind::Text);
    let expected_scene = execute(source, "scene", Kind::Json);

    let snapshot = allocate(dumped.as_bytes());
    let restored: u32 = receive(studio_session_restore_v1(snapshot), Kind::Session)
        .parse()
        .unwrap();
    release(snapshot);
    assert_eq!(execute(restored, "scene", Kind::Json), expected_scene);

    let invalid = allocate(b"format = \"invalid\"\nversion = 99\n");
    assert!(!receive(studio_session_restore_v1(invalid), Kind::CommandError).is_empty());
    release(invalid);
    assert_eq!(execute(restored, "scene", Kind::Json), expected_scene);

    assert!(receive(studio_session_drop_v1(source), Kind::Empty).is_empty());
    assert!(receive(studio_session_drop_v1(restored), Kind::Empty).is_empty());
}
