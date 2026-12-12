use super::super::*;
use scriptsaber_authoring::Session;
use scriptsaber_ui::painter::Rect;
use scriptsaber_views::StudioAction;
use scriptsaber_views::{Page as WorkspacePage, UiAction as WorkspaceAction};
use serde_json::Value;

pub(super) const SECTION: &str = r#"blade {
    let fixed = 0mm
    let shape = path2(fixed, 0mm).lineTo(10mm, 0mm).lineTo(0mm, 10mm).close()
    let body = shape.extrude(700mm)
}
grip {}
trail {}
"#;

pub(super) fn source_layout(app: &App) -> Layout {
    assert_eq!(app.page, Page::Source);
    app.layout(Pane::Main)
}

pub(super) fn workspace_hit(app: &mut App, which: WorkspaceAction) {
    let rect = crate::tests::support::viewer_control(app, which);
    click(app, rect);
}

pub(super) fn open_source(app: &mut App) {
    workspace_hit(app, WorkspaceAction::Page(WorkspacePage::Source));
}

pub(super) fn hit(app: &mut App, which: StudioAction) {
    let layout = source_layout(app);
    let rect = layout.action_rect(UiAction::Studio(which)).unwrap();
    click(app, rect);
}

pub(super) fn click(app: &mut App, rect: Rect) {
    let point = [
        (rect.left() + rect.right()) / (2.0 * app.views[Pane::Main as usize].width),
        (rect.top() + rect.bottom()) / (2.0 * app.views[Pane::Main as usize].height),
    ];
    input(app, [Input::Press(point), Input::Release(point)]);
}

pub(super) fn session(app: &App) -> &Session {
    app.studio.as_ref().unwrap().session_for_test()
}

pub(super) fn right_pose(app: &App) -> (f64, f32) {
    let scene = session(app).render_scene();
    let pose = scene.hands[1].pose;
    (pose.rotation_deg[0], pose.speed_mps)
}

pub(super) fn input<const N: usize>(app: &mut App, inputs: [Input; N]) {
    for event in inputs {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.step(0.0).unwrap();
}

pub(super) fn complete(
    app: &mut App,
    expect: ActionKind,
    result: IoResult,
    bytes: &[u8],
) -> Vec<u8> {
    let action = app.next_action().unwrap();
    assert_eq!(action.kind, expect);
    let (id, payload) = (action.id, action.payload.clone());
    app.take_action();
    app.complete_io(id, result, bytes).unwrap();
    app.step(0.0).unwrap();
    payload
}

pub(super) fn reply(app: &mut App, command: &str, source: &str) -> Value {
    let mut value = Value::Null;
    app.studio_command(command, source, |reply| {
        value = reply;
        true
    });
    value
}

pub(super) fn paste_ai(app: &mut App, text: &str) {
    use scriptsaber_views::AiAction;
    workspace_hit(app, UiAction::Ai(AiAction::PasteRun));
    complete(
        app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        text.as_bytes(),
    );
}

pub(super) fn chat_result(app: &mut App, command: &str) -> Value {
    paste_ai(app, command);
    let copied = complete(app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    serde_json::from_slice(&copied).unwrap()
}
