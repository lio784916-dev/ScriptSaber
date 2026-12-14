use super::super::*;
use super::studio_support::{
    SECTION, chat_result, complete, hit, input, open_source, reply, session, workspace_hit,
};
use scriptsaber_ui::editor::FONT_SIZE;
use scriptsaber_views::StudioAction;
use serde_json::Value;
use serde_json::json;

#[test]
fn chat_and_agent_share_the_dsl_and_command_reference() {
    use scriptsaber_views::AiAction;
    let mut app = App::new().unwrap();
    workspace_hit(&mut app, UiAction::Page(Page::Ai));
    workspace_hit(&mut app, UiAction::Ai(AiAction::CopyGuide));
    let chat = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    let chat = std::str::from_utf8(&chat).unwrap();
    assert!(chat.contains("one scriptsaber-ai fenced command block"));
    assert!(!chat.contains(session(&app).current()));

    let agent = reply(&mut app, "ai-guide", "");
    let guide = agent["result"]["guide"].as_str().unwrap();
    assert!(guide.contains(r#""ScriptSaber.exe" live ai write --stdin"#));
    assert!(guide.contains(r#""ScriptSaber.exe" live ai write --file <path>"#));
    assert!(guide.contains("capture [options] --out <path.png>"));
    let fields = guide
        .split_once("Fields: ")
        .unwrap()
        .1
        .split_once('.')
        .unwrap()
        .0;
    let explicit = reply(&mut app, &format!("ai get --fields {fields}"), "");
    let mut expected = explicit["result"].clone();
    let all = expected.as_object_mut().unwrap();
    assert_eq!(all.len(), fields.split(',').count());
    assert!(all.remove("steps").unwrap().is_array());
    assert_eq!(reply(&mut app, "ai get", "")["result"], expected);
    assert_eq!(reply(&mut app, "ai get --fields missing", "")["ok"], false);
    for hint in [
        ".rotate(x = -θ)` tilts `+Z` toward `+Y`",
        ".rotate(y = +θ)` tilts `+Z` toward `+X`",
        "A positive angle bends the `+Z` tip toward `+X` with the default `axis = x`, or toward `+Y` with `axis = y`",
        "saber Z axis at `x = y = 0`",
        "capture focus grip.ring zoom 0.8",
        "--fields 'file,dirty,diagnostics'",
    ] {
        assert!(guide.contains(hint), "{hint}");
    }
    assert_eq!(
        chat.split_once("\nAI commands").unwrap().1,
        guide.split_once("\nAI commands").unwrap().1,
    );
    assert!(guide.ends_with(include_str!("../../../studio/src/ai/dsl-reference.txt")));
}

#[test]
fn ai_write_preserves_exact_source_and_is_one_undoable_edit_with_live_diagnostics() {
    let mut app = App::new().unwrap();
    workspace_hit(&mut app, UiAction::Page(Page::Ai));
    let original = session(&app).current().to_owned();
    let tick = "\x60".repeat(3);
    let original_state = chat_result(
        &mut app,
        &format!("Run this first.\n{tick}scriptsaber-ai\nget\n{tick}\nThen send the result."),
    );
    assert_eq!(original_state["source"], original);
    assert_eq!(original_state["dirty"], false);
    assert_eq!(original_state["diagnostics"], json!([]));
    assert!(
        original_state["file"]
            .as_str()
            .unwrap()
            .ends_with(".scriptsaber")
    );
    assert!(original_state.get("steps").is_none());
    let step_state = chat_result(&mut app, "get --fields steps");
    assert_eq!(step_state.as_object().unwrap().len(), 1);
    assert_eq!(
        step_state["steps"].as_array().unwrap().len(),
        original_state["stepCount"]
    );
    assert_eq!(step_state["steps"][0]["index"], 1);
    assert!(step_state["steps"][0]["line"].is_number());
    assert!(step_state["steps"][0]["kind"].is_string());
    assert!(step_state["steps"][0]["name"].is_string());

    let source = format!("\u{feff}// 日本語\r\n{}", SECTION.replace('\n', "\r\n"));
    let result = chat_result(
        &mut app,
        &format!(
            "Use the following:\r\n{tick}ai\r\nwrite\r\n{tick}scriptsaber\r\n{source}{tick}\r\n{tick}\r\nDone."
        ),
    );
    assert_eq!(result["ok"], true);
    assert_eq!(result["diagnostics"], json!([]), "{result}");
    assert_eq!(result["stop"], result["steps"]);
    assert_eq!(session(&app).current(), source);
    assert_eq!(app.page, Page::Ai);
    assert_eq!(app.preview_scene().studio, 1);
    assert_eq!(app.preview_scene().mesh_count, 2);

    let (line, column) = (4, 25);
    let offset = session(&app).byte_at(line, column).unwrap();
    let expected = scriptsaber_analysis::analyze(&source).complete(offset);
    assert!(expected.signature.is_some());
    let result = chat_result(
        &mut app,
        &format!("{tick}\ncomplete {line} {column}\n{tick}"),
    );
    assert_eq!(
        result["signature"]["operation"],
        expected.signature.unwrap().operation
    );
    assert_eq!(
        result["candidates"].as_array().unwrap().len(),
        expected.candidates.len()
    );
    let result = chat_result(
        &mut app,
        "Please run the command below.\ncomplete 2 7\nPaste the output back.",
    );
    assert!(result["candidates"].is_array(), "{result}");

    let invalid = chat_result(&mut app, "write\nblade {\n");
    assert_eq!(invalid["overwroteUnsavedDraft"], true);
    assert!(!invalid["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(
        app.studio.as_ref().unwrap().diagnostics_for_test().len(),
        invalid["diagnostics"].as_array().unwrap().len()
    );
    assert_eq!(chat_result(&mut app, "get")["source"], "blade {\n");

    open_source(&mut app);
    hit(&mut app, StudioAction::Undo);
    assert_eq!(session(&app).current(), source);
    hit(&mut app, StudioAction::Undo);
    assert_eq!(session(&app).current(), original);
    hit(&mut app, StudioAction::Redo);
    assert_eq!(session(&app).current(), source);
}

#[test]
fn ai_draft_save_and_bounds_use_the_workspace_source() {
    const SOURCE: &str = "blade { let body = box(20mm, 40mm, 1m).move(z = 500mm) }\n\
        grip { let body = box(40mm, 60mm, 150mm).move(z = -75mm) }\ntrail {}";
    let mut app = App::new().unwrap();
    let origin = app.settings.selected.clone();
    assert_eq!(
        reply(&mut app, "ai write", SOURCE)["result"]["diagnostics"],
        json!([])
    );
    reply(&mut app, "ai step 0", "");
    let all = reply(&mut app, "ai bounds", "");
    assert_eq!(all["result"]["minMm"], json!([-20.0, -30.0, -150.0]));
    assert_eq!(all["result"]["maxMm"], json!([20.0, 30.0, 1000.0]));
    assert_eq!(all["result"]["sizeMm"], json!([40.0, 60.0, 1150.0]));
    let grip = reply(&mut app, "ai bounds grip", "");
    assert_eq!(grip["result"]["minMm"][2], -150.0);
    let named = reply(&mut app, "ai bounds grip.body", "");
    assert_eq!(grip, named);
    assert_eq!(named["result"]["parts"][0]["name"], "grip.body");
    assert_eq!(
        reply(&mut app, "ai bounds blade", "")["result"]["maxMm"][2],
        1000.0
    );
    assert_eq!(reply(&mut app, "ai bounds blade.missing", "")["ok"], false);
    assert_eq!(
        reply(&mut app, "ai diagnostics", "")["result"]
            .as_object()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        reply(&mut app, "ai get --fields source,diagnostics", "")["result"],
        json!({"source":SOURCE,"diagnostics":[]})
    );
    assert_eq!(
        reply(&mut app, "ai get --fields source,bogus", "")["ok"],
        false
    );

    for name in [
        "../slash",
        "CON",
        "LPT²",
        "CONOUT$",
        "double..dot",
        "a\u{7}b",
    ] {
        assert_eq!(
            reply(&mut app, &format!("ai new {name}"), "")["ok"],
            false,
            "{name}"
        );
    }
    assert_eq!(
        reply(&mut app, "ai new Moon Flower", "")["result"],
        json!({"file":"Moon Flower.scriptsaber","created":true})
    );
    assert_eq!(app.drafts[&origin].source_for_test(), SOURCE);
    assert_eq!(
        reply(&mut app, "ai bounds", "")["result"]["maxMm"][2],
        1000.0
    );
    assert_eq!(
        reply(&mut app, "ai new Other.scriptsaber", "")["result"]["replacedUnsavedNew"],
        true
    );
    assert_eq!(reply(&mut app, "ai save ../bad", "")["ok"], false);
    assert_eq!(
        reply(&mut app, "ai save Renamed", "")["result"],
        json!({"file":"Renamed.scriptsaber","saved":true})
    );
    assert_eq!(
        app.studio.as_ref().unwrap().filename(),
        "Renamed.scriptsaber"
    );
    let saved = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["id"], "Renamed.scriptsaber");
    assert_eq!(app.settings.selected, "Renamed.scriptsaber");
    app.select_source(&origin).unwrap();
    assert_eq!(
        reply(&mut app, "ai get --fields source", "")["result"]["source"],
        SOURCE
    );
}

#[test]
fn chat_save_reserves_its_reply_until_the_host_finishes() {
    use super::studio_support::paste_ai;
    for held in [126, 127] {
        let mut app = App::new().unwrap();
        workspace_hit(&mut app, UiAction::Page(Page::Ai));
        for _ in 0..held {
            app.actions
                .request(ActionKind::ReadClipboard, Vec::new())
                .unwrap();
            app.take_action();
        }
        paste_ai(&mut app, "save Limit");
        assert!(app.actions.reserve(1).is_err());
        if held == 126 {
            complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
            assert!(app.actions.reserve(1).is_err());
            complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
        }
        let bytes = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
        let reply: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(reply["saved"] == true, held == 126);
        assert_eq!(reply["error"].is_string(), held == 127);
        assert!(app.next_action().is_none());
    }
}

#[test]
fn chat_save_reports_only_the_completed_request_and_allows_retry() {
    use super::studio_support::paste_ai;
    let mut app = App::new().unwrap();
    workspace_hit(&mut app, UiAction::Page(Page::Ai));
    for result in [IoResult::Failed, IoResult::Canceled, IoResult::Success] {
        paste_ai(&mut app, "save Chat");
        assert_eq!(app.actions.len(), 1, "no success copy while saving");
        assert!(!app.ai.has_result());
        let save = complete(&mut app, ActionKind::SaveSource, result, b"denied");
        assert_eq!(
            serde_json::from_slice::<Value>(&save).unwrap()["id"],
            "Chat.scriptsaber"
        );
        if result == IoResult::Success {
            complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
        }
        let copy = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
        let reply: Value = serde_json::from_slice(&copy).unwrap();
        if result == IoResult::Success {
            assert_eq!(reply, json!({"file":"Chat.scriptsaber","saved":true}));
            assert_eq!(app.settings.selected, "Chat.scriptsaber");
        } else {
            assert_eq!(reply, json!({"error":"denied"}));
            assert_ne!(app.settings.selected, "Chat.scriptsaber");
        }
        assert!(app.next_action().is_none());
    }
}

#[test]
fn studio_save_matches_exact_web_keys_and_preserves_desktop_collision_checks() {
    for host in [HostKind::Web, HostKind::Desktop] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        app.sync_catalog(br#"[{"id":"Blue.scriptsaber","name":"Blue"}]"#)
            .unwrap();
        assert_eq!(reply(&mut app, "ai new blue", "")["ok"], true);
        assert_eq!(reply(&mut app, "ai save Blue", "")["ok"], false);
        assert_eq!(reply(&mut app, "ai save", "")["ok"], host == HostKind::Web);
        if host == HostKind::Web {
            let bytes = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
            let created: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(created["id"], "blue.scriptsaber");
            assert_eq!(created["intent"], "create");
            complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
            assert_eq!(reply(&mut app, "ai write", SECTION)["ok"], true);
            assert_eq!(reply(&mut app, "ai save", "")["ok"], true);
            let bytes = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
            let updated: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(updated["id"], "blue.scriptsaber");
            assert_eq!(updated["intent"], "update");
            assert_eq!(reply(&mut app, "ai save BLUE", "")["ok"], true);
            let bytes = complete(
                &mut app,
                ActionKind::SaveSource,
                IoResult::Failed,
                b"collision",
            );
            let copy: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(copy["intent"], "create");
            assert_eq!(copy["id"], "BLUE.scriptsaber");
            assert_eq!(app.studio.as_ref().unwrap().origin(), "blue.scriptsaber");
            assert_eq!(app.settings.selected, "blue.scriptsaber");
            assert_eq!(session(&app).current(), SECTION);
        }
    }
}

#[test]
fn agent_prompt_uses_host_hints_and_activity_keeps_the_twenty_latest_commands() {
    use scriptsaber_views::AiAction;

    let mut app = App::new().unwrap();
    workspace_hit(&mut app, UiAction::Page(Page::Ai));
    workspace_hit(&mut app, UiAction::Ai(AiAction::Agent));
    workspace_hit(&mut app, UiAction::Ai(AiAction::Request));
    input(&mut app, [Input::Text("刃の色を変更".into())]);
    let hints = r#"{"exe":"C:\\Program Files\\ScriptSaber.exe","pipe":"editing-test"}"#;
    assert_eq!(reply(&mut app, "ai-host", hints)["ok"], true);
    workspace_hit(&mut app, UiAction::Ai(AiAction::CopyPrompt));
    let prompt = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    let prompt = std::str::from_utf8(&prompt).unwrap();
    assert_eq!(prompt.lines().count(), 6);
    assert!(prompt.contains(r#""C:\Program Files\ScriptSaber.exe" ai-guide --pipe editing-test"#));
    assert!(prompt.contains("live --pipe editing-test ai <command>"));
    let guide = reply(&mut app, "ai-guide", "");
    let guide = guide["result"]["guide"].as_str().unwrap();
    assert!(guide.contains("live --pipe editing-test ai write --stdin"));
    assert!(!guide.contains(" live ai "));
    assert!(prompt.contains("diagnostics is empty"));
    assert!(prompt.contains("visually inspect PNGs"));
    assert!(prompt.ends_with("Request: 刃の色を変更"));
    assert!(!prompt.contains(".scriptsaber"));
    let prompt_area = app.layout(Pane::Main).slot(SlotId::AiPrompt);
    assert!(crate::tests::support::pane_has_glyph(
        &mut app,
        Pane::Main,
        prompt_area,
        'P',
        FONT_SIZE
    ));

    assert_eq!(
        reply(&mut app, "ai write", SECTION)["result"]["diagnostics"],
        json!([])
    );
    for number in 0..20 {
        assert_eq!(
            reply(&mut app, &format!("ai combo {number}"), "")["ok"],
            true
        );
    }
    let image = reply(&mut app, "ai capture step 1", "");
    assert_eq!(image["result"]["displayMode"], "section");
    assert_eq!(
        image["result"]["capturePreviewRect"],
        json!(app.layout(Pane::Main).slot(SlotId::Preview).0)
    );
    assert!(app.next_action().is_none());
    assert_eq!(app.ai.activity_for_test().len(), 20);
    assert_eq!(
        app.ai.activity_for_test().front().unwrap(),
        "#3 combo -> ok"
    );
    assert_eq!(
        app.ai.activity_for_test().back().unwrap(),
        "#22 capture -> preview"
    );
}
