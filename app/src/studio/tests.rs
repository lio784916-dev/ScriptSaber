use super::*;
use crate::{
    FrameEvent, FrameNotification, HostKind, Viewport,
    editor::{FONT_SIZE, TEXT_ROW},
    settings::Language,
    tests::{
        assert_resolved_ui, assert_slanted_hit, click_on_pane, pane_control, tip_bounds, vr_app,
    },
    ui::views::{Page as WorkspacePage, UiAction as WorkspaceAction},
    ui::{Rect, UI_SOLID, rgba},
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

fn source_layout(app: &App, page: SourcePage) -> ResolvedLayout {
    assert_eq!(app.studio.as_ref().unwrap().page, page);
    app.layout(Pane::Main)
}

fn workspace_hit(app: &mut App, which: WorkspaceAction) {
    let rect = crate::tests::viewer_control(app, which);
    click(app, rect);
}

fn open_source(app: &mut App) {
    workspace_hit(app, WorkspaceAction::Page(WorkspacePage::Source));
}

fn hit(app: &mut App, which: StudioAction) {
    let layout = source_layout(app, app.studio.as_ref().unwrap().page);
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
fn source_controls_fit_both_subpages_at_supported_sizes() {
    for host in [HostKind::Desktop, HostKind::Web] {
        let mut app = App::new().unwrap();
        app.set_host(host);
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
                for page in [SourcePage::Edit, SourcePage::Share] {
                    hit(&mut app, StudioAction::Page(page));
                    let layout = source_layout(&app, page);
                    assert_resolved_ui(&app, &layout);
                    assert_slanted_hit(&layout, UiAction::Studio(StudioAction::Page(page)));
                    assert_slanted_hit(
                        &layout,
                        UiAction::Studio(StudioAction::Display(DisplayMode::Preview)),
                    );
                    let controls = layout.slot(SlotId::SourcePreviewControls);
                    for caption in [
                        language.text("Step execution", "ステップ実行"),
                        "<<",
                        "<",
                        ">",
                        ">>",
                    ] {
                        assert!(layout.labels().any(|(text, rect, ..)| {
                            text == caption && rect.intersect(controls) == rect
                        }));
                    }
                    if page == SourcePage::Edit {
                        assert!(layout.slot(SlotId::CodeEditor).height() >= TEXT_ROW * 8.0);
                    } else {
                        assert!(layout.slot(SlotId::FileInput).has_area());
                        assert!(layout.slot(SlotId::RequestInput).has_area());
                        let form = layout.slot(SlotId::SharePanel);
                        for caption in [
                            language.text("Save as", "保存するファイル名"),
                            language.text("AI request", "AI に相談する内容"),
                            language.text("Session sharing", "セッション共有"),
                        ] {
                            assert!(layout.labels().any(|(text, rect, ..)| {
                                text == caption && rect.intersect(form) == rect
                            }));
                        }
                    }
                    assert!(
                        layout.slot(SlotId::Preview).width() >= 400.0
                            && layout.slot(SlotId::Preview).height() >= 300.0
                    );
                    assert_eq!(
                        app.preview_scene().clip_rect,
                        layout.slot(SlotId::Preview).0
                    );
                    assert_eq!(app.preview_scene().mesh_count, 2);
                }
                workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
            }
        }
    }
}

#[test]
fn vr_source_controls_fit_both_subpages_and_use_pane_local_input() {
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
        for subpage in [SourcePage::Edit, SourcePage::Share] {
            studio_click(&mut app, Pane::Right, StudioAction::Page(subpage));
            for pane in [Pane::Main, Pane::Right] {
                let layout = studio_layout(&app, pane);
                assert_resolved_ui(&app, &layout);
                let mut studio_controls = 0;
                for region in &layout.hits {
                    let UiAction::Studio(action) = region.action else {
                        continue;
                    };
                    studio_controls += 1;
                    assert_eq!(
                        matches!(
                            action,
                            StudioAction::Display(_)
                                | StudioAction::StepStart
                                | StudioAction::StepBack
                                | StudioAction::StepNext
                                | StudioAction::StepEnd
                                | StudioAction::StepSource
                        ),
                        pane == Pane::Main
                    );
                }
                if pane == Pane::Main {
                    assert_eq!(studio_controls, 9);
                    assert_eq!(
                        app.preview_scene().clip_rect,
                        layout.slot(SlotId::Preview).0
                    );
                } else if subpage == SourcePage::Edit {
                    assert!(layout.slot(SlotId::CodeEditor).height() >= 6.0 * TEXT_ROW);
                }
            }
        }
    }

    studio_click(&mut app, Pane::Right, StudioAction::Page(SourcePage::Edit));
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
    for mode in [
        DisplayMode::Section,
        DisplayMode::Texture,
        DisplayMode::Material,
        DisplayMode::Preview,
    ] {
        studio_click(&mut app, Pane::Main, StudioAction::Display(mode));
        assert_eq!(app.studio.as_ref().unwrap().display_mode, mode);
    }
    let before = app.preview_mesh(0).unwrap().vertices[0].position;
    for event in [
        Input::Press([0.3, 0.5]),
        Input::Move([0.5, 0.5]),
        Input::Release([0.5, 0.5]),
    ] {
        app.push_input(Pane::Main, event).unwrap();
    }
    app.step(0.0).unwrap();
    assert_ne!(app.preview_mesh(0).unwrap().vertices[0].position, before);

    tab(&mut app, WorkspacePage::Adjustments);
    assert!(
        studio_layout(&app, Pane::Main)
            .hits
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
    studio_click(&mut app, Pane::Right, StudioAction::Revert);
    assert_eq!(session(&app).current(), original);
    assert!(!app.studio.as_ref().unwrap().dirty());

    studio_click(&mut app, Pane::Right, StudioAction::Page(SourcePage::Share));
    studio_click(&mut app, Pane::Right, StudioAction::File);
    let filename = format!("vr-{}", app.studio.as_ref().unwrap().file.text);
    right_input(
        &mut app,
        vec![Input::Key(Key::Home), Input::Text("vr-".into())],
    );
    studio_click(&mut app, Pane::Right, StudioAction::Page(SourcePage::Edit));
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
fn material_mode_inspects_static_step_and_caret_values_on_one_sphere() {
    use scriptsaber_core::{BladeColor, build_sphere};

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
    let source = include_str!("../../../examples/etched-saber.scriptsaber");
    command(&mut app, "open", source);
    let mode = command(&mut app, "view material", "");
    assert_eq!(mode["displayMode"], "material");
    assert_eq!(
        app.studio.as_ref().unwrap().status()["displayMode"],
        "material"
    );

    let first = session(&app).inspected_material().unwrap().clone();
    assert_eq!(&*first.name, "etchedSteel");
    assert_eq!(first.value.metallic, 0.2);
    assert_eq!(first.value.roughness, 0.4);
    assert_eq!(first.value.fresnel, 0.08);
    assert_eq!(first.value.emission, 1.0);
    assert!(first.value.lighting_enabled);
    assert!(first.value.texture.is_some() && first.value.normal_map.is_some());
    let scene = app.preview_scene();
    assert_eq!(scene.mesh_count, 1);
    assert_eq!(scene.visible, 1);
    assert_eq!(scene.center_m, [0.0; 3]);
    assert_eq!(scene.trail_count, 0);
    let mesh = app.preview_mesh(0).unwrap();
    let sphere = build_sphere(0.05);
    assert_eq!(mesh.indices, sphere.indices);
    for (index, vertex) in mesh.vertices.iter().enumerate() {
        assert_eq!(vertex.position, sphere.positions[index]);
        assert_eq!(vertex.normal, sphere.normals[index]);
        assert_eq!(vertex.uv, sphere.uvs[index]);
    }
    assert_eq!(mesh.material, first.value.into());
    assert!(app.preview_mesh(1).is_none());

    let seek = |app: &mut App, token: &str| {
        let byte = source.find(token).unwrap();
        app.studio
            .as_mut()
            .unwrap()
            .session
            .move_cursor_byte(byte - 1);
        input(app, [Input::Key(Key::Right)]);
    };
    seek(&mut app, "let handle");
    assert_eq!(app.preview_mesh(0).unwrap().name, "wrappedGrip");
    seek(&mut app, "let rib =");
    let material = session(&app).inspected_material().unwrap();
    assert_eq!(&*material.name, "blade.rib");
    assert_eq!(material.value.emission, 1.5);
    assert_eq!(
        material.value.color,
        BladeColor::FixedSrgb([0x27, 0x5d, 0x88])
    );
    assert_eq!(app.preview_mesh(0).unwrap().material, material.value.into());

    let step = session(&app)
        .steps()
        .entries()
        .find(|step| step["operation"] == "normalMap")
        .unwrap()["stop"]
        .as_u64()
        .unwrap();
    command(&mut app, &format!("step {step}"), "");
    let studio = app.studio.as_ref().unwrap();
    assert_eq!(studio.display_mode, DisplayMode::Material);
    assert_eq!(studio.session.inspected_material(), Some(&first));
    assert_eq!(app.preview_mesh(0).unwrap().material, first.value.into());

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

    command(&mut app, "open", SECTION);
    command(&mut app, "view material", "");
    assert!(session(&app).inspected_material().is_none());
    assert_eq!(app.preview_scene().mesh_count, 0);
    assert_eq!(app.preview_scene().visible, 0);
}

#[test]
fn texture_steps_and_caret_choose_the_inspected_texture() {
    use scriptsaber_core::{ColorTexture, TextureValue};

    let mut app = App::new().unwrap();
    let source = include_str!("../../../examples/etched-saber.scriptsaber").replace(
        "let wrappedGrip",
        "let alias = wrapStripes\nlet wrappedGrip",
    );
    open_source(&mut app);
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(source.clone())],
    );

    hit(&mut app, StudioAction::StepEnd);
    let with_caret = |app: &mut App, text: &str| {
        app.studio
            .as_mut()
            .unwrap()
            .session
            .move_cursor_byte(source.find(text).unwrap() + 4);
    };
    let inspected = |app: &App| {
        session(app)
            .inspected_texture()
            .map(|(name, value)| (name.to_owned(), value))
    };
    let mode = |app: &App| app.studio.as_ref().unwrap().display_mode;
    with_caret(&mut app, "// Etched");
    hit(&mut app, StudioAction::Display(DisplayMode::Texture));
    assert_eq!(mode(&app), DisplayMode::Texture);
    assert_eq!(app.preview_scene().visible, 0);
    assert_eq!(inspected(&app).unwrap().0, "grain");
    for (caret, name) in [
        ("let alias", "alias"),
        (".texture(wrapStripes)", "wrapStripes"),
        ("let handle", "wrapStripes"),
    ] {
        with_caret(&mut app, caret);
        assert_eq!(inspected(&app).unwrap().0, name, "{caret}");
    }
    assert!(matches!(
        inspected(&app).unwrap().1,
        TextureValue::Color(ColorTexture::Stripes(_))
    ));
    with_caret(&mut app, ".normalMap(grain");
    let (name, value) = inspected(&app).unwrap();
    assert_eq!(name, "etchedSteel");
    assert!(matches!(value, TextureValue::Normal(_)));
    with_caret(&mut app, "let handle");

    hit(&mut app, StudioAction::StepStart);
    assert_eq!(mode(&app), DisplayMode::Preview);
    for (preceding_material_steps, operation, target) in [
        (0, "noise", "grain"),
        (5, "range", "etchedSteel"),
        (1, "toNormal", "etchedSteel"),
        (1, "stripes", "wrapStripes"),
    ] {
        for _ in 0..preceding_material_steps {
            hit(&mut app, StudioAction::StepNext);
            assert_eq!(mode(&app), DisplayMode::Material);
        }
        hit(&mut app, StudioAction::StepNext);
        assert_eq!(mode(&app), DisplayMode::Texture);
        assert_eq!(
            session(&app).selected_operation().unwrap().operation,
            operation
        );
        let (name, value) = inspected(&app).unwrap();
        assert_eq!(name, target);
        assert_eq!(Some((&*name, value)), session(&app).step_texture());
        hit(&mut app, StudioAction::Display(DisplayMode::Preview));
        assert_eq!(mode(&app), DisplayMode::Preview);
    }
    for _ in 0..3 {
        hit(&mut app, StudioAction::StepNext);
        assert_eq!(mode(&app), DisplayMode::Material);
    }
    hit(&mut app, StudioAction::StepNext);
    assert_eq!(mode(&app), DisplayMode::Preview);
    hit(&mut app, StudioAction::StepNext);
    hit(&mut app, StudioAction::StepNext);
    assert_eq!(mode(&app), DisplayMode::Section);

    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(SECTION.into())],
    );
    hit(&mut app, StudioAction::StepEnd);
    hit(&mut app, StudioAction::Display(DisplayMode::Texture));
    assert_eq!(inspected(&app), None);
}

#[test]
fn source_and_diagnostics_share_painted_positions_with_pointer_input() {
    use scriptsaber_core::analysis::AnalysisDiagnostic;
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
            let layout = source_layout(&app, SourcePage::Edit);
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
    let layout = source_layout(&app, SourcePage::Edit);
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
    assert_eq!(completion_state(&app), (3, None));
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
    assert_eq!(completion_state(&app), (3, None));
    input(&mut app, [Input::Key(Key::Undo)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Undo)]);
    assert_eq!(completion_state(&app), (3, None));
    input(&mut app, [Input::Key(Key::Redo)]);
    assert_eq!(completion_state(&app), (0, None));
    input(&mut app, [Input::Key(Key::Redo)]);
    assert_eq!(completion_state(&app), (3, None));

    set_caret(&mut app);
    input(
        &mut app,
        [Input::Key(Key::Backspace), Input::Text(".".into())],
    );
    assert_eq!(completion_state(&app), (3, Some(0)));
    assert_eq!(
        hints(&app, Language::En, HostKind::Desktop),
        ["↑↓ Select", "Enter/Tab Accept", "Esc Back to text"]
    );
    assert_eq!(
        hints(&app, Language::Ja, HostKind::Vr),
        ["↑↓ 選択", "Enter/Tab 確定", "Esc 本文へ"]
    );
    assert_eq!(app.studio.as_ref().unwrap().source.detail_scroll, 0.0);
    input(&mut app, [Input::Key(Key::Down), Input::Key(Key::Down)]);
    assert_eq!(completion_state(&app), (3, Some(2)));
    assert!(app.studio.as_ref().unwrap().source.detail_scroll > 0.0);
    input(&mut app, [Input::Key(Key::Up)]);
    assert_eq!(completion_state(&app), (3, Some(1)));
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
    assert_eq!(completion_state(&app), (3, Some(0)));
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
        let layout = source_layout(&app, SourcePage::Edit);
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
    let layout = source_layout(&app, SourcePage::Edit);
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
    let layout = source_layout(&app, SourcePage::Edit);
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

    let assert_operation = |app: &App, name: &str, section: bool, scope: SourcePage| {
        let studio = app.studio.as_ref().unwrap();
        let operation = studio.session.selected_operation().unwrap();
        assert_eq!(operation.operation, name, "{}", studio.session.status());
        let mode = if section {
            DisplayMode::Section
        } else {
            DisplayMode::Preview
        };
        assert_eq!(studio.display_mode, mode);
        assert_eq!(studio.page, scope);
        let layout = source_layout(app, scope);
        assert_eq!(
            app.preview_scene().visible,
            u32::from(!section && layout.slot(SlotId::Preview).height() > 0.0)
        );
        if scope == SourcePage::Edit {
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
    assert_eq!(studio.display_mode, DisplayMode::Preview);
    let code = source_layout(&app, SourcePage::Edit).slot(SlotId::CodeEditor);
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
    assert_operation(&app, "path2", true, SourcePage::Edit);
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
    hit(&mut app, StudioAction::Display(DisplayMode::Preview));
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode,
        DisplayMode::Preview
    );
    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "lineTo", true, SourcePage::Edit);

    hit(&mut app, StudioAction::StepEnd);
    assert_operation(&app, "let", false, SourcePage::Edit);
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
        assert_operation(&app, name, section, SourcePage::Edit);
    }
    let invalid = format!("blade {{\n    delete missing\n}}\n{gap}");
    input(&mut app, [Input::Key(Key::SelectAll), Input::Text(invalid)]);
    assert!(session(&app).selected_step().2);
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(app.studio.as_ref().unwrap().source.scroll, 0.0);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode,
        DisplayMode::Preview
    );

    input(&mut app, [Input::Key(Key::SelectAll), Input::Text(text)]);
    hit(&mut app, StudioAction::Page(SourcePage::Share));
    hit(&mut app, StudioAction::StepStart);
    hit(&mut app, StudioAction::StepNext);
    assert_operation(&app, "path2", true, SourcePage::Share);
    hit(&mut app, StudioAction::StepEnd);
    assert_operation(&app, "let", false, SourcePage::Share);
    hit(&mut app, StudioAction::StepSource);
    assert_operation(&app, "let", false, SourcePage::Edit);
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
        app.studio.as_ref().unwrap().display_mode,
        DisplayMode::Section
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 30);

    let code = source_layout(&app, SourcePage::Edit).slot(SlotId::CodeEditor);
    let point = [
        (source::text_left(code) + 4.0) / app.views[Pane::Main as usize].width,
        (code.bottom() - TEXT_ROW * 0.5) / app.views[Pane::Main as usize].height,
    ];
    input(&mut app, [Input::Press(point), Input::Release(point)]);
    assert_eq!(session(&app).status()["cursor"]["line"], 22);

    hit(&mut app, StudioAction::StepEnd);
    assert_eq!(
        app.studio.as_ref().unwrap().display_mode,
        DisplayMode::Preview
    );
    assert_eq!(session(&app).status()["cursor"]["line"], 22);
}

#[test]
fn swing_controls_play_from_upright_and_stop_the_preview() {
    use crate::authoring::TempoChange::{Faster, Slower};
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
    use crate::authoring::TempoChange::{Faster, Slower};
    let mut app = App::new().unwrap();
    open_source(&mut app);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Faster));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    hit(&mut app, StudioAction::Page(SourcePage::Share));
    hit(&mut app, StudioAction::CopySession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    hit(&mut app, StudioAction::Page(SourcePage::Edit));
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    complete(&mut app, ActionKind::SaveState, IoResult::Success, &[]);
    workspace_hit(&mut app, WorkspaceAction::Tempo(Slower));
    hit(&mut app, StudioAction::Page(SourcePage::Share));
    hit(&mut app, StudioAction::ImportSession);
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
    use crate::authoring::TempoChange::{Faster, Slower};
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
    hit(&mut app, StudioAction::Page(SourcePage::Share));
    hit(&mut app, StudioAction::CopySession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    app.step(0.5).unwrap();
    assert_eq!(color(&app), base);
    hit(&mut app, StudioAction::ImportSession);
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
    hit(&mut app, StudioAction::Page(SourcePage::Edit));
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
    hit(&mut app, StudioAction::Display(DisplayMode::Section));
    let studio = app.studio.as_ref().unwrap();
    let layout = source_layout(&app, studio.page);
    let section = studio.session.scene().section.as_ref().unwrap();
    let [x, y] =
        Plane::new(layout.slot(SlotId::Preview), section).screen(section.handles[0].position_m);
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
fn compact_studio_shares_validated_state_and_applies_a_saved_builtin_copy_on_success() {
    let mut app = App::new().unwrap();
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
    hit(&mut app, StudioAction::Page(SourcePage::Share));
    hit(&mut app, StudioAction::CopyCommandPrompt);
    let prompt = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    let prompt = std::str::from_utf8(&prompt).unwrap();
    assert!(prompt.contains(".onFrame { self.color("));
    assert!(prompt.contains(&format!("Source byte length is {}", source.len())));
    hit(&mut app, StudioAction::CopySession);
    let snapshot = complete(&mut app, ActionKind::WriteClipboard, IoResult::Success, &[]);
    hit(&mut app, StudioAction::ImportSession);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        b"invalid TOML",
    );
    assert_eq!(app.studio.as_ref().unwrap().session.current(), source);
    hit(&mut app, StudioAction::PasteSource);
    complete(
        &mut app,
        ActionKind::ReadClipboard,
        IoResult::Success,
        SECTION.as_bytes(),
    );
    hit(&mut app, StudioAction::Page(SourcePage::Share));
    hit(&mut app, StudioAction::ImportSession);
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
        StudioAction::Page(SourcePage::Edit),
        StudioAction::Page(SourcePage::Share),
        StudioAction::Display(DisplayMode::Preview),
        StudioAction::Display(DisplayMode::Section),
        StudioAction::Display(DisplayMode::Texture),
        StudioAction::Display(DisplayMode::Material),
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
    assert_eq!(app.active_saber(FrameHand::Right).mesh_count, 1);
    complete(
        &mut app,
        ActionKind::SaveSource,
        IoResult::Failed,
        b"write failed",
    );
    assert_eq!(app.studio.as_ref().unwrap().session.current(), source);
    assert_eq!(app.active_saber(FrameHand::Right).mesh_count, 1);
    hit(&mut app, StudioAction::Save);
    let payload = complete(&mut app, ActionKind::SaveSource, IoResult::Success, &[]);
    let saved: Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(saved["source"], source);
    assert_eq!(app.page, WorkspacePage::Source);
    assert!(!app.studio.as_ref().unwrap().dirty());
    assert_eq!(app.settings.selected, saved["id"].as_str().unwrap());
    assert_eq!(app.active_saber(FrameHand::Right).mesh_count, 1);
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
    app.select_source("builtin/etched-blade").unwrap();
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
    open_source(&mut app);
    let original = session(&app).current_source();
    let edited = format!("// unsaved work draft\n{original}");
    input(
        &mut app,
        [Input::Key(Key::SelectAll), Input::Text(edited.clone())],
    );
    workspace_hit(&mut app, WorkspaceAction::NewSource);
    assert_ne!(session(&app).current(), edited);
    assert!(app.studio.as_ref().unwrap().origin.is_empty());
    assert!(app.next_action().is_none());

    workspace_hit(&mut app, WorkspaceAction::Page(WorkspacePage::Sabers));
    let layout = app.layout(Pane::Main);
    let index = app.catalog.index(crate::catalog::DEFAULT_SOURCE).unwrap();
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
    hit(&mut app, StudioAction::Display(DisplayMode::Section));
    let code = source_layout(&app, SourcePage::Edit).slot(SlotId::CodeEditor);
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
        app.studio.as_ref().unwrap().display_mode,
        DisplayMode::Section
    );
    assert!(session(&app).scene().section.is_some());
}

#[test]
fn studio_fits_both_hands_and_rotates_in_saber_space_during_playback() {
    use crate::{
        authoring::{
            Rotation,
            TempoChange::{Faster, Slower},
        },
        tests::{assert_preview_fits, framing, preview_point},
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
    use crate::ui::theme::THEME;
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
