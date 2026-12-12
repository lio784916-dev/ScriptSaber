use scriptsaber_abi::{HostKind, UI_SOLID};
use scriptsaber_model::{FrameEvent, FrameNotification};
use scriptsaber_ui::{
    Viewport,
    editor::{FONT_SIZE, TEXT_ROW},
    painter::{Rect, rgba},
};

use super::*;
use crate::{
    settings::Language,
    tests::{assert_resolved_ui, click_on_pane, pane_control, tip_bounds, vr_app},
    ui::views::{Page as WorkspacePage, UiAction as WorkspaceAction},
};

const SECTION: &str = r#"blade {
    let fixed = 0mm
    let shape = path2(fixed, 0mm).lineTo(10mm, 0mm).lineTo(0mm, 10mm).close()
    let body = shape.extrude(700mm)
}
grip {}
trail {}
"#;

#[test]
fn normal_texture_highlight_uses_the_full_rgb_range() {
    let deltas = [[-0.03125, 0.0, 0.125], [-0.125, 0.0625, 0.0]];
    let (gain, colors) = texture::highlight_normals(&deltas);
    assert_eq!(gain, 8.0);
    assert!(colors.eq([[96, 128, 255], [0, 191, 128]]));

    let deltas = [[0.0; 3]; 2];
    let (gain, colors) = texture::highlight_normals(&deltas);
    assert_eq!(gain, 0.0);
    assert!(colors.eq([[128; 3]; 2]));
}

fn source_layout(app: &App) -> Layout {
    assert_eq!(app.page, Page::Source);
    app.layout(Pane::Main)
}

fn workspace_hit(app: &mut App, which: WorkspaceAction) {
    let rect = crate::tests::viewer_control(app, which);
    click(app, rect);
}

fn file_menu(app: &mut App, action: UiAction) {
    workspace_hit(app, UiAction::FileMenu);
    workspace_hit(app, action);
}

fn open_source(app: &mut App) {
    workspace_hit(app, WorkspaceAction::Page(WorkspacePage::Source));
}

fn hit(app: &mut App, which: StudioAction) {
    let layout = source_layout(app);
    let rect = layout.action_rect(UiAction::Studio(which)).unwrap();
    click(app, rect);
}

fn click(app: &mut App, rect: Rect) {
    let point = [
        (rect.left() + rect.right()) / (2.0 * app.views[Pane::Main as usize].width),
        (rect.top() + rect.bottom()) / (2.0 * app.views[Pane::Main as usize].height),
    ];
    input(app, [Input::Press(point), Input::Release(point)]);
}

fn session(app: &App) -> &Session {
    &app.studio.as_ref().unwrap().session
}

fn right_pose(app: &App) -> (f64, f32) {
    let scene = session(app).render_scene();
    let pose = scene.hands[1].pose;
    (pose.rotation_deg[0], pose.speed_mps)
}

fn input<const N: usize>(app: &mut App, inputs: [Input; N]) {
    for event in inputs {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.step(0.0).unwrap();
}

fn complete(app: &mut App, expect: ActionKind, result: IoResult, bytes: &[u8]) -> Vec<u8> {
    let action = app.next_action().unwrap();
    assert_eq!(action.kind, expect);
    let (id, payload) = (action.id, action.payload.clone());
    app.take_action();
    app.complete_io(id, result, bytes).unwrap();
    app.step(0.0).unwrap();
    payload
}

#[test]
fn source_editor_and_filename_fit_at_supported_sizes() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
        let mesh_count = app
            .saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count;
        for (width, height) in [(960.0, 600.0), (1280.0, 720.0)] {
            app.set_viewport(
                Pane::Main,
                Viewport {
                    width,
                    height,
                    ..Viewport::default()
                },
            )
            .unwrap();
            for language in [Language::En, Language::Ja] {
                app.settings.language = language;
                open_source(&mut app);
                let layout = source_layout(&app);
                assert_resolved_ui(&app, &layout);
                assert!(layout.slot(SlotId::FileInput).width() >= 120.0);
                assert!(layout.slot(SlotId::CodeEditor).height() >= TEXT_ROW * 8.0);
                let controls = layout.slot(SlotId::SourcePreviewControls);
                assert!(controls.has_area());
                for action in [
                    StudioAction::StepStart,
                    StudioAction::StepBack,
                    StudioAction::StepNext,
                    StudioAction::StepEnd,
                ] {
                    let rect = layout.action_rect(UiAction::Studio(action)).unwrap();
                    assert_eq!(rect.intersect(controls), rect);
                }
                assert_eq!(
                    app.preview_scene().clip_rect,
                    layout.slot(SlotId::SourcePreviewContent).0
                );
                assert_eq!(app.preview_scene().mesh_count, mesh_count * 2);
                workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
            }
        }
    }
}

#[test]
fn vr_source_controls_fit_and_use_pane_local_input() {
    let mut app = vr_app();
    let tab = |app: &mut App, page| {
        let rect = pane_control(app, Pane::Right, WorkspaceAction::Page(page));
        click_on_pane(app, Pane::Right, rect)
    };
    let studio_layout = |app: &App, pane| app.layout(pane);
    let studio_click = |app: &mut App, pane, control| {
        let rect = app
            .layout(pane)
            .action_rect(UiAction::Studio(control))
            .unwrap();
        click_on_pane(app, pane, rect)
    };
    let right_input = |app: &mut App, events: Vec<Input>| {
        for event in events {
            app.push_input(Pane::Right, event).unwrap();
        }
        app.step(0.0).unwrap()
    };

    let full_preview = app.layout(Pane::Main).slot(SlotId::Preview);
    tab(&mut app, WorkspacePage::Source);
    assert!(app.layout(Pane::Main).slot(SlotId::Preview).height() < full_preview.height());
    let mut right = app.views[Pane::Right as usize];
    right.width += 8.0;
    app.set_viewport(Pane::Right, right).unwrap();
    assert_eq!(app.step(0.0).unwrap().flags, Pane::Right.flag());
    right.width -= 8.0;
    app.set_viewport(Pane::Right, right).unwrap();
    for language in [Language::En, Language::Ja] {
        app.settings.language = language;
        for pane in [Pane::Main, Pane::Right] {
            let layout = studio_layout(&app, pane);
            assert_resolved_ui(&app, &layout);
            let mut studio_controls = 0;
            for region in layout.hits() {
                let UiAction::Studio(action) = region.action else {
                    continue;
                };
                studio_controls += 1;
                assert_eq!(
                    matches!(
                        action,
                        StudioAction::StepStart
                            | StudioAction::StepBack
                            | StudioAction::StepNext
                            | StudioAction::StepEnd
                            | StudioAction::StepSource
                            | StudioAction::IsolateStep
                            | StudioAction::PreviewMode(_)
                    ),
                    pane == Pane::Main
                );
            }
            if pane == Pane::Main {
                assert_eq!(studio_controls, 7);
                assert_eq!(
                    app.preview_scene().clip_rect,
                    layout.slot(SlotId::SourcePreviewContent).0
                );
            } else {
                assert!(layout.slot(SlotId::FileInput).width() >= 120.0);
                assert!(layout.slot(SlotId::CodeEditor).height() >= 6.0 * TEXT_ROW);
            }
        }
    }

    let (_, steps, _) = session(&app).selected_step();
    for (control, expected) in [
        (StudioAction::StepStart, 0),
        (StudioAction::StepNext, 1),
        (StudioAction::StepBack, 0),
        (StudioAction::StepEnd, steps),
    ] {
        studio_click(&mut app, Pane::Main, control);
        assert_eq!(session(&app).selected_step().0, expected);
    }
    let before = app.preview_mesh(0).unwrap().vertices.clone();
    for event in [
        Input::Press([0.3, 0.5]),
        Input::Move([0.5, 0.5]),
        Input::Release([0.5, 0.5]),
    ] {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.step(0.0).unwrap();
    assert!(
        app.preview_mesh(0)
            .unwrap()
            .vertices
            .iter()
            .zip(before)
            .any(|(after, before)| after.position != before.position)
    );

    tab(&mut app, WorkspacePage::Adjustments);
    assert!(
        studio_layout(&app, Pane::Main)
            .hits()
            .iter()
            .all(|region| !matches!(region.action, UiAction::Studio(_)))
    );
    assert_eq!(app.layout(Pane::Main).slot(SlotId::Preview), full_preview);
    assert_eq!(app.preview_scene().studio, 0);
    tab(&mut app, WorkspacePage::Source);

    let original = session(&app).current().to_owned();
    let broken = "blade {\n    let shape = path2(0mm, 0mm).czzz\n}\ngrip {}\ntrail {}\n";
    right_input(
        &mut app,
        vec![
            Input::Key(Key::SelectAll),
            Input::Text(broken.into()),
            Input::FocusLost,
        ],
    );
    let layout = studio_layout(&app, Pane::Right);
    let studio = app.studio.as_ref().unwrap();
    assert!(!studio.source.diagnostics.is_empty());
    studio_click(&mut app, Pane::Right, StudioAction::Diagnostic(0));
    let caret = broken.find("czzz").unwrap();
    let studio = app.studio.as_ref().unwrap();
    let (index, row) = studio
        .source
        .display
        .rows
        .iter()
        .enumerate()
        .rfind(|(_, row)| row.start <= caret)
        .unwrap();
    let x = source::text_left(layout.slot(SlotId::CodeEditor))
        + app.atlas.measure(&broken[row.start..caret], FONT_SIZE);
    let y = layout.slot(SlotId::CodeEditor).top() + (index as f32 + 0.5) * TEXT_ROW
        - studio.source.scroll;
    let view = app.views[Pane::Right as usize];
    let pointer = [x / view.width, y / view.height];
    right_input(
        &mut app,
        vec![Input::Press(pointer), Input::Release(pointer)],
    );
    assert_eq!(session(&app).cursor_byte(), caret);
    let studio = app.studio.as_ref().unwrap();
    assert!(studio.source.completion.is_some());
    studio_click(&mut app, Pane::Right, StudioAction::Candidate(0));
    assert_ne!(session(&app).current(), broken);

    right_input(&mut app, vec![Input::Preedit("編集中".into())]);
    for event in [
        Input::FocusLost,
        Input::Key(Key::Escape),
        Input::Text("wrong pane".into()),
    ] {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.push_input(Pane::Left, Input::FocusLost).unwrap();
    assert!(app.step(0.0).unwrap().text_focused);
    assert_eq!(app.studio.as_ref().unwrap().source.composing, "編集中");
    let edited = format!("{SECTION}// 右ペインで編集\n");
    right_input(
        &mut app,
        vec![
            Input::Preedit(String::new()),
            Input::Key(Key::SelectAll),
            Input::Text(edited.clone()),
        ],
    );
    assert_eq!(session(&app).current(), edited);
    studio_click(&mut app, Pane::Main, StudioAction::StepEnd);
    studio_click(&mut app, Pane::Main, StudioAction::StepBack);
    let stop = session(&app).selected_step().0;
    assert_eq!(app.preview_scene().visible, 0);
    studio_click(
        &mut app,
        Pane::Main,
        StudioAction::PreviewMode(DisplayMode::Preview),
    );
    assert_eq!(app.preview_scene().visible, 1);
    studio_click(
        &mut app,
        Pane::Main,
        StudioAction::PreviewMode(DisplayMode::Section),
    );
    assert_eq!(app.preview_scene().visible, 0);
    assert_eq!(session(&app).selected_step().0, stop);
    studio_click(&mut app, Pane::Right, StudioAction::Revert);
    assert_eq!(session(&app).current(), original);
    assert!(!app.studio.as_ref().unwrap().dirty());

    studio_click(&mut app, Pane::Right, StudioAction::File);
    let filename = format!("vr-{}", app.studio.as_ref().unwrap().file.text);
    right_input(
        &mut app,
        vec![Input::Key(Key::Home), Input::Text("vr-".into())],
    );
    let editor = app.layout(Pane::Right).slot(SlotId::CodeEditor);
    click_on_pane(&mut app, Pane::Right, editor);
    right_input(
        &mut app,
        vec![Input::Key(Key::SelectAll), Input::Text(edited.clone())],
    );
    // A pointer event on Main between press and release must keep Right's Save capture.
    let layout = studio_layout(&app, Pane::Right);
    let save = layout
        .action_rect(UiAction::Studio(StudioAction::Save))
        .unwrap();
    let save = [
        (save.left() + save.right()) / (2.0 * view.width),
        (save.top() + save.bottom()) / (2.0 * view.height),
    ];
    app.push_input(Pane::Right, Input::Press(save)).unwrap();
    app.push_input(Pane::Main, Input::Move([0.5, 0.5])).unwrap();
    app.push_input(Pane::Right, Input::Release(save)).unwrap();
    app.step(0.0).unwrap();
    complete(
        &mut app,
        ActionKind::SaveSource,
        IoResult::Failed,
        b"Write failed",
    );
    assert_eq!(app.studio.as_ref().unwrap().status_text(), "Write failed");
    studio_click(&mut app, Pane::Right, StudioAction::Save);
    let saved = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["source"], edited);
    assert_eq!(saved["id"], filename);
    assert!(!app.studio.as_ref().unwrap().dirty());
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);

    let new = pane_control(&app, Pane::Right, WorkspaceAction::NewSource);
    click_on_pane(&mut app, Pane::Right, new);
    assert!(app.studio.as_ref().unwrap().standalone_name().is_some());
}

#[test]
fn material_mode_shows_the_selected_step_on_one_sphere() {
    use scriptsaber_geometry::build_sphere;

    fn command(app: &mut App, command: &str, source: &str) -> Value {
        let mut reply = Value::Null;
        app.studio_command(command, source, |value| {
            reply = value;
            true
        });
        assert_eq!(reply["ok"], true, "{reply}");
        app.step(0.0).unwrap();
        reply["result"].take()
    }

    let mut app = App::new().unwrap();
    let source = include_str!("../../../lang/tests/fixtures/etched-saber.scriptsaber");
    command(&mut app, "open", source);
    let step = session(&app)
        .steps()
        .entries()
        .find(|step| step["operation"] == "normalMap")
        .unwrap()["stop"]
        .as_u64()
        .unwrap();
    command(&mut app, &format!("step {step}"), "");
    assert_eq!(
        app.studio.as_ref().unwrap().status()["displayMode"],
        "material"
    );

    let first = session(&app).step_material().unwrap().clone();
    assert_eq!(&*first.name, "etchedSteel");
    assert_eq!(first.value.metallic, 0.2);
    assert_eq!(first.value.roughness, 0.4);
    assert_eq!(first.value.fresnel, 0.08);
    assert_eq!(first.value.emission, 1.0);
    assert!(!first.value.unlit);
    assert!(first.value.texture.is_some() && first.value.normal_map.is_some());
    let scene = app.preview_scene();
    assert_eq!(scene.mesh_count, 1);
    assert_eq!(scene.visible, 1);
    assert_eq!(scene.fit_center_m, [0.0; 3]);
    assert_eq!(scene.trail_count, 0);
    let mesh = app.preview_mesh(0).unwrap();
    let sphere = build_sphere(0.05);
    assert_eq!(mesh.indices, sphere.indices);
    for (index, vertex) in mesh.vertices.iter().enumerate() {
        assert_eq!(vertex.position, sphere.positions[index]);
        assert_eq!(vertex.normal, sphere.normals[index]);
        assert_eq!(vertex.uv, sphere.uvs[index]);
    }
    assert_eq!(
        mesh.material,
        crate::render_data::material_info(first.value)
    );
    assert!(app.preview_mesh(1).is_none());

    let clip = Rect(app.preview_scene().clip_rect);
    let view = app.views[Pane::Main as usize];
    let point = |fraction| {
        [
            (clip.left() + clip.width() * fraction) / view.width,
            (clip.top() + clip.height() * 0.5) / view.height,
        ]
    };
    let before = app.preview_mesh(0).unwrap().vertices[0];
    input(
        &mut app,
        [
            Input::Press(point(0.25)),
            Input::Move(point(0.5)),
            Input::Release(point(0.5)),
        ],
    );
    let after = app.preview_mesh(0).unwrap().vertices[0];
    assert_ne!(after.position, before.position);
    assert_eq!(after.uv, before.uv);
}

#[test]
fn geometry_steps_select_automatic_modes_and_enable_only_modes_with_data() {
    use DisplayMode::*;

    const SOURCE: &str = r#"
let noise = texture.noise(scale = 2mm, seed = 7)
let grain = noise.range(0.2, 0.8)
let stripes = texture.stripes(along = u, repeat = 4, colors = (#FFFFFF, #808080))
let paint = material().texture(stripes).normalMap(noise.toNormal(height = 1mm))
adjust { thickness = 1.1 }
blade {
    let boxPart = box(20mm, 20mm, 100mm)
        .scale(1.1).move(z = 50mm).rotate(z = 5deg)
        .bend(5deg).twist(5deg).flat()
        .radial(2).linear(2, x = 50mm).mirror(y)
        .material(paint).color(#123456).emission(2)
    let cylinderPart = cylinder(5mm, 20mm)
    let spherePart = sphere(5mm)
    let conePart = cone(5mm, 20mm)
    let tubePart = tube(5mm, 2mm, 20mm)
    let torusPart = torus(5mm, 2mm)
    let merged = merge(cylinderPart, spherePart)
    delete merged
    let profile = path2(5mm, 0mm).lineTo(8mm, 20mm)
    let turned = profile.lathe(segments = 8)
    let outline = path2(0mm, 0mm).lineTo(20mm, 0mm)
        .cubicTo(control1 = (20mm, 5mm), control2 = (5mm, 20mm), end = (0mm, 20mm))
        .close()
    let extrusion = outline.extrude(100mm, segments = 2)
    let tapered = outline.extrude(100mm, endScale = 0.5)
}
grip {}
trail {
    let standard = stock
    let ribbon = plane(bottom = 0mm, top = 100mm)
    let tip = line(z = 100mm, width = 2mm)
    delete tip
}
"#;
    let mut app = App::new().unwrap();
    assert_eq!(reply(&mut app, "open", SOURCE)["result"]["diagnostics"], 0);
    let expectations = [
        ("noise", Texture, Some(Texture)),
        ("range", Texture, Some(Texture)),
        ("stripes", Texture, Some(Texture)),
        ("material", Material, Some(Material)),
        ("texture", Material, Some(Material)),
        ("toNormal", Texture, Some(Texture)),
        ("normalMap", Material, Some(Material)),
        ("box", Preview, None),
        ("scale", Preview, None),
        ("move", Preview, None),
        ("rotate", Preview, None),
        ("bend", Preview, None),
        ("twist", Preview, None),
        ("flat", Preview, None),
        ("radial", Preview, None),
        ("linear", Preview, None),
        ("mirror", Preview, None),
        ("material", Preview, Some(Material)),
        ("color", Preview, Some(Material)),
        ("emission", Preview, Some(Material)),
        ("cylinder", Preview, None),
        ("sphere", Preview, None),
        ("cone", Preview, None),
        ("tube", Preview, None),
        ("torus", Preview, None),
        ("merge", Preview, None),
        ("delete", Preview, None),
        ("path2", Section, Some(Section)),
        ("lineTo", Section, Some(Section)),
        ("lathe", Preview, Some(Section)),
        ("path2", Section, Some(Section)),
        ("lineTo", Section, Some(Section)),
        ("cubicTo", Section, Some(Section)),
        ("close", Section, Some(Section)),
        ("extrude", Preview, None),
        ("extrude", Preview, None),
        ("let", Preview, None),
        ("let", Preview, None),
        ("let", Preview, None),
        ("delete", Preview, None),
    ];
    assert_eq!(session(&app).steps().operations().len(), expectations.len());
    hit(&mut app, StudioAction::StepStart);
    let assert_mode = |app: &App, operation, automatic, additional| {
        let studio = app.studio.as_ref().unwrap();
        assert_eq!(studio.display_mode(), automatic, "{operation}");
        let layout = source_layout(app);
        for mode in DisplayMode::ALL {
            assert_eq!(
                layout
                    .action_rect(UiAction::Studio(StudioAction::PreviewMode(mode)))
                    .is_some(),
                mode == Preview || Some(mode) == additional,
                "{mode:?} for {operation}",
            );
        }
    };
    assert_mode(&app, "stop 0", Preview, None);
    for (operation, automatic, additional) in expectations {
        hit(&mut app, StudioAction::StepNext);
        assert_eq!(
            session(&app).selected_operation().unwrap().operation,
            operation
        );
        assert_mode(&app, operation, automatic, additional);
    }
}

#[test]
fn preview_mode_clicks_override_only_the_selected_step_and_source() {
    use DisplayMode::*;

    let mut app = App::new().unwrap();
    assert_eq!(reply(&mut app, "open", SECTION)["ok"], true);
    app.step(0.0).unwrap();
    let mode = |app: &App| app.studio.as_ref().unwrap().display_mode();
    let layout = source_layout(&app);
    let preview = layout.slot(SlotId::Preview);
    let content = layout.slot(SlotId::SourcePreviewContent);
    assert_eq!(content.top(), preview.top() + 24.0);
    let (_, disabled, ..) = layout
        .labels()
        .find(|&(text, ..)| text == "Material")
        .unwrap();
    click(&mut app, disabled);
    assert_eq!(mode(&app), Preview);

    hit(&mut app, StudioAction::StepBack);
    assert_eq!(mode(&app), Section);
    let stop = session(&app).selected_step().0;
    hit(&mut app, StudioAction::PreviewMode(Preview));
    assert_eq!(mode(&app), Preview);
    hit(&mut app, StudioAction::PreviewMode(Section));
    assert_eq!(mode(&app), Section);
    assert_eq!(session(&app).selected_step().0, stop);
    hit(&mut app, StudioAction::PreviewMode(Preview));
    hit(&mut app, StudioAction::StepBack);
    assert_eq!(mode(&app), Section);
    hit(&mut app, StudioAction::PreviewMode(Preview));
    let revised = SECTION.replace("700mm", "800mm");
    assert_eq!(reply(&mut app, "ai write", &revised)["ok"], true);
    assert!(app.studio.as_ref().unwrap().preview.capture.is_none());
    assert_eq!(mode(&app), Preview);
}

#[test]
fn capture_camera_stays_live_through_manual_input_and_reset() {
    let mut app = App::new().unwrap();
    let run = |app: &mut App, command: &str, source: &str| {
        let mut result = Value::Null;
        app.studio_command(command, source, |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            result = reply["result"].clone();
            true
        });
        result
    };
    run(
        &mut app,
        "open",
        include_str!("../../../lang/tests/fixtures/blade-and-grip.scriptsaber"),
    );
    let capture = run(
        &mut app,
        "ai capture view iso focus grip.body zoom 2 hand left isolate",
        "",
    );
    let captured = app.preview_scene();
    assert_eq!(captured.mesh_count, 1);
    assert_eq!(captured.grid_count, 0);
    assert!((captured.fit_center_m[1] - 0.12).abs() < 1e-6);
    assert_eq!(capture["hand"], "left");
    assert_eq!(
        run(&mut app, "ai get --fields hand", ""),
        json!({"hand": "left"})
    );
    let fields = "ai get --fields angleDeg,pitchDeg,zoom,focus";
    assert_eq!(
        run(&mut app, fields, ""),
        json!({"angleDeg": 35.0, "pitchDeg": 30.0, "zoom": 2.0, "focus": "grip.body"})
    );
    assert_eq!(capture["zoom"], 2.0);

    let a = crate::tests::preview_point(&app, 0.25, 0.25);
    let b = crate::tests::preview_point(&app, 0.50, 0.50);
    input(
        &mut app,
        [
            Input::Press(a),
            Input::Move(b),
            Input::Release(b),
            Input::Scroll {
                position: b,
                delta_y: -120.0,
            },
        ],
    );
    let changed = run(&mut app, fields, "");
    assert!((changed["angleDeg"].as_f64().unwrap() - 125.0).abs() < 1e-4);
    assert!((changed["pitchDeg"].as_f64().unwrap() - 75.0).abs() < 1e-4);
    assert!((changed["zoom"].as_f64().unwrap() - 2.24).abs() < 1e-6);
    assert_eq!(changed["focus"], "grip.body");
    let live = app.preview_scene();
    assert_ne!(live.eye_m, captured.eye_m);
    assert_eq!(live.fov_y_radians, captured.fov_y_radians);
    assert_eq!(live.mesh_count, 1);

    workspace_hit(&mut app, UiAction::ResetPreviewView);
    assert_eq!(
        run(&mut app, fields, ""),
        json!({"angleDeg": 0.0, "pitchDeg": 0.0, "zoom": 1.0, "focus": "all"})
    );
    assert!(app.studio.as_ref().unwrap().preview.capture.is_none());
    let reset = app.preview_scene();
    assert_eq!(reset.mesh_count, 2);
    assert_ne!(reset.grid_count, 0);
    assert_eq!(reset.hand, crate::preview::HandSelection::Left as u32);
    assert_eq!(reset.eye_m[2], reset.target_m[2]);
}

#[test]
fn isolate_tracks_the_selected_mesh_step_and_falls_back_for_other_steps() {
    let mut app = App::new().unwrap();
    app.studio_command(
        "open",
        "blade { let body = box(20mm, 20mm, 700mm).move(z = 350mm) }\n\
         grip { let body = box(40mm, 40mm, 150mm).move(z = -75mm) }\n\
         trail { let tip = line(z = 700mm, width = 8mm, color = #40C080) }",
        |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            true
        },
    );
    app.step(0.0).unwrap();
    let step = |app: &mut App, target| {
        app.studio_command(&format!("ai step {target}"), "", |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            true
        });
    };
    step(&mut app, "grip.body");
    let full = app.preview_scene();
    assert_eq!(full.mesh_count, 4);
    app.studio_command(
        "ai capture step grip.body focus blade isolate",
        "",
        |reply| {
            assert_eq!(reply["ok"], true, "{reply}");
            true
        },
    );
    assert!(app.studio.as_ref().unwrap().preview.capture.is_some());
    assert_eq!(app.preview_mesh(0).unwrap().name, "blade.body");

    hit(&mut app, StudioAction::IsolateStep);
    assert_eq!(app.studio.as_ref().unwrap().status()["isolateStep"], true);
    assert!(app.studio.as_ref().unwrap().preview.capture.is_none());
    let grip = app.preview_scene();
    assert_eq!(grip.mesh_count, 1);
    assert_eq!(grip.trail_count, 0);
    assert_eq!(grip.grid_count, 0);
    assert_eq!(app.preview_mesh(0).unwrap().name, "grip.body");
    assert!((grip.fit_center_m[2] + 0.075).abs() < 1e-6);
    assert!(grip.eye_m[0] > full.eye_m[0]);

    hit(&mut app, StudioAction::StepSource);
    input(&mut app, [Input::Key(Key::Home)]);
    assert_eq!(app.preview_scene(), grip);
    while session(&app).selected_operation().unwrap().target.as_ref() == "grip.body" {
        hit(&mut app, StudioAction::StepBack);
    }
    assert_eq!(app.preview_mesh(0).unwrap().name, "blade.body");
    assert_eq!(app.preview_scene().mesh_count, 1);
    assert!(app.preview_scene().fit_center_m[2] > grip.fit_center_m[2]);
    hit(&mut app, StudioAction::StepStart);
    assert_eq!(app.preview_scene().mesh_count, 0);
    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(app.preview_scene().mesh_count, 4);
    assert_ne!(app.preview_scene().grid_count, 0);

    step(&mut app, "grip.body");
    assert_eq!(app.preview_scene().mesh_count, 1);
    hit(&mut app, StudioAction::IsolateStep);
    assert_eq!(app.studio.as_ref().unwrap().status()["isolateStep"], false);
    assert_eq!(app.preview_scene(), full);
}

#[test]
fn source_and_diagnostics_share_painted_positions_with_pointer_input() {
    use scriptsaber_analysis::AnalysisDiagnostic;
    let mut app = App::new().unwrap();
    for (width, height) in [(960.0, 600.0), (1280.0, 720.0)] {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.25,
            },
        )
        .unwrap();
        for language in [crate::settings::Language::En, crate::settings::Language::Ja] {
            app.settings.language = language;
            open_source(&mut app);
            let layout = source_layout(&app);
            let point = |x, y| [x / width, y / height];
            let row_y = layout.slot(SlotId::CodeEditor).top() + TEXT_ROW * 0.5;
            let line = "// 日A本\n";
            let source = format!("{line}{SECTION}");
            input(
                &mut app,
                [
                    Input::Key(Key::SelectAll),
                    Input::Text(source.clone()),
                    Input::Scroll {
                        position: point(layout.slot(SlotId::CodeEditor).left() + 10.0, row_y),
                        delta_y: -4096.0,
                    },
                ],
            );
            let text_x = layout.slot(SlotId::CodeEditor).left() + source::GUTTER;
            let first = "// 日";
            let caret_x = text_x + app.atlas.measure(first, FONT_SIZE);
            let caret = point(caret_x, row_y);
            input(&mut app, [Input::Press(caret), Input::Release(caret)]);
            assert_eq!(session(&app).cursor_byte(), first.len());
            input(&mut app, [Input::Preedit("あい".into())]);
            let ime_width = app.atlas.measure("あい", FONT_SIZE);
            let baseline = app.atlas.baseline(
                Rect::new(
                    text_x,
                    layout.slot(SlotId::CodeEditor).top(),
                    layout.slot(SlotId::CodeEditor).right(),
                    layout.slot(SlotId::CodeEditor).top() + TEXT_ROW,
                ),
                FONT_SIZE,
            );
            assert!(
                app.ui_mesh(Pane::Main)
                    .unwrap()
                    .vertices
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|quad| {
                        quad[0].kind == UI_SOLID
                            && quad[0].color == rgba(0x8dd2fa)
                            && quad[0].pos == [caret_x, baseline + 4.0]
                            && quad[2].pos == [caret_x + ime_width, baseline + 6.0]
                    })
            );
            let after_composition = point(
                caret_x + ime_width + app.atlas.measure("A", FONT_SIZE),
                row_y,
            );
            input(
                &mut app,
                [
                    Input::Press(after_composition),
                    Input::Release(after_composition),
                ],
            );
            assert_eq!(session(&app).cursor_byte(), "// 日A".len());
            let end = point(caret_x + app.atlas.measure("A本", FONT_SIZE), row_y);
            input(
                &mut app,
                [Input::Press(caret), Input::Move(end), Input::Release(end)],
            );
            assert_eq!(
                app.studio.as_ref().unwrap().source.range(session(&app)),
                first.len().."// 日A本".len(),
            );
            assert_eq!(session(&app).current(), source);

            let message = "An explanation of the diagnostic・詳しい診断内容".repeat(12);
            let diagnostic = AnalysisDiagnostic {
                range: 0..first.len(),
                line: 1,
                column: 1,
                message,
            };
            app.studio.as_mut().unwrap().source.diagnostics = vec![diagnostic; 12];
            let list = app.layout(Pane::Main).list(SlotId::DetailList);
            let pos = point(list.rect.left() + 8.0, list.rect.top() + 8.0);
            input(&mut app, [Input::Move(pos)]);
            let popup = tip_bounds(&app).unwrap();
            assert_eq!(popup.intersect(layout.slot(SlotId::SourcePanel)), popup);
            let overlap = popup.intersect(layout.slot(SlotId::Preview));
            assert_eq!(overlap.width() * overlap.height(), 0.0);
            input(
                &mut app,
                [
                    Input::Press(pos),
                    Input::Release(pos),
                    Input::Move([-1.0; 2]),
                ],
            );
            assert_eq!(session(&app).cursor_byte(), first.len());
            assert_eq!(tip_bounds(&app), Some(popup));
            input(&mut app, [Input::Key(Key::Escape)]);
            assert!(tip_bounds(&app).is_none());
            input(
                &mut app,
                [Input::Scroll {
                    position: pos,
                    delta_y: 4096.0,
                }],
            );
            assert_eq!(
                app.studio.as_ref().unwrap().source.detail_scroll,
                list.max_scroll()
            );
            workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
        }
    }
}

#[test]
fn automatic_completion_selects_candidates_only_after_typing_on_wrapped_rows() {
    let mut app = App::new().unwrap();
    let viewport = Viewport {
        width: 960.0,
        height: 600.0,

        dpi_scale: 1.0,
    };
    app.set_viewport(Pane::Main, viewport).unwrap();
    open_source(&mut app);
    let layout = source_layout(&app);
    let text = "\u{feff}// 日本語\nblade {\n    let shape = path2(0mm, 0mm).lineTo(10mm, 0mm).czzz\n}\ngrip {}\ntrail {}\n";
    let caret = text.find("czzz").unwrap();
    let x = source::text_left(layout.slot(SlotId::CodeEditor));
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(text.into())],
    );
    let set_caret = |app: &mut App| {
        let studio = app.studio.as_ref().unwrap();
        let (index, row) = studio
            .source
            .display
            .rows
            .iter()
            .enumerate()
            .rfind(|(_, row)| row.start <= caret)
            .unwrap();
        assert!(row.number.is_none());
        let offset = app.atlas.measure(&text[row.start..caret], FONT_SIZE);
        let position = [
            x / viewport.width,
            (layout.slot(SlotId::CodeEditor).top() + 8.0) / viewport.height,
        ];
        let delta_y = (index as f32 - 1.0) * TEXT_ROW - studio.source.scroll;
        input(app, [Input::Scroll { position, delta_y }]);
        let studio = app.studio.as_ref().unwrap();
        let point = [
            (x + offset) / viewport.width,
            (layout.slot(SlotId::CodeEditor).top() + (index as f32 + 0.5) * TEXT_ROW
                - studio.source.scroll)
                / viewport.height,
        ];
        input(app, [Input::Press(point), Input::Release(point)]);
        assert_eq!(session(app).cursor_byte(), caret);
    };
    let completion_state = |app: &App| {
        let source = &app.studio.as_ref().unwrap().source;
        let count = source
            .completion
            .as_ref()
            .map_or(0, |completion| completion.candidates.len());
        (
            count,
            source.keyboard_completion.then_some(source.candidate),
        )
    };
    let hints = |app: &App, language, host| {
        app.studio
            .as_ref()
            .unwrap()
            .shortcut_hints(language, host)
            .collect::<Vec<_>>()
    };
    set_caret(&mut app);
    assert_eq!(completion_state(&app), (4, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Web),
        ["Ctrl+Space Select a suggestion", "Esc Close"]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Desktop),
        ["Ctrl+Space 候補を選ぶ", "Esc 閉じる"]
    );
    input(&mut app, [Input::Key(Key::Escape)]);
    set_caret(&mut app);
    assert_eq!(completion_state(&app), (0, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Web),
        [
            "Ctrl+Space Complete",
            "Ctrl/Cmd+Z/Y Undo/Redo",
            "Ctrl/Cmd+A Select all"
        ]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Vr),
        [
            "Ctrl+Space 補完",
            "Ctrl+Z/Y 取り消し/やり直し",
            "Ctrl+A 全選択"
        ]
    );
    input(&mut app, [Input::Key(Key::Right)]);
    assert_eq!(completion_state(&app), (2, None));
    input(&mut app, [Input::Select(Direction::Right)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Left)]);
    assert_eq!(completion_state(&app), (2, None));
    input(
        &mut app,
        [Input::Preedit("仮".into()), Input::Key(Key::Enter)],
    );
    assert_eq!(completion_state(&app), (0, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop),
        ["Esc Cancel composition"]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Web),
        ["Esc 変換取り消し"]
    );
    assert_eq!(session(&app).current(), text);
    input(&mut app, [Input::Preedit(String::new())]);
    assert_eq!(completion_state(&app), (2, None));

    set_caret(&mut app);
    input(
        &mut app,
        [Input::Key(Key::Backspace), Input::Key(Key::Paste)],
    );
    complete(&mut app, ActionKind::ReadClipboard, IoResult::Success, b".");
    assert_eq!(session(&app).current(), text);
    assert_eq!(completion_state(&app), (4, None));
    input(&mut app, [Input::Key(Key::Undo)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Undo)]);
    assert_eq!(completion_state(&app), (4, None));
    input(&mut app, [Input::Key(Key::Redo)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Redo)]);
    assert_eq!(completion_state(&app), (4, None));

    set_caret(&mut app);
    input(
        &mut app,
        [Input::Key(Key::Backspace), Input::Text(".".into())],
    );
    assert_eq!(completion_state(&app), (4, Some(0)));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop),
        ["↑↓ Select", "Enter/Tab Accept", "Esc Back to text"]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Vr),
        ["↑↓ 選択", "Enter/Tab 確定", "Esc 本文へ"]
    );
    assert_eq!(app.studio.as_ref().unwrap().source.detail_scroll, 0.0);
    input(
        &mut app,
        [
            Input::Key(Key::Down),
            Input::Key(Key::Down),
            Input::Key(Key::Down),
        ],
    );
    assert_eq!(completion_state(&app), (4, Some(3)));
    assert!(app.studio.as_ref().unwrap().source.detail_scroll > 0.0);
    input(&mut app, [Input::Key(Key::Up)]);
    assert_eq!(completion_state(&app), (4, Some(2)));
    assert_eq!(session(&app).cursor_byte(), caret);
    input(&mut app, [Input::Key(Key::Down), Input::Key(Key::Enter)]);
    assert_eq!(session(&app).current(), text.replace("czzz", "lineTo"));
    input(&mut app, [Input::Key(Key::Undo)]);

    set_caret(&mut app);
    input(&mut app, [Input::Text("c".into()), Input::Key(Key::Escape)]);
    assert_eq!(completion_state(&app), (2, None));
    input(&mut app, [Input::Text("l".into())]);
    assert_eq!(completion_state(&app), (1, Some(0)));
    input(&mut app, [Input::Key(Key::Tab)]);
    let closed = text.replace("czzz", "close");
    assert_eq!(session(&app).current(), closed);
    assert_eq!(completion_state(&app), (1, None));
    input(&mut app, [Input::Key(Key::Complete)]);
    assert_eq!(completion_state(&app), (1, Some(0)));
    input(&mut app, [Input::Key(Key::Escape)]);
    assert_eq!(completion_state(&app), (1, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop).last(),
        Some(&"Esc Close")
    );
    input(&mut app, [Input::Key(Key::Escape), Input::Move([-1.0; 2])]);
    assert_eq!(completion_state(&app), (0, None));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop).first(),
        Some(&"Ctrl+Space Complete")
    );
    input(
        &mut app,
        [Input::Key(Key::Complete), Input::Key(Key::Enter)],
    );
    assert_eq!(session(&app).current(), closed);
    assert_eq!(completion_state(&app), (1, None));
    input(&mut app, [Input::Key(Key::Enter)]);
    assert_eq!(
        session(&app).current(),
        closed.replace("close", "close\n    ")
    );
    for _ in 0..4 {
        input(&mut app, [Input::Key(Key::Undo)]);
    }

    for key in [Key::Up, Key::Down, Key::Enter, Key::Tab] {
        set_caret(&mut app);
        input(&mut app, [Input::Text("c".into()), Input::Key(Key::Escape)]);
        assert_eq!(completion_state(&app), (2, None));
        input(&mut app, [Input::Key(key)]);
        let inserted = match key {
            Key::Enter => "c\n    ",
            Key::Tab => "c    ",
            _ => {
                assert_ne!(session(&app).cursor_byte(), caret + 1);
                "c"
            }
        };
        assert_eq!(
            session(&app).current(),
            format!("{}{inserted}{}", &text[..caret], &text[caret..])
        );
        if matches!(key, Key::Enter | Key::Tab) {
            input(&mut app, [Input::Key(Key::Undo)]);
        }
        input(&mut app, [Input::Key(Key::Undo)]);
    }

    set_caret(&mut app);
    input(&mut app, [Input::Key(Key::Complete)]);
    assert_eq!(completion_state(&app), (4, Some(0)));
    hit(&mut app, StudioAction::Candidate(0));
    assert_eq!(session(&app).current(), closed);
    assert_eq!(completion_state(&app), (1, None));

    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text("blade {".into()),
            Input::Key(Key::Escape),
            Input::Key(Key::Enter),
        ],
    );
    assert_eq!(session(&app).current(), "\u{feff}blade {\n");
    assert_eq!(completion_state(&app), (1, None));
}

#[test]
fn shortcut_strip_leaves_source_hit_testing_and_reveal_in_the_code_rect() {
    let mut app = App::new().unwrap();
    for (width, height, min_rows) in [(960.0, 600.0, 8.0), (1280.0, 720.0, 10.0)] {
        app.set_viewport(
            Pane::Main,
            Viewport {
                width,
                height,
                dpi_scale: 1.0,
            },
        )
        .unwrap();
        open_source(&mut app);
        let layout = source_layout(&app);
        assert!(layout.slot(SlotId::CodeEditor).height() >= min_rows * TEXT_ROW);
        assert_eq!(
            layout.slot(SlotId::Shortcuts).top(),
            layout.slot(SlotId::CodeEditor).bottom()
        );
        assert_eq!(
            layout.slot(SlotId::DetailsPanel).top(),
            layout.slot(SlotId::Shortcuts).bottom() + 4.0
        );
        assert!(
            layout.slot(SlotId::Shortcuts).height() > 0.0
                && layout.slot(SlotId::Shortcuts).height() < 2.0 * TEXT_ROW
        );

        let x = (source::text_left(layout.slot(SlotId::CodeEditor)) + 1.0) / width;
        let code = [
            x,
            (layout.slot(SlotId::CodeEditor).top() + TEXT_ROW * 0.5) / height,
        ];
        let band = [
            x,
            (layout.slot(SlotId::Shortcuts).top() + layout.slot(SlotId::Shortcuts).height() * 0.5)
                / height,
        ];
        input(
            &mut app,
            [
                Input::Key(Key::SelectAll),
                Input::Text("// row\n".repeat(40)),
            ],
        );
        let studio = app.studio.as_ref().unwrap();
        let last_row_bottom = (studio.source.caret_row(&studio.session) + 1) as f32 * TEXT_ROW;
        assert_eq!(
            studio.source.scroll,
            last_row_bottom - layout.slot(SlotId::CodeEditor).height()
        );
        let cursor = studio.session.cursor_byte();
        let scroll = studio.source.scroll;
        input(
            &mut app,
            [
                Input::Press(band),
                Input::Release(band),
                Input::Scroll {
                    position: band,
                    delta_y: -TEXT_ROW,
                },
            ],
        );
        let studio = app.studio.as_ref().unwrap();
        assert_eq!(studio.session.cursor_byte(), cursor);
        assert_eq!(studio.source.scroll, scroll);
        assert!(studio.source.range(&studio.session).is_empty());
        input(&mut app, [Input::Press(code)]);
        let cursor = session(&app).cursor_byte();
        input(&mut app, [Input::Move(band), Input::Release(band)]);
        let studio = app.studio.as_ref().unwrap();
        assert_eq!(studio.session.cursor_byte(), cursor);
        assert!(studio.source.range(&studio.session).is_empty());
        workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    }
}

#[test]
fn argument_hints_follow_the_caret_without_candidates() {
    let mut app = App::new().unwrap();
    open_source(&mut app);
    let signature = |app: &App| {
        let source = &app.studio.as_ref().unwrap().source;
        source
            .signature
            .as_ref()
            .map(|signature| (signature.operation, signature.active_parameter))
    };
    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text("blade {\n    let body = box(10mm, 20mm, z = ".into()),
        ],
    );
    let studio = app.studio.as_ref().unwrap();
    assert!(studio.source.completion.is_none());
    assert_eq!(signature(&app), Some(("box", Some(2))));
    let first = session(&app).current().find("10mm").unwrap();
    for _ in 0.."10mm, 20mm, z = ".len() {
        input(&mut app, [Input::Key(Key::Left)]);
    }
    assert_eq!(session(&app).cursor_byte(), first);
    assert_eq!(signature(&app), Some(("box", Some(0))));
    input(&mut app, [Input::Key(Key::Escape)]);
    assert_eq!(signature(&app), None);
    input(&mut app, [Input::Key(Key::End), Input::Text(")\n".into())]);
    assert_eq!(signature(&app), None);
}

#[test]
fn wrapped_rows_preserve_utf8_positions_for_navigation_selection_and_ime() {
    let mut app = App::new().unwrap();
    let viewport = Viewport {
        width: 960.0,
        height: 700.0,

        dpi_scale: 1.0,
    };
    app.set_viewport(Pane::Main, viewport).unwrap();
    open_source(&mut app);
    let layout = source_layout(&app);
    let line = format!("    // 日本語 ABC {}", "長い名前Abc".repeat(15));
    let source = format!("\u{feff}{line}\r\n\r\n// 末尾\r\n");
    let x = source::text_left(layout.slot(SlotId::CodeEditor));
    let point = |row: usize, offset: f32| {
        [
            (x + offset) / viewport.width,
            (layout.slot(SlotId::CodeEditor).top() + (row as f32 + 0.5) * TEXT_ROW)
                / viewport.height,
        ]
    };
    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text(source.clone()),
            Input::Scroll {
                position: point(0, 0.0),
                delta_y: -10_000.0,
            },
        ],
    );
    let display = &app.studio.as_ref().unwrap().source.display;
    let first = display.rows[0].end;
    let second = display.rows[1].end;
    let reconstructed: String = display
        .rows
        .iter()
        .take_while(|row| row.start < line.len() + 3)
        .map(|row| &source[row.start..row.end])
        .collect();
    assert_eq!(reconstructed, line);
    assert_eq!(display.rows[0].start, 3);
    assert_eq!(display.rows[0].number, Some(1));
    assert_eq!(display.rows[1].number, None);
    assert_eq!(display.rows.last().unwrap().number, Some(4));

    let near_end = point(0, layout.slot(SlotId::CodeEditor).right() - x - 1.0);
    input(&mut app, [Input::Press(near_end), Input::Release(near_end)]);
    assert_eq!(session(&app).cursor_byte(), first);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.caret_row(&studio.session), 0);
    input(&mut app, [Input::Key(Key::Down)]);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.caret_row(&studio.session), 1);
    input(
        &mut app,
        [Input::Key(Key::Home), Input::Select(Direction::End)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.range(&studio.session), first..second);
    let start = point(0, 0.0);
    let end = point(1, app.atlas.measure(&source[first..second], FONT_SIZE));
    input(
        &mut app,
        [Input::Press(start), Input::Move(end), Input::Release(end)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.range(&studio.session), 3..second);

    input(
        &mut app,
        [Input::Key(Key::Right), Input::Preedit("仮".repeat(26))],
    );
    let studio = app.studio.as_ref().unwrap();
    let composition = studio.source.display.composition_range();
    assert!(
        studio
            .source
            .display
            .rows
            .iter()
            .filter(|row| row.start < composition.end && row.end > composition.start)
            .count()
            > 1
    );
    assert_eq!(studio.session.current(), source);
    input(
        &mut app,
        [Input::Text("確定".into()), Input::Key(Key::Enter)],
    );
    let expected = format!("{}確定\n    {}", &source[..second], &source[second..]);
    assert_eq!(session(&app).current(), expected);
    input(&mut app, [Input::Key(Key::Undo), Input::Key(Key::Undo)]);
    assert_eq!(session(&app).current(), source);

    let narrow_rows = app.studio.as_ref().unwrap().source.display.rows.len();
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 1280.0,

            ..viewport
        },
    )
    .unwrap();
    let layout = source_layout(&app);
    let position = [
        layout.slot(SlotId::CodeEditor).left() / app.views[Pane::Main as usize].width + 0.01,
        layout.slot(SlotId::CodeEditor).top() / app.views[Pane::Main as usize].height + 0.01,
    ];
    input(
        &mut app,
        [Input::Scroll {
            position,
            delta_y: 10_000.0,
        }],
    );
    let studio = app.studio.as_ref().unwrap();
    let rows = &studio.source.display.rows;
    assert!(rows.len() < narrow_rows);
    assert_eq!(rows.last().unwrap().start, source.len());
    assert_eq!(
        studio.source.scroll,
        (rows.len() as f32 * TEXT_ROW - layout.slot(SlotId::CodeEditor).height()).max(0.0)
    );
}

#[test]
fn geometry_steps_follow_the_displayed_scene_and_scroll_to_the_wrapped_operation() {
    let mut app = App::new().unwrap();
    let viewport = Viewport {
        width: 960.0,
        height: 600.0,

        dpi_scale: 1.0,
    };
    app.set_viewport(Pane::Main, viewport).unwrap();
    open_source(&mut app);
    let gap = "    // 日本語\n".repeat(13);
    let outline = "longOutlineName".repeat(6);
    let text = format!(
        "blade {{\n{gap}    let {outline} = path2(\n        0mm,\n        0mm\n    ).lineTo(10mm, 0mm).lineTo(0mm, 10mm).close()\n{gap}    let body = {outline}.extrude(\n        700mm\n    ).move(z = 100mm)\n    delete body\n    let visible = box(1mm, 1mm, 10mm)\n}}\ngrip {{}}\ntrail {{\n{gap}    let ribbon = plane(bottom = 0mm, top = 700mm, duration = 260ms)\n}}\n"
    );
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(text.clone())],
    );

    let assert_operation = |app: &App, name: &str, section: bool| {
        let studio = app.studio.as_ref().unwrap();
        let operation = studio.session.selected_operation().unwrap();
        assert_eq!(operation.operation, name, "{}", studio.session.status());
        let mode = if section {
            DisplayMode::Section
        } else {
            DisplayMode::Preview
        };
        assert_eq!(studio.display_mode(), mode);
        let layout = source_layout(app);
        assert_eq!(
            app.preview_scene().visible,
            u32::from(!section && layout.slot(SlotId::Preview).height() > 0.0)
        );
        {
            let index = studio
                .source
                .display
                .rows
                .iter()
                .rposition(|row| row.start <= operation.name_span.start)
                .unwrap();
            let top = index as f32 * TEXT_ROW - studio.source.scroll;
            assert!(top >= 0.0 && top + TEXT_ROW <= layout.slot(SlotId::CodeEditor).height());
        }
    };
    hit(&mut app, StudioAction::StepStart);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.source.scroll, 0.0);
    assert_eq!(studio.display_mode(), DisplayMode::Preview);
    let code = source_layout(&app).slot(SlotId::CodeEditor);
    let point = [
        source::text_left(code) / app.views[Pane::Main as usize].width,
        (code.top() + 8.0) / app.views[Pane::Main as usize].height,
    ];
    input(
        &mut app,
        [
            Input::Press(point),
            Input::Release(point),
            Input::Select(Direction::Right),
        ],
    );
    let selected = app.studio.as_ref().unwrap().source.range(session(&app));

    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "path2", true);
    let studio = app.studio.as_ref().unwrap();
    let (stop, steps, _) = studio.session.selected_step();
    let operation = studio.session.selected_operation().unwrap();
    for (language, line) in [
        (Language::En, format!("line {}", operation.line)),
        (Language::Ja, format!("{} 行", operation.line)),
    ] {
        assert_eq!(
            studio.step_caption(language),
            format!("{stop}/{steps} · {line} · path2 blade.{outline}")
        );
    }
    assert_eq!(
        app.studio.as_ref().unwrap().source.range(session(&app)),
        selected
    );
    assert_eq!(
        app.studio.as_ref().unwrap().focus,
        Some(StudioAction::Source)
    );
    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "lineTo", true);

    hit(&mut app, StudioAction::StepEnd);
    assert_operation(&app, "let", false);
    let scroll = app.studio.as_ref().unwrap().source.scroll;
    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(app.studio.as_ref().unwrap().source.scroll, scroll);
    for (name, section) in [
        ("box", false),
        ("delete", false),
        ("move", false),
        ("extrude", false),
        ("close", true),
    ] {
        hit(&mut app, StudioAction::StepBack);
        assert_operation(&app, name, section);
    }
    let invalid = format!("blade {{\n    delete missing\n}}\n{gap}");
    input(&mut app, [Input::Key(Key::SelectAll), Input::Text(invalid)]);
    assert!(session(&app).selected_step().2);
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(app.studio.as_ref().unwrap().source.scroll, 0.0);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode(),
        DisplayMode::Preview
    );

    input(&mut app, [Input::Key(Key::SelectAll), Input::Text(text)]);
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "path2", true);
    hit(&mut app, StudioAction::StepEnd);
    hit(&mut app, StudioAction::StepSource);
    assert_operation(&app, "let", false);
}

#[test]
fn clicking_the_bottom_code_row_after_step_follow_places_the_caret_on_the_operation() {
    let mut app = App::new().unwrap();
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 1280.0,
            height: 820.0,

            dpi_scale: 1.25,
        },
    )
    .unwrap();
    open_source(&mut app);
    let gap = "    // before the section\n".repeat(20);
    let text = format!(
        "blade {{
{gap}    let shape = path2(
        0mm, 0mm
    ).lineTo(10mm, 0mm).lineTo(0mm, 10mm).close()
    let body = shape.extrude(700mm).move(z = 30mm)
    delete body
    let visible = box(1mm, 1mm, 10mm)
}}
grip {{}} trail {{}}
"
    );
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Key(Key::Paste)],
    );
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        text.as_bytes(),
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 30);

    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode(),
        DisplayMode::Section
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 30);

    let code = source_layout(&app).slot(SlotId::CodeEditor);
    let point = [
        (source::text_left(code) + 4.0) / app.views[Pane::Main as usize].width,
        (code.bottom() - TEXT_ROW * 0.5) / app.views[Pane::Main as usize].height,
    ];
    input(&mut app, [Input::Press(point), Input::Release(point)]);
    assert_eq!(session(&app).status()["cursor"]["line"], 22);

    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode(),
        DisplayMode::Preview
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 22);
}

#[test]
fn swing_controls_play_from_upright_and_stop_the_preview() {
    use scriptsaber_authoring::TempoChange::{Faster, Slower};
    let mut app = App::new().unwrap();
    open_source(&mut app);
    assert_eq!(right_pose(&app), (0.0, 0.0));

    let tempo = |app: &App| session(app).view_settings().swing.json();
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    assert_eq!(tempo(&app), serde_json::json!({"bpm": 15.0, "phase": 0.25}));
    app.step(0.25).unwrap();
    let moving = right_pose(&app);
    assert!(moving.0.abs() > 1.0 && moving.1 > 0.0);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    assert_eq!(tempo(&app)["bpm"], 30.0);
    assert_eq!(right_pose(&app), (moving.0, moving.1 * 2.0));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    workspace_hit(&mut app, WorkspaceAction::SwingPlayback);
    assert!(tempo(&app).is_null());
    assert_eq!(app.settings.swing_bpm, 30.0);
    workspace_hit(&mut app, WorkspaceAction::SwingPlayback);
    assert_eq!(tempo(&app), serde_json::json!({"bpm": 30.0, "phase": 0.25}));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    assert!(tempo(&app).is_null());
    assert_eq!(right_pose(&app), (0.0, 0.0));
    assert_eq!(app.preview_scene().trail_count, 0);
}

#[test]
fn importing_a_playing_session_saves_its_tempo() {
    use scriptsaber_authoring::TempoChange::{Faster, Slower};
    let mut app = App::new().unwrap();
    open_source(&mut app);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    file_menu(&mut app, UiAction::ExportSession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &snapshot,
    );
    assert_eq!(app.swing.bpm(), Some(30.0));
    let saved = complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["swing_bpm"],
        30.0
    );
}

#[test]
fn importing_a_session_restores_its_trial_event_clock() {
    use scriptsaber_authoring::TempoChange::{Faster, Slower};
    const SOURCE: &str = r#"blade {
    event pulse = when events.noteCut.elapsed == 0ms
    let body = box(10mm, 10mm, 1000mm).move(z = 500mm).onFrame {
        self.color(if pulse.count > 1 { #FF0000 } else {
            if pulse.elapsed < 300ms { #FFFFFF } else { #112233 }
        })
    }
}
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 1m, duration = 100ms) }
"#;

    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SOURCE.into())],
    );
    hit(&mut app, StudioAction::StepEnd);
    let color = |app: &App| app.preview_mesh(1).unwrap().info.color;
    let base = crate::render_data::rgb([0x11, 0x22, 0x33]);
    let glow = crate::render_data::rgb([0xFF; 3]);
    assert_eq!(right_pose(&app), (0.0, 0.0));
    assert_eq!(color(&app), base);
    let studio = app.studio.as_mut().unwrap();
    studio.session.shoot(FrameNotification::Combo(1)).unwrap();
    studio
        .session
        .shoot(FrameNotification::Cut {
            hand: FrameHand::Right,
            kind: FrameEvent::NoteCut,
        })
        .unwrap();
    studio.invalidate_preview();
    app.step(0.0).unwrap();
    assert_eq!(color(&app), glow);
    app.step(0.15).unwrap();
    assert_eq!(right_pose(&app), (0.0, 0.0));
    assert_eq!(color(&app), glow);

    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    assert_eq!(session(&app).combo(), 1);
    assert_eq!(color(&app), glow);
    let pose = right_pose(&app);
    assert_eq!(app.preview_scene().trail_count, 0);
    file_menu(&mut app, UiAction::ExportSession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    app.step(0.5).unwrap();
    assert_eq!(color(&app), base);
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &snapshot,
    );
    assert_eq!(right_pose(&app), pose);
    assert_eq!(session(&app).combo(), 1);
    assert_eq!(color(&app), glow);
    app.step(0.149).unwrap();
    assert_eq!(color(&app), glow);
    assert!(app.step(0.002).unwrap().flags & 2 != 0);
    assert_eq!(color(&app), base);
    assert_eq!(right_pose(&app), pose);
    assert_eq!(app.preview_scene().trail_count, 0);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    app.step(0.5).unwrap();
    assert_eq!(color(&app), base);
    assert_eq!(session(&app).combo(), 1);
}

#[test]
fn section_drag_edits_only_its_literal_axis_and_undo_restores_the_source() {
    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SECTION.into())],
    );
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    let studio = app.studio.as_ref().unwrap();
    let layout = source_layout(&app);
    let section = studio.session.scene().section.as_ref().unwrap();
    let [x, y] = Plane::new(layout.slot(SlotId::SourcePreviewContent), section)
        .screen(section.handles[0].position_m);
    let from = [
        x / app.views[Pane::Main as usize].width,
        y / app.views[Pane::Main as usize].height,
    ];
    let to = [
        (x + 24.0) / app.views[Pane::Main as usize].width,
        (y + 24.0) / app.views[Pane::Main as usize].height,
    ];
    input(
        &mut app,
        [Input::Press(from), Input::Move(to), Input::Release(to)],
    );
    let studio = app.studio.as_ref().unwrap();
    assert!(studio.session.current().contains("path2(fixed, -"));
    assert_eq!(
        studio.session.scene().section.as_ref().unwrap().handles[0].position_m[0],
        0.0
    );
    hit(&mut app, StudioAction::Undo);
    assert_eq!(app.studio.as_ref().unwrap().session.current(), SECTION);
}

#[test]
fn studio_shows_an_open_rz_profile_and_drags_its_literals_at_the_lathe_step() {
    const SOURCE: &str = "blade {
        let profile = path2(5mm, -10mm).lineTo(8mm, 0mm).lineTo(3mm, 15mm)
        let body = profile.lathe(segments = 8)
    }
    grip {}
    trail {}";
    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SOURCE.into())],
    );
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    let selected = session(&app).scene().section.as_ref().unwrap();
    assert_eq!(selected.plane.axes(), ['R', 'Z']);
    assert!(!selected.closed);

    hit(&mut app, StudioAction::StepEnd);
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(
        studio.session.selected_operation().unwrap().operation,
        "lathe"
    );
    assert_eq!(studio.display_mode(), DisplayMode::Preview);
    assert_ne!(app.preview_scene().visible, 0);
    for (language, caption) in [(Language::En, "RZ section"), (Language::Ja, "RZ 断面")] {
        app.settings.language = language;
        assert!(
            source_layout(&app)
                .labels()
                .any(|(text, ..)| text == caption)
        );
    }
    hit(&mut app, StudioAction::PreviewMode(DisplayMode::Section));
    let scene = session(&app).render_scene();
    let section = scene.section.unwrap();
    assert_eq!(section.plane, scriptsaber_lang::SectionPlane::Rz);
    assert!(!section.closed);
    assert_eq!(section.points_m.len(), 3);
    assert_eq!(section.handles.len(), 3);
    assert_eq!(
        scene
            .section_provenance
            .iter()
            .map(|op| op.step.operation.as_str())
            .collect::<Vec<_>>(),
        ["path2", "lineTo", "lineTo"]
    );
    assert_eq!(session(&app).scene().meshes[0].creation_stop, 4);
    let [x, y] = Plane::new(
        source_layout(&app).slot(SlotId::SourcePreviewContent),
        section,
    )
    .screen(section.handles[1].position_m);
    let viewport = &app.views[Pane::Main as usize];
    let from = [x / viewport.width, y / viewport.height];
    let to = [(x + 12.0) / viewport.width, (y - 12.0) / viewport.height];
    input(
        &mut app,
        [Input::Press(from), Input::Move(to), Input::Release(to)],
    );

    let section = session(&app).scene().section.as_ref().unwrap();
    let [radius, z] = section.handles[1].position_m;
    assert!(radius > 0.008 && z > 0.0, "{radius}, {z}");
    assert_eq!(section.points_m[1], [radius, z]);
    assert!(
        session(&app).scene().meshes[0]
            .positions_m
            .contains(&[radius, 0.0, z])
    );
    hit(&mut app, StudioAction::Undo);
    assert_eq!(session(&app).current(), SOURCE);
}

#[test]
fn compact_studio_shares_validated_state_and_applies_a_saved_builtin_copy_on_success() {
    let mut app = App::new().unwrap();
    let original_mesh_count = app
        .saber(crate::ContentKind::Active, FrameHand::Right)
        .mesh_count;
    app.set_viewport(
        Pane::Main,
        Viewport {
            ..app.views[Pane::Main as usize]
        },
    )
    .unwrap();
    open_source(&mut app);
    let source = format!("// {}\n{SECTION}", "日本語".repeat(300));
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(source.clone())],
    );
    file_menu(&mut app, UiAction::ExportSession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        b"invalid TOML",
    );
    assert_eq!(app.studio.as_ref().unwrap().session.current(), source);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SECTION.into())],
    );
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Ai));
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &snapshot,
    );
    assert_eq!(app.studio.as_ref().unwrap().session.current(), source);
    hit(&mut app, StudioAction::Save);
    let saving = app.layout(Pane::Main);
    for action in [
        StudioAction::StepStart,
        StudioAction::StepNext,
        StudioAction::StepBack,
        StudioAction::StepEnd,
        StudioAction::StepSource,
    ] {
        assert!(saving.action_rect(UiAction::Studio(action)).is_none());
    }
    input(
        &mut app,
        [
            Input::Key(Key::SelectAll),
            Input::Text("queued after save".into()),
        ],
    );
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count,
        original_mesh_count
    );
    complete(
        &mut app,
        ActionKind::SaveSource,
        IoResult::Failed,
        b"write failed",
    );
    assert_eq!(app.studio.as_ref().unwrap().session.current(), source);
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count,
        original_mesh_count
    );
    hit(&mut app, StudioAction::Save);
    let payload = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
    let saved: Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(saved["source"], source);
    assert_eq!(app.page, WorkspacePage::Source);
    assert!(!app.studio.as_ref().unwrap().dirty());
    assert_eq!(app.settings.selected, saved["id"].as_str().unwrap());
    assert_eq!(
        app.saber(crate::ContentKind::Active, FrameHand::Right)
            .mesh_count,
        1
    );
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
}

#[test]
fn unsaved_source_drafts_survive_switches_and_revert_to_saved_text() {
    let mut app = App::new().unwrap();
    let first = app.settings.selected.clone();
    open_source(&mut app);
    let broken = "blade { // 下書き";
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(broken.into())],
    );
    let source_status = |app: &App| {
        let state: Value = serde_json::from_slice(&app.viewer_json().unwrap()).unwrap();
        state["source"].clone()
    };
    assert_eq!(source_status(&app)["dirty"], true);
    assert!(source_status(&app)["diagnostics"].as_u64().unwrap() > 0);
    assert!(app.next_action().is_none());
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    open_source(&mut app);
    assert_eq!(session(&app).current(), broken);
    app.sync_catalog(br#"[{"id":"other","name":"Other"}]"#)
        .unwrap();
    app.register_catalog_source("other", SECTION.as_bytes())
        .unwrap();
    app.select_source("other").unwrap();
    open_source(&mut app);
    assert_eq!(source_status(&app)["dirty"], false);
    app.select_source(&first).unwrap();
    open_source(&mut app);
    assert_eq!(session(&app).current(), broken);
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Adjustments));
    let row = app
        .layout(Pane::Main)
        .action_rect(UiAction::Edit(1))
        .unwrap();
    click(&mut app, row);
    let saved = app.assembly.work.as_ref().unwrap().source.clone();
    assert!(std::str::from_utf8(&saved).unwrap().contains("adjust {"));
    open_source(&mut app);
    assert_eq!(session(&app).current(), broken);
    hit(&mut app, StudioAction::Revert);
    assert_eq!(session(&app).current().as_bytes(), saved.as_ref());
    assert_eq!(source_status(&app)["dirty"], false);
    assert!(!app.drafts.contains_key(&first));
}

#[test]
fn new_source_uses_a_separate_workspace_and_keeps_the_work_draft() {
    let mut app = App::new().unwrap();
    let original_id = app.settings.selected.clone();
    open_source(&mut app);
    let original = session(&app).current_source();
    let edited = format!("// unsaved work draft\n{original}");
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(edited.clone())],
    );
    workspace_hit(&mut app, WorkspaceAction::NewSource);
    assert_eq!(session(&app).current(), NEW_SOURCE_TEMPLATE);
    assert_ne!(session(&app).current(), edited);
    assert!(app.studio.as_ref().unwrap().origin.is_empty());
    assert!(app.next_action().is_none());

    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    let layout = app.layout(Pane::Main);
    let index = app.catalog.index(&original_id).unwrap();
    click(
        &mut app,
        layout.action_rect(UiAction::Catalog(index)).unwrap(),
    );
    open_source(&mut app);
    assert_eq!(session(&app).current(), edited);
    assert!(app.next_action().is_none());
}

#[test]
fn clicking_a_path_line_in_section_mode_selects_its_operation() {
    let mut app = App::new().unwrap();
    app.studio_command("open", SECTION, |_| true);
    app.step(0.0).unwrap();
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    let code = source_layout(&app).slot(SlotId::CodeEditor);
    let studio = app.studio.as_ref().unwrap();
    let (index, _) = studio
        .source
        .display
        .rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.number == Some(3))
        .unwrap();
    let y = code.top() + TEXT_ROW * (index as f32 + 0.5) - studio.source.scroll;
    let rect = Rect::new(
        source::text_left(code) + 10.0,
        y - 1.0,
        source::text_left(code) + 12.0,
        y + 1.0,
    );
    click(&mut app, rect);
    assert_eq!(
        session(&app).selected_operation().unwrap().operation,
        "close"
    );
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode(),
        DisplayMode::Section
    );
    assert!(session(&app).scene().section.is_some());
}

#[test]
fn studio_fits_both_hands_and_rotates_in_saber_space_during_playback() {
    use crate::tests::{assert_preview_fits, framing, preview_point};
    use scriptsaber_authoring::{
        Rotation,
        TempoChange::{Faster, Slower},
    };
    const SOURCE: &str = "blade { let body = box(40mm, 20mm, 1000mm).move(z = 500mm) }\ngrip {}\ntrail { let ribbon = plane(bottom = 0mm, top = 1.2m, duration = 150ms) }";
    let mut app = App::new().unwrap();
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SOURCE.into())],
    );
    hit(&mut app, StudioAction::StepEnd);
    let right = |app: &App| app.preview_mesh(1).unwrap().vertices[0].position;
    let rest = right(&app);
    let still_fit = framing(&app);
    assert_eq!(app.preview_scene().mesh_count, 2);
    assert_preview_fits(&app);

    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    app.step(0.6).unwrap();
    assert_eq!(app.preview_scene().trail_count, 2);
    let fit = framing(&app);
    assert_ne!(fit, still_fit);
    let before = right(&app);
    let trails = |app: &App| {
        (0..2)
            .map(|i| app.preview_trail(i).unwrap().vertices.clone())
            .collect::<Vec<_>>()
    };
    let ribbon = trails(&app);
    let start = preview_point(&app, 0.3, 0.5);
    let end = preview_point(&app, 0.55, 0.5);
    let outside = preview_point(&app, 0.3, -0.01);
    input(
        &mut app,
        [
            Input::Press(outside),
            Input::Move(start),
            Input::Release(end),
        ],
    );
    assert_eq!(right(&app), before);
    input(
        &mut app,
        [Input::Press(start), Input::Move(end), Input::Release(end)],
    );
    let hand = &session(&app).render_scene().hands[1];
    let [x, y, z] = hand.meshes[0].mesh.positions_m[0].map(f64::from);
    let rotated = Rotation::new(hand.pose.rotation_deg).apply([-y, x, z]);
    for (axis, actual) in right(&app).into_iter().enumerate() {
        assert!((f64::from(actual) - rotated[axis] - hand.pose.position_m[axis]).abs() < 1e-6);
    }
    assert_eq!(trails(&app), ribbon);
    for hand in &session(&app).render_scene().hands {
        let tip = Rotation::new(hand.pose.rotation_deg).apply([0.0, 0.0, 1.2]);
        let trail_tip = hand.trails[0].vertices.last().unwrap().position_m;
        for axis in 0..3 {
            assert!((trail_tip[axis] - hand.pose.position_m[axis] - tip[axis]).abs() < 1e-6);
        }
    }
    for dt in [0.0, 0.4, 2.0] {
        app.step(dt).unwrap();
        assert_eq!(framing(&app), fit);
        assert_preview_fits(&app);
    }

    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    assert_eq!(framing(&app), still_fit);
    assert_ne!(right(&app), rest);
    app.set_viewport(
        Pane::Main,
        Viewport {
            width: 1280.0,
            height: 720.0,
            ..Viewport::default()
        },
    )
    .unwrap();
    app.step(0.0).unwrap();
    assert_ne!(framing(&app), still_fit);
    assert_preview_fits(&app);
    let rotation = app.axial_drag.rotation(session(&app).view_settings().right);
    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    assert_preview_fits(&app);
    open_source(&mut app);
    assert_eq!(
        app.axial_drag
            .rotation(session(&app).view_settings().right)
            .apply([1.0, 0.0, 0.0]),
        rotation.apply([1.0, 0.0, 0.0])
    );
}

#[test]
fn source_highlighting_keeps_utf8_ranges_and_ignores_comment_markers_in_strings() {
    use scriptsaber_ui::theme::THEME;
    let source = "let 日本語 = tint(#80fFa0, 0.25mps, 1e-3s, \"\\\"//\") // 色\nstock";
    let tokens: Vec<_> = syntax::tokens(source)
        .map(|(range, color)| (&source[range], color))
        .collect();
    let p = &THEME.palette;
    assert_eq!(
        tokens.iter().map(|(token, _)| *token).collect::<String>(),
        source
    );
    for (token, color) in [
        ("let", p.syntax_keyword),
        ("日本語", p.text),
        ("tint", p.syntax_call),
        ("#80fFa0", p.syntax_color),
        ("0.25mps", p.syntax_number),
        ("1e-3s", p.syntax_number),
        ("\"\\\"//\"", p.syntax_string),
        ("// 色", p.syntax_comment),
        ("stock", p.syntax_keyword),
    ] {
        assert!(tokens.contains(&(token, color)), "{token:?}");
    }
}

fn reply(app: &mut App, command: &str, source: &str) -> Value {
    let mut value = Value::Null;
    app.studio_command(command, source, |reply| {
        value = reply;
        true
    });
    value
}

fn paste_ai(app: &mut App, text: &str) {
    use crate::ui::views::AiAction;
    workspace_hit(app, UiAction::Ai(AiAction::PasteRun));
    complete(
        app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        text.as_bytes(),
    );
}

fn chat_result(app: &mut App, command: &str) -> Value {
    paste_ai(app, command);
    let copied = complete(app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    serde_json::from_slice(&copied).unwrap()
}

#[test]
fn ai_lists_merge_sources_only_on_merged_meshes() {
    let mut app = App::new().unwrap();
    let source = "blade { let body = box(20mm, 20mm, 1m).move(z = 500mm) }
        grip {
            let a = box(8mm, 8mm, 8mm)
            let b = box(10mm, 10mm, 8mm).move(z = -10mm)
            let combined = merge(a, b).mirror(x)
        } trail {}";
    assert_eq!(
        reply(&mut app, "ai write", source)["result"]["diagnostics"],
        json!([])
    );
    let get = reply(&mut app, "ai get --fields meshes", "");
    let bounds = reply(&mut app, "ai bounds all", "");
    for meshes in [&get["result"]["meshes"], &bounds["result"]["parts"]] {
        assert_eq!(meshes[0]["name"], "blade.body");
        assert!(meshes[0].get("sources").is_none());
        assert_eq!(meshes[1]["name"], "grip.combined");
        assert_eq!(meshes[1]["vertices"], 96);
        assert_eq!(
            meshes[1]["sources"],
            json!([
                {"name": "grip.a", "vertices": 48},
                {"name": "grip.b", "vertices": 48}
            ])
        );
    }
}

#[test]
fn ai_capture_sizes_are_optional_and_restore_the_normal_layout() {
    use crate::ui::views::AiAction;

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
fn chat_and_agent_share_the_dsl_and_command_reference() {
    use crate::ui::views::AiAction;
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
    assert!(guide.ends_with(include_str!("../ai/dsl-reference.txt")));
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
        app.studio.as_ref().unwrap().source.diagnostics.len(),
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
        crate::render_data::rgb([0x11, 0x22, 0x33])
    );
    let upright = right.vertices[0].position;
    let highlighted = reply(&mut app, "ai capture mode 3d step blade.body highlight", "");
    assert_eq!(highlighted["result"]["highlight"], true);
    assert_ne!(
        app.preview_mesh(1).unwrap().info.color,
        crate::render_data::rgb([0x11, 0x22, 0x33])
    );
    assert_eq!(app.preview_mesh(1).unwrap().vertices[0].position, upright);

    open_source(&mut app);
    hit(&mut app, StudioAction::StepBack);
    assert!(app.studio.as_ref().unwrap().preview.highlight);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode(),
        DisplayMode::Preview
    );
    assert_ne!(
        app.preview_mesh(1).unwrap().info.color,
        crate::render_data::rgb(crate::runtime::VIEWER_PLAYER_COLORS[1])
    );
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
    assert_eq!(app.drafts[&origin].source.as_ref(), SOURCE);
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
        app.studio.as_ref().unwrap().file.text,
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
fn ai_get_and_bounds_report_the_final_vertex_budget_independent_of_stop_and_focus() {
    let mut app = App::new().unwrap();
    for (segments, tube_segments, vertices, warning) in [
        (20, 18, 399, false),
        (19, 19, 400, true),
        (20, 19, 420, true),
    ] {
        let source = format!(
            "blade {{ let body = cylinder(2mm, 4mm, segments = 49).linear(39, z = 1mm).mirror(x) }}
            grip {{ let band = torus(2mm, 1mm, segments = {segments}, tubeSegments = {tube_segments}) }}
            trail {{}}"
        );
        let written = reply(&mut app, "ai write", &source);
        assert_eq!(written["result"]["diagnostics"], json!([]), "{written}");
        reply(&mut app, "ai step 0", "");
        let expected = json!({
            "meshes": [{"name": "blade.body", "vertices": 15600}, {"name": "grip.band", "vertices": vertices}],
            "totalVertices": 15600 + vertices,
            "maxVertices": 20000,
            "vertexBudgetWarning": warning
        });
        let default = reply(&mut app, "ai get", "");
        assert_eq!(default["result"]["stop"], 0);
        let fields = reply(
            &mut app,
            "ai get --fields meshes,totalVertices,maxVertices,vertexBudgetWarning",
            "",
        );
        assert_eq!(fields["result"], expected);
        for (field, value) in expected.as_object().unwrap() {
            assert_eq!(&default["result"][field], value);
        }
        let bounds = reply(&mut app, "ai bounds", "");
        assert_eq!(bounds["result"]["parts"][0]["vertices"], 15600);
        assert_eq!(bounds["result"]["parts"][1]["vertices"], vertices);
        let focused = reply(&mut app, "ai bounds grip.band", "");
        assert_eq!(focused["result"]["parts"].as_array().unwrap().len(), 1);
        assert_eq!(focused["result"]["parts"][0]["vertices"], vertices);
        for field in ["totalVertices", "maxVertices", "vertexBudgetWarning"] {
            assert_eq!(bounds["result"][field], expected[field]);
            assert_eq!(focused["result"][field], expected[field]);
        }
    }
}

#[test]
fn ai_get_reports_an_empty_vertex_budget_when_source_evaluation_halts() {
    let mut app = App::new().unwrap();
    for call in [".mirror(", ".radial(65)"] {
        let source =
            format!("blade {{ let a = box(1mm, 2mm, 3mm) let b = box(2mm, 2mm, 2mm){call} }}");
        reply(&mut app, "ai write", &source);
        let data = reply(&mut app, "ai get", "");
        assert_eq!(data["ok"], true);
        let result = &data["result"];
        assert!(!result["diagnostics"].as_array().unwrap().is_empty());
        assert_eq!(result["meshes"], json!([]));
        assert_eq!(result["totalVertices"], 0);
        assert_eq!(result["maxVertices"], 20000);
        assert_eq!(result["vertexBudgetWarning"], false);
    }
}

#[test]
fn ai_step_shows_the_combined_mesh_at_its_creation_step() {
    let mut app = App::new().unwrap();
    let source = "blade {
        let a = box(1mm, 2mm, 3mm).color(#123456)
        let b = box(2mm, 2mm, 2mm).radial(4)
        let body = merge(a, b).mirror(z)
    } grip {} trail {}";
    reply(&mut app, "ai write", source);
    let step = reply(&mut app, "ai step 5", "");
    assert_eq!(step["result"]["operation"]["name"], "merge", "{step}");
    assert_eq!(step["result"]["operation"]["target"], "blade.body");
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode(),
        DisplayMode::Preview
    );
    let scene = app.studio.as_ref().unwrap().session.scene();
    let [mesh] = scene.meshes.as_slice() else {
        panic!("expected one merged mesh");
    };
    assert_eq!(mesh.name, "blade.body");
    assert_eq!(mesh.positions_m.len(), 120);
}

#[test]
fn ai_trials_step_rotate_and_capture_the_live_preview() {
    use crate::ui::views::AiAction;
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
        crate::render_data::rgb([255, 0, 0])
    );
    let swing = chat_result(&mut app, "swing play 120 advance 0.125");
    assert_eq!(swing["swing"], json!({"bpm":120.0,"phase":0.5}));
    assert_eq!(swing["previewTime"], 0.125);
    assert_eq!(
        app.preview_mesh(1).unwrap().info.color,
        crate::render_data::rgb([17, 34, 51])
    );
    assert_eq!(chat_result(&mut app, "combo 42")["combo"], 42);
    assert_eq!(
        app.preview_mesh(1).unwrap().info.color,
        crate::render_data::rgb([0, 255, 0])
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
        assert!(crate::tests::pane_has_glyph(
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

#[test]
fn agent_prompt_uses_host_hints_and_activity_keeps_the_twenty_latest_commands() {
    use crate::ui::views::AiAction;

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
    assert!(prompt.contains(r#""C:\Program Files\ScriptSaber.exe" ai-guide"#));
    assert!(prompt.contains("live --pipe editing-test ai <command>"));
    assert!(prompt.contains("diagnostics is empty"));
    assert!(prompt.contains("visually inspect PNGs"));
    assert!(prompt.ends_with("Request: 刃の色を変更"));
    assert!(!prompt.contains(".scriptsaber"));
    let prompt_area = app.layout(Pane::Main).slot(SlotId::AiPrompt);
    assert!(crate::tests::pane_has_glyph(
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

#[test]
fn file_menu_exports_the_current_saber_before_a_studio_tab_is_open() {
    let mut app = App::new().unwrap();
    assert!(app.studio.is_none());
    file_menu(&mut app, UiAction::ExportSession);
    let bytes = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    let exported = Session::restore(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(app.page, Page::Sabers);
    assert_eq!(exported.current(), session(&app).current());
    file_menu(&mut app, UiAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        &bytes,
    );
    assert_eq!(app.page, Page::Source);
    assert_eq!(exported.selected_step(), session(&app).selected_step());
    assert_eq!(exported.current(), session(&app).current());
}
