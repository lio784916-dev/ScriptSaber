use scriptsaber_authoring::{RenderHand, RenderMesh, Session, Swing};
use scriptsaber_model::{FrameEvaluationError, FrameEvent, FrameHand, FrameNotification};
use serde_json::json;

const ETCHED: &str = include_str!("../../lang/tests/fixtures/etched-saber.scriptsaber");

fn mesh<'a>(hand: &'a RenderHand<'_>, name: &str) -> &'a RenderMesh<'a> {
    hand.meshes
        .iter()
        .find(|mesh| mesh.mesh.name == name)
        .unwrap()
}

fn trial_cut(session: &mut Session, hand: FrameHand) {
    session
        .shoot(FrameNotification::Cut {
            kind: FrameEvent::NoteCut,
            hand,
        })
        .unwrap();
}

fn step(session: &mut Session, stop: usize) {
    session.step(Some(stop), |_| Ok(())).unwrap();
}

#[test]
fn etched_scene_exposes_mirrored_geometry_and_independent_frame_colors() {
    let source = ETCHED.replace("saber.speed / (8m / 1s)", "events.noteCut.count");
    let mut session = Session::new("etched.scriptsaber", source).unwrap();
    let end = session.steps().entries().count();
    step(&mut session, 21);
    let scene = session.render_scene();
    let body = mesh(&scene.hands[0], "blade.body");
    assert_eq!(
        body.mesh.material,
        scriptsaber_model::MeshMaterial::default()
    );
    assert_eq!(body.provenance.len(), 1);
    assert_eq!(scene.highlight.unwrap().step.operation, "extrude");

    step(&mut session, end);
    let mut settings = *session.view_settings();
    trial_cut(&mut session, FrameHand::Right);
    settings.right.visible = false;
    session.set_view_settings(settings).unwrap();
    let scene = session.render_scene();
    let [left, right] = &scene.hands;
    let left_body = mesh(left, "blade.body");
    let right_body = mesh(right, "blade.body");
    assert_mirrored(left_body, right_body);
    assert_eq!(left_body.mesh.material, right_body.mesh.material);
    assert_eq!(left_body.base_color_srgb, [0x28, 0x63, 0xad]);
    assert_eq!(left_body.frame_color_srgb, Some([0x28, 0x63, 0xad]));
    assert_eq!(right_body.frame_color_srgb, Some([0x52, 0xf4, 0xff]));
    assert_eq!(right_body.color_srgb(), [0x52, 0xf4, 0xff]);
    let left_rib = mesh(left, "blade.rib");
    let right_rib = mesh(right, "blade.rib");
    assert_mirrored(left_rib, right_rib);
    assert_eq!(left_rib.base_color_srgb, [0x27, 0x5d, 0x88]);
    assert_eq!(left_rib.frame_color_srgb, Some([0x27, 0x5d, 0x88]));
    assert_eq!(right_rib.color_srgb(), [0x80, 0xe8, 0xf2]);
    assert_eq!(right_rib.mesh.material.emission, 1.5);
    assert_eq!(left_rib.mesh.positions_m.len(), left_rib.mesh.normals.len());
    assert_eq!(left_rib.mesh.positions_m.len(), left_rib.mesh.uvs.len());
    assert!(!right.pose.visible);

    let json = scene.to_json();
    let right_meshes = json["hands"]["right"]["meshes"].as_array().unwrap();
    let body = right_meshes
        .iter()
        .find(|mesh| mesh["name"] == "blade.body")
        .unwrap();
    assert_eq!(body["frameColorSrgb"], json!([0x52, 0xf4, 0xff]));
    assert_eq!(body["material"]["texture"]["kind"], "noise");
    assert_eq!(body["material"]["texture"]["seed"], 7);
    assert_eq!(body["material"]["normalMap"]["seed"], 7);
    assert_eq!(body["material"]["unlit"], false);
    assert_eq!(body["material"]["roughness"], json!(0.4_f32));
    assert_eq!(body["material"]["bloom"], json!(0.0));
    let rib = right_meshes
        .iter()
        .find(|mesh| mesh["name"] == "blade.rib")
        .unwrap();
    assert_eq!(rib["frameColorSrgb"], json!([0x80, 0xe8, 0xf2]));
    assert_eq!(rib["material"]["baseColorSrgb"], json!([0x27, 0x5d, 0x88]));
    assert_eq!(rib["material"]["emission"], 1.5);
    assert_eq!(rib["material"]["normalMap"], body["material"]["normalMap"]);
    let handle = right_meshes
        .iter()
        .find(|mesh| mesh["name"] == "grip.handle")
        .unwrap();
    assert_eq!(handle["material"]["texture"]["kind"], "stripes");
    assert_eq!(handle["material"]["texture"]["axis"], "v");
    assert_eq!(handle["material"]["texture"]["repeat"], 12);
    assert_eq!(handle["frameColorSrgb"], json!(null));
}

fn assert_mirrored(left: &RenderMesh<'_>, right: &RenderMesh<'_>) {
    assert_eq!(left.mesh.uvs, right.mesh.uvs);
    for (a, b) in left.mesh.positions_m.iter().zip(&right.mesh.positions_m) {
        assert_eq!(*a, [-b[0], b[1], b[2]]);
    }
    for (a, b) in left.mesh.normals.iter().zip(&right.mesh.normals) {
        assert_eq!(*a, [-b[0], b[1], b[2]]);
    }
    for (left, &[a, b, c]) in left
        .mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .zip(right.mesh.indices.as_chunks::<3>().0)
    {
        assert_eq!(*left, [a, c, b]);
    }
}

#[test]
fn asymmetric_rotated_mesh_keeps_mirrored_geometry_across_frames() {
    let text = "blade { let tip = cone(2mm, 30mm, segments = 8)
        .move(radius = 20mm, angle = 0deg)
        .rotate(y = 40deg, pivot = center)
        .scale(x = 2) }";
    let mut session = Session::new("asymmetric.scriptsaber", text).unwrap();
    step(&mut session, 2);
    let apex = 9;
    let translated = mesh(&session.render_scene().hands[1], "blade.tip")
        .mesh
        .positions_m[apex];
    assert_eq!(translated, [0.020, 0.0, 0.015]);
    step(&mut session, 3);
    let rotated = mesh(&session.render_scene().hands[1], "blade.tip")
        .mesh
        .positions_m[apex];
    assert!(rotated[0] > translated[0]);
    assert!(rotated[2] < translated[2]);
    let stop = session.steps().entries().count();
    step(&mut session, stop);
    let scene = session.render_scene();
    let left = mesh(&scene.hands[0], "blade.tip");
    let right = mesh(&scene.hands[1], "blade.tip");
    assert!(right.mesh.positions_m.iter().all(|p| p[0] > 0.0));
    assert_eq!(right.mesh.positions_m.len(), 26);
    assert_eq!(right.mesh.indices.len(), 48);
    assert_eq!(
        right.mesh.positions_m[apex],
        [2.0 * rotated[0], rotated[1], rotated[2]]
    );
    assert_mirrored(left, right);
    let left_ptr = left.mesh as *const _;
    drop(scene);
    let mut settings = *session.view_settings();
    settings.swing = Swing::playing(120.0, 0.5).unwrap();
    session.set_view_settings(settings).unwrap();
    let scene = session.render_scene();
    assert_eq!(
        left_ptr,
        mesh(&scene.hands[0], "blade.tip").mesh as *const _
    );
}

#[test]
fn frame_updates_follow_surviving_qualified_mesh_lifetimes() {
    let text = include_str!("fixtures/reused-mesh.scriptsaber");
    let mut session = Session::new("lifetime.scriptsaber", text).unwrap();
    assert!(session.render_scene().hands[0].meshes.is_empty());
    step(&mut session, 2);
    let scene = session.render_scene();
    let original = mesh(&scene.hands[0], "blade.rib");
    assert_eq!(original.frame_color_srgb, None);
    assert_eq!(original.color_srgb(), [0x77; 3]);
    assert_eq!(
        original
            .provenance
            .iter()
            .map(|op| op.stop)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    step(&mut session, 3);
    assert!(session.render_scene().hands[0].meshes.is_empty());
    step(&mut session, 5);
    let scene = session.render_scene();
    assert_eq!(
        mesh(&scene.hands[0], "blade.rib").frame_color_srgb,
        Some([0x33, 0x44, 0x55])
    );
    assert_eq!(
        mesh(&scene.hands[0], "grip.rib").frame_color_srgb,
        Some([0x66, 0x77, 0x88])
    );
    assert_eq!(mesh(&scene.hands[0], "blade.rib").provenance[0].stop, 4);

    session.replace("blade { delete missing }").unwrap();
    let old_scene = session.render_scene();
    assert!(old_scene.source.stale);
    assert_eq!(old_scene.source.displayed_revision, 1);
    assert_eq!(old_scene.evaluation_stopped.unwrap().revision, 2);
    assert_eq!(
        mesh(&old_scene.hands[0], "blade.rib").frame_color_srgb,
        Some([0x33, 0x44, 0x55])
    );
}

#[test]
fn lathe_provenance_stops_before_an_intervening_path() {
    let source = "blade {
        let profile = path2(1mm, 0mm).lineTo(2mm, 10mm)
        let other = path2(3mm, 0mm).lineTo(4mm, 10mm)
        let body = profile.lathe()
    } grip {} trail {}";
    let mut session = Session::new("lathe.scriptsaber", source).unwrap();
    step(&mut session, 5);
    let scene = session.render_scene();
    assert_eq!(
        scene
            .section_provenance
            .iter()
            .map(|op| op.stop)
            .collect::<Vec<_>>(),
        [1, 2]
    );
}

#[test]
fn section_provenance_excludes_operations_from_a_deleted_mesh_with_the_same_name() {
    let source = "blade {
        let p = box(2mm, 2mm, 20mm)
        delete p
        let p = path2(0mm, 0mm).lineTo(2mm, 0mm).lineTo(0mm, 2mm).close()
        let body = p.extrude(20mm)
    }";
    let mut session = Session::new("reused-name.scriptsaber", source).unwrap();
    let operations = ["path2", "lineTo", "lineTo", "close"];
    for (stop, expected) in [(4, &operations[..2]), (6, &operations[..])] {
        step(&mut session, stop);
        let scene = session.render_scene();
        assert_eq!(scene.highlight.unwrap().step.target.as_ref(), "blade.p");
        assert_eq!(
            scene
                .section_provenance
                .iter()
                .map(|operation| operation.step.operation.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        let output = scene.to_json();
        let provenance = output["section"]["provenance"].as_array().unwrap();
        assert_eq!(provenance.len(), expected.len());
        assert_eq!(provenance[0]["stop"], 3);
    }
}

#[test]
fn an_arithmetic_failure_falls_back_for_only_the_affected_hand() {
    let divisor = format!("0.{}1", "0".repeat(299));
    let source = format!(
        "blade {{ let rib = box(2mm, 2mm, 20mm).color(#777777).onFrame {{
            self.color(#112233)
            let t = events.noteCut.count / {divisor} / 0.00000000000000000001
            self.color(mix(#000000, #FFFFFF, t))
        }} }}
        grip {{}}
        trail {{}}"
    );
    let mut session = Session::new("overflow.scriptsaber", source.as_str()).unwrap();
    trial_cut(&mut session, FrameHand::Left);
    step(&mut session, 2);
    let scene = session.render_scene();
    let [left, right] = &scene.hands;
    assert_eq!(
        left.frame_error,
        Some(FrameEvaluationError::UnrepresentableNumber)
    );
    assert_eq!(left.meshes[0].color_srgb(), [0x77; 3]);
    assert_eq!(right.frame_error, None);
    assert_eq!(right.meshes[0].color_srgb(), [0; 3]);
}

#[test]
fn control_ranges_and_highlight_follow_the_displayed_revision() {
    let source = ETCHED.replace("saber.speed / (8m / 1s)", "events.noteCut.count");
    let mut session = Session::new("etched.scriptsaber", source).unwrap();
    step(&mut session, 18);
    let mut key = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
    session.preview_drag(&mut key, [Some(-12.5), None]).unwrap();
    let draft = session.render_scene();
    assert_eq!(draft.source.current_revision, 1);
    assert_eq!(draft.source.draft_revision, Some(2));
    assert_eq!(draft.source.displayed_revision, 2);
    assert_eq!(draft.highlight.unwrap().revision, 2);
    assert_eq!(draft.section.unwrap().handles[1].position_m[0], -0.0125);
    let draft_json = draft.to_json();
    assert_eq!(draft_json["highlight"]["callSpan"]["revision"], 2);
    let control = &draft_json["section"]["controls"][1];
    assert_eq!(control["revision"], 2);
    assert_eq!(control["positionMm"], json!([-12.5, 8.0]));
    assert_eq!(control["coordinates"][0]["unit"], "mm");
    assert_eq!(control["readOnly"], false);

    session.cancel_edit(key).unwrap();
    session.replace("blade { delete missing }").unwrap();
    let stale = session.render_scene();
    assert!(stale.source.stale);
    assert_eq!(stale.source.cursor_byte_offset, None);
    assert_eq!(stale.section.unwrap().handles[1].position_m[0], -0.015);
    let stale_json = stale.to_json();
    assert_eq!(stale_json["highlight"]["callSpan"]["revision"], 1);
    assert_eq!(stale_json["section"]["controls"][1]["readOnly"], true);
    assert_eq!(stale_json["evaluationStopped"]["revision"], 3);
}

#[test]
fn restores_three_distinct_sources_and_resumes_the_current_source_after_repair() {
    let mut original = Session::new("etched.scriptsaber", ETCHED).unwrap();
    step(&mut original, 18);
    let mut key = original.begin_drag(1, 1, 18, 18, "control1").unwrap();
    original
        .preview_drag(&mut key, [Some(-12.0), None])
        .unwrap();
    original.commit_edit(key).unwrap();
    let displayed = ETCHED.replacen("-15mm", "-12mm", 1);
    assert_eq!(original.current(), displayed);
    let current = displayed.replacen("box(40mm", "box(0mm", 1);
    original.replace(current.as_str()).unwrap();
    original.move_cursor(1, 7).unwrap();
    let status_before = original.status();
    let before = original.render_scene().to_json();
    let snapshot = original.snapshot().unwrap();
    let state: toml::Table = snapshot.parse().unwrap();
    let sources = state["sources"].as_table().unwrap();
    assert_eq!(sources.len(), 3);
    assert_eq!(sources["source_1"].as_str(), Some(ETCHED));
    assert_eq!(sources["source_2"].as_str(), Some(current.as_str()));
    assert_eq!(sources["source_3"].as_str(), Some(displayed.as_str()));
    assert_eq!(state["document"]["saved"].as_str(), Some("source_1"));
    assert_eq!(state["document"]["current"].as_str(), Some("source_2"));
    assert_eq!(
        state["execution"]["displayed_source"].as_str(),
        Some("source_3")
    );
    assert_eq!(
        state["execution"]["requested"]["source"].as_str(),
        Some("source_3")
    );

    let mut restored = Session::restore(&snapshot).unwrap();
    assert_eq!(restored.current(), current);
    assert_eq!(restored.snapshot().unwrap(), snapshot);
    assert_eq!(restored.status()["cursor"], status_before["cursor"]);
    assert_eq!(restored.status()["dirty"], true);
    assert!(restored.undo(1).is_err());
    assert!(restored.redo(1).is_err());
    assert_eq!(
        restored.diagnostics()["diagnostics"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let stop = restored.displayed_stop();
    let old = stop["revision"].as_u64().unwrap();
    assert_ne!(old, 1);
    assert_eq!(stop["stop"], 18);
    assert_eq!(stop["stale"], true);
    assert_eq!(stop["requestedRevision"], old);
    let restored_scene = restored.render_scene().to_json();
    let halted_at = &restored_scene["evaluationStopped"]["operation"];
    let original_halt = &before["evaluationStopped"]["operation"];
    assert_eq!(halted_at["name"], original_halt["name"]);
    assert_eq!(halted_at["target"], original_halt["target"]);
    for endpoint in ["start", "end"] {
        assert_eq!(
            halted_at["nameRange"][endpoint],
            original_halt["nameRange"][endpoint]
        );
    }
    assert_eq!(halted_at["nameRange"]["revision"], 1);
    let control1 = 1;
    let control = &restored_scene["section"]["controls"][control1];
    assert_eq!(control["role"], "control1");
    assert_eq!(control["positionMm"], json!([-12.0, 8.0]));
    assert_eq!(control["readOnly"], true);
    assert!(restored.begin_drag(1, old, 18, 18, "control1").is_err());

    for session in [&mut original, &mut restored] {
        session
            .step(None, |reply| {
                assert_eq!(reply["stop"], 19);
                assert_eq!(reply["stale"], true);
                assert_eq!(reply["call"]["operation"], "lineTo");
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(restored.scene(), original.scene());

    restored.replace(displayed.as_str()).unwrap();
    let repaired = restored.displayed_stop();
    assert_ne!(repaired["revision"], old);
    assert_ne!(repaired["revision"], 1);
    assert_eq!(repaired["stop"], 18);
    assert!(repaired["stale"].as_bool().is_none_or(|stale| !stale));
    assert!(repaired["evaluationStopped"].is_null());
    assert_eq!(restored.current(), displayed);
    assert_eq!(restored.status()["dirty"], true);
    let repaired_scene = restored.render_scene().to_json();
    let control = &repaired_scene["section"]["controls"][control1];
    assert_eq!(control["positionMm"], json!([-12.0, 8.0]));
    assert_eq!(control["readOnly"], false);
}
