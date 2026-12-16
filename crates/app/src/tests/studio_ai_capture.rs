use super::super::*;
use super::studio_support::{
    chat_result, complete, hit, open_source, paste_ai, reply, session, workspace_hit,
};
use scriptsaber_ui::editor::FONT_SIZE;
use scriptsaber_ui::painter::Rect;
use scriptsaber_views::DisplayMode;
use scriptsaber_views::StudioAction;
use serde_json::Value;
use serde_json::json;

#[test]
fn ai_play_remembers_tempo_for_both_stop_paths_but_capture_does_not() {
    for ui_stop in [false, true] {
        let mut app = App::new().unwrap();
        reply(&mut app, "ai swing play 120", "");
        let saved = complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
        if ui_stop {
            workspace_hit(&mut app, UiAction::SwingPlayback);
        } else {
            reply(&mut app, "ai swing stop", "");
        }
        assert_eq!(app.swing, Swing::Stopped);
        assert_eq!(app.settings.swing_bpm, 120.0);
        assert!(app.next_action().is_none());
        let mut restored = App::new().unwrap();
        restored.load_state(&saved).unwrap();
        reply(&mut restored, "ai swing play", "");
        assert_eq!(restored.swing.bpm(), Some(120.0));
        reply(&mut restored, "ai capture swing 60 0.25", "");
        assert_eq!(restored.swing.bpm(), Some(60.0));
        workspace_hit(&mut restored, UiAction::SwingPlayback);
        assert_eq!(restored.settings.swing_bpm, 120.0);
        assert!(restored.next_action().is_none());
    }
}

#[test]
fn ai_capture_sizes_are_optional_and_restore_the_normal_layout() {
    use scriptsaber_views::AiAction;

    let mut app = App::new().unwrap();
    let viewport = crate::Viewport {
        width: 880.0,
        height: 640.0,
        dpi_scale: 1.5,
    };
    app.set_viewport(Pane::Main, viewport).unwrap();
    workspace_hit(&mut app, UiAction::Page(Page::Ai));
    let regular = app.layout(Pane::Main).slot(SlotId::SourcePreviewContent);

    for (command, size) in [
        ("ai capture size 1024", [1024, 1024]),
        ("ai capture size 1280x720", [1280, 720]),
        ("ai capture size 256X2048", [256, 2048]),
    ] {
        let result = reply(&mut app, command, "");
        assert_eq!(result["result"]["captureSize"], json!(size), "{result}");
        assert_eq!(result["result"]["isolated"], false);
        assert!(app.capture_surface.is_none());
    }
    let default_size = reply(&mut app, "ai capture", "");
    assert!(default_size["result"].get("captureSize").is_none());
    workspace_hit(&mut app, UiAction::TogglePreviewChecker);
    let checker = reply(&mut app, "ai capture", "");
    assert_eq!(
        checker["result"]["capturePreviewRect"],
        default_size["result"]["capturePreviewRect"]
    );
    let layout = app.layout(Pane::Main);
    let crop = layout.slot(SlotId::Preview);
    let toggle = layout.action_rect(UiAction::TogglePreviewChecker).unwrap();
    assert_eq!(checker["result"]["capturePreviewRect"], json!(crop.0));
    assert!(!crop.intersect(toggle).has_area());
    assert_eq!(app.preview_scene().grid_count, 0);
    assert!(app.projected_grid.is_none());
    for invalid in [
        "128",
        "2049",
        "256x",
        "256x255",
        "1280×720",
        "1024.0",
        "256x512x768",
    ] {
        let failed = reply(&mut app, &format!("ai capture size {invalid}"), "");
        assert!(
            failed["error"].as_str().unwrap().contains("256..=2048"),
            "{failed}"
        );
    }

    paste_ai(&mut app, "capture size 1280x720");
    let payload = app.next_action().unwrap();
    assert_eq!(payload.kind, ActionKind::CapturePreview);
    assert_eq!(
        serde_json::from_slice::<Value>(&payload.payload).unwrap()["size"],
        json!([1280, 720])
    );
    assert_eq!(reply(&mut app, "ai-capture-begin", "1280x720")["ok"], true);
    app.step(0.0).unwrap();
    let frame = Rect::new(0.0, 0.0, 1280.0, 720.0);
    assert_eq!(app.layout(Pane::Main).viewport, frame);
    assert_eq!(app.preview_scene().clip_rect, frame.0);
    assert_eq!(app.preview_scene().grid_count, 0);
    let mesh = app.ui_mesh(Pane::Main).unwrap();
    for (color, pos) in [(0x383838, [1280.0, 720.0]), (0x484848, [24.0, 0.0])] {
        assert!(mesh.vertices.iter().any(|vertex| {
            vertex.color == scriptsaber_ui::painter::rgba(color) && vertex.pos == pos
        }));
    }
    assert!(
        app.layout(Pane::Main)
            .action_rect(UiAction::TogglePreviewChecker)
            .is_none()
    );
    assert!(!app.layout(Pane::Main).slot(SlotId::AiCommand).has_area());

    assert_eq!(reply(&mut app, "ai-capture-done", "")["ok"], true);
    app.step(0.0).unwrap();
    assert_eq!(app.preview_scene().clip_rect, regular.0);
    assert_eq!(app.views[Pane::Main as usize], viewport);
    let payload = complete(
        &mut app,
        ActionKind::CapturePreview,
        IoResult::Success,
        br#"{"width":1280,"height":720}"#,
    );
    workspace_hit(&mut app, UiAction::Ai(AiAction::CopyResult));
    assert_eq!(
        complete(&mut app, ActionKind::CapturePreview, IoResult::Success, b""),
        payload
    );
}

#[test]
fn ai_capture_focuses_z_slabs_and_can_isolate_the_selected_mesh() {
    let source = "let paint = material().color(#112233)
        blade { let body = box(20mm, 20mm, 1m).move(z = 500mm) }
        grip {
            let cap = box(40mm, 40mm, 20mm).move(z = -20mm)
            let foo = box(20mm, 20mm, 300mm).move(z = -200mm).material(paint)
        } trail {}";
    let mut app = App::new().unwrap();
    assert_eq!(
        reply(&mut app, "ai write", source)["result"]["diagnostics"],
        json!([])
    );
    let geom = reply(&mut app, "ai capture step grip.foo", "");
    assert_eq!(geom["result"]["displayMode"], "preview", "{geom}");
    assert_eq!(
        session(&app).selected_operation().unwrap().operation,
        "move"
    );
    let material = reply(&mut app, "ai capture step grip.foo mode material", "");
    assert_eq!(material["result"]["displayMode"], "material", "{material}");

    for z in ["z=-200mm", "z=-250mm..-150mm", "z=-25cm..-0.15m"] {
        let captured = reply(&mut app, &format!("ai capture focus {z}"), "");
        assert_eq!(captured["result"]["focus"], z, "{captured}");
        let scene = app.preview_scene();
        assert!((scene.fit_center_m[2] + 0.2).abs() < 1e-6);
        assert_eq!(scene.mesh_count, 3);
    }
    assert_eq!(reply(&mut app, "ai capture focus z=0", "")["ok"], true);
    for (command, message) in [
        ("focus z=-2m", "No live mesh geometry intersects"),
        ("focus z=-150mm..-250mm", "min <= max"),
        ("focus z=15deg", "finite length"),
        ("focus all isolate", "specific focus or step"),
        ("focus grip.foo mode material isolate", "requires 3D"),
    ] {
        let failed = reply(&mut app, &format!("ai capture {command}"), "");
        assert!(
            failed["error"].as_str().unwrap().contains(message),
            "{failed}"
        );
    }
    for command in [
        "focus grip.foo",
        "focus z=-200mm",
        "step grip.foo",
        "step last focus all",
    ] {
        let isolated = reply(&mut app, &format!("ai capture {command} isolate"), "");
        assert_eq!(isolated["result"]["isolated"], true, "{isolated}");
        assert_eq!(app.preview_scene().mesh_count, 1);
        assert_eq!(app.preview_mesh(0).unwrap().name, "grip.foo");
        assert_eq!(app.preview_scene().trail_count, 0);
    }
}

#[test]
fn ai_capture_selects_the_requested_mode_and_only_highlights_on_request() {
    const MATERIAL: &str = "let paint = material().color(#112233)\n\
        blade { let body = box(40mm, 20mm, 1m).move(z = 500mm).material(paint) }\ngrip {}\ntrail {}";
    let mut app = App::new().unwrap();
    let write = reply(&mut app, "ai write", MATERIAL);
    assert_eq!(write["result"]["diagnostics"], json!([]), "{write}");
    assert_eq!(write["result"]["displayMode"], "preview");
    assert_eq!(
        reply(&mut app, "ai step blade.body", "")["result"]["operation"]["name"],
        "material"
    );
    let missing = reply(&mut app, "ai step blade.Body", "");
    assert!(missing["error"].as_str().unwrap().contains("blade.body"));
    let geometry = reply(&mut app, "ai capture step blade.body", "");
    assert_eq!(geometry["result"]["displayMode"], "preview", "{geometry}");
    assert_eq!(
        session(&app).selected_operation().unwrap().operation,
        "move"
    );
    assert_eq!(
        reply(&mut app, "ai capture mode material", "")["result"]["displayMode"],
        "material"
    );
    let focused = reply(&mut app, "ai capture focus blade step last", "");
    assert_eq!(focused["result"]["displayMode"], "preview", "{focused}");
    for mode in ["texture", "section"] {
        let failed = reply(&mut app, &format!("ai capture mode {mode}"), "");
        assert!(failed["error"].as_str().unwrap().contains(mode), "{failed}");
    }
    reply(&mut app, "ai swing play 120 advance 0.125", "");
    let default = reply(&mut app, "ai capture", "");
    let result = &default["result"];
    assert_eq!(result["stop"], result["steps"]);
    assert_eq!(result["displayMode"], "preview");
    assert_eq!(result["swing"], Value::Null);
    assert_eq!(result["previewTime"], 0.125);
    assert_eq!(result["highlight"], false);
    assert_eq!(app.preview_scene().speed_mps, 0.0);
    let right = app.preview_mesh(1).unwrap();
    assert_eq!(
        right.info.color,
        scriptsaber_preview::rgb([0x11, 0x22, 0x33])
    );
    let upright = right.vertices[0].position;
    let highlighted = reply(&mut app, "ai capture mode 3d step blade.body highlight", "");
    assert_eq!(highlighted["result"]["highlight"], true);
    assert_ne!(
        app.preview_mesh(1).unwrap().info.color,
        scriptsaber_preview::rgb([0x11, 0x22, 0x33])
    );
    assert_eq!(app.preview_mesh(1).unwrap().vertices[0].position, upright);

    open_source(&mut app);
    hit(&mut app, StudioAction::StepBack);
    assert!(app.studio.as_ref().unwrap().highlight_for_test());
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode_for_test(),
        DisplayMode::Preview
    );
    assert_ne!(
        app.preview_mesh(1).unwrap().info.color,
        scriptsaber_preview::rgb(scriptsaber_preview::VIEWER_PLAYER_COLORS[1])
    );
}

#[test]
fn ai_trials_step_rotate_and_capture_the_live_preview() {
    use scriptsaber_views::AiAction;
    const TRIAL: &str = r#"blade {
        let part = box(10mm, 20mm, 800mm).move(z = 400mm).onFrame {
            self.color(if events.combo >= 42 { #00FF00 } else {
                if events.noteCut.elapsed < 100ms { #FF0000 } else { #112233 }
            })
        }
    }
    grip {}
    trail {}
    "#;

    let mut app = App::new().unwrap();
    workspace_hit(&mut app, UiAction::Page(Page::Ai));
    assert_eq!(
        chat_result(&mut app, &format!("write\n{TRIAL}"))["diagnostics"],
        json!([])
    );
    let position_before = app.preview_mesh(1).unwrap().vertices[0].position;
    assert_eq!(chat_result(&mut app, "rotate -45")["angleDeg"], -45.0);
    assert_ne!(
        app.preview_mesh(1).unwrap().vertices[0].position,
        position_before
    );
    assert_eq!(chat_result(&mut app, "event note-cut")["hand"], "right");
    assert_eq!(
        app.preview_mesh(1).unwrap().info.color,
        scriptsaber_preview::rgb([255, 0, 0])
    );
    paste_ai(&mut app, "swing play 120 advance 0.125");
    let saved = complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    assert_eq!(
        serde_json::from_slice::<Value>(&saved).unwrap()["swing_bpm"],
        120.0
    );
    let swing: Value = serde_json::from_slice(&complete(
        &mut app,
        ActionKind::WriteClipboard,
        IoResult::Success,
        &[],
    ))
    .unwrap();
    assert_eq!(swing["swing"], json!({"bpm":120.0,"phase":0.5}));
    assert_eq!(swing["previewTime"], 0.125);
    assert_eq!(
        app.preview_mesh(1).unwrap().info.color,
        scriptsaber_preview::rgb([17, 34, 51])
    );
    assert_eq!(chat_result(&mut app, "combo 42")["combo"], 42);
    assert_eq!(
        app.preview_mesh(1).unwrap().info.color,
        scriptsaber_preview::rgb([0, 255, 0])
    );
    assert_eq!(
        chat_result(&mut app, "event full-combo")["event"],
        "fullCombo"
    );
    assert_eq!(
        chat_result(&mut app, "event wrong-hand left")["hand"],
        "left"
    );
    assert_eq!(
        chat_result(&mut app, "swing stop advance 0.125"),
        json!({"swing":null,"previewTime":0.25})
    );

    let source = include_str!("../../../lang/tests/fixtures/etched-saber.scriptsaber");
    assert_eq!(
        chat_result(&mut app, &format!("write\n{source}"))["diagnostics"],
        json!([])
    );
    let steps = chat_result(&mut app, "get fields steps")["steps"]
        .as_array()
        .unwrap()
        .clone();
    let step = |name| {
        steps.iter().find(|step| step["name"] == name).unwrap()["index"]
            .as_u64()
            .unwrap()
    };
    for (name, mode) in [
        ("noise", "texture"),
        ("normalMap", "material"),
        ("path2", "section"),
    ] {
        let result = chat_result(&mut app, &format!("step {}", step(name)));
        assert_eq!(result["displayMode"], mode);
        assert_eq!(result["operation"]["name"], name);
    }
    let before = session(&app).selected_step();
    for invalid in [
        "rotate NaN",
        "swing play -30",
        "swing stop advance -1",
        "combo 4294967296",
        "event full-combo right",
        "capture angle 40 step 999999",
        "capture angle 0 angle 1",
        "get\nget",
    ] {
        let error = chat_result(&mut app, invalid);
        assert!(error["error"].is_string(), "{invalid}: {error}");
    }
    assert_eq!(session(&app).selected_step(), before);
    assert_eq!(chat_result(&mut app, "get")["angleDeg"], -45.0);

    paste_ai(&mut app, "capture angle 90 swing 60 0.25 step last");
    let layout = app.layout(Pane::Main);
    assert_eq!(
        app.preview_scene().clip_rect,
        layout.slot(SlotId::SourcePreviewContent).0
    );
    let rect = layout.slot(SlotId::Preview).0;
    assert_eq!(app.preview_scene().studio, 1);
    assert_eq!(session(&app).selected_step().0, steps.len());
    app.step(1.0).unwrap();
    assert_eq!(session(&app).preview_time_s(), 0.5);
    let payload = complete(
        &mut app,
        ActionKind::CapturePreview,
        IoResult::Success,
        br#"{"width":431,"height":317}"#,
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&payload).unwrap(),
        json!({"rect": rect})
    );
    let result = layout.slot(SlotId::AiResult);
    for digit in ['4', '3', '1', '7'] {
        assert!(crate::tests::support::pane_has_glyph(
            &mut app,
            Pane::Main,
            result,
            digit,
            FONT_SIZE
        ));
    }
    assert!(app.next_action().is_none());
    workspace_hit(&mut app, UiAction::Ai(AiAction::CopyResult));
    assert_eq!(
        complete(&mut app, ActionKind::CapturePreview, IoResult::Success, b""),
        payload
    );
    assert_eq!(session(&app).preview_time_s(), 0.5);

    paste_ai(&mut app, "capture");
    complete(
        &mut app,
        ActionKind::CapturePreview,
        IoResult::Failed,
        b"render failed",
    );
    assert_eq!(
        complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]),
        b"render failed"
    );
    workspace_hit(&mut app, UiAction::Ai(AiAction::CopyResult));
    assert_eq!(
        complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]),
        b"render failed"
    );
}
