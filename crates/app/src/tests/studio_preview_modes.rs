use super::super::*;
use super::studio_support::{SECTION, click, hit, input, reply, session, source_layout};
use scriptsaber_ui::painter::Rect;
use scriptsaber_views::DisplayMode;
use scriptsaber_views::StudioAction;
use serde_json::Value;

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
        scriptsaber_preview::material_info(first.value)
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
        assert_eq!(studio.display_mode_for_test(), automatic, "{operation}");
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
    let mode = |app: &App| app.studio.as_ref().unwrap().display_mode_for_test();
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
    hit(&mut app, StudioAction::IsolateStep);
    assert_eq!(mode(&app), Preview);
    super::studio_support::workspace_hit(&mut app, UiAction::ResetPreviewView);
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
    assert!(!app.studio.as_ref().unwrap().has_capture_for_test());
    assert_eq!(mode(&app), Preview);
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
    assert!(app.studio.as_ref().unwrap().has_capture_for_test());
    assert_eq!(app.preview_mesh(0).unwrap().name, "blade.body");

    hit(&mut app, StudioAction::IsolateStep);
    assert_eq!(app.studio.as_ref().unwrap().status()["isolateStep"], true);
    assert!(!app.studio.as_ref().unwrap().has_capture_for_test());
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
