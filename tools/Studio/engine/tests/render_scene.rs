use scriptsaber_core::FrameEvaluationError;
use serde_json::json;
use studio_engine::{RenderHand, RenderMesh, Session};

const ETCHED: &str = include_str!("../../../../examples/design/etched-saber.scriptsaber");

fn mesh<'a>(hand: &'a RenderHand<'_>, name: &str) -> &'a RenderMesh<'a> {
    hand.meshes
        .iter()
        .find(|mesh| mesh.mesh.name == name)
        .unwrap()
}

fn step(session: &mut Session, stop: usize) {
    session.step(Some(stop), |_| Ok(())).unwrap();
}

#[test]
fn etched_scene_exposes_shared_geometry_and_independent_frame_colors() {
    let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
    let end = session.steps().entries().count();
    step(&mut session, 7);
    let scene = session.render_scene();
    let body = mesh(&scene.hands[0], "blade.body");
    assert!(body.mesh.surface.is_none());
    assert_eq!(body.provenance.len(), 1);
    assert_eq!(scene.highlight.unwrap().step.operation, "extrude");

    step(&mut session, end);
    let mut settings = *session.view_settings();
    settings.right.speed_mps = 8.0;
    settings.right.visible = false;
    session.set_view_settings(settings).unwrap();
    let scene = session.render_scene();
    let body = mesh(&scene.hands[1], "blade.body");
    assert_eq!(body.color_srgb(), [0x28, 0x63, 0xad]);
    assert_eq!(body.frame_color_srgb, None);
    assert_eq!(mesh(&scene.hands[1], "blade.rib").frame_color_srgb, None);

    settings.frame_enabled = true;
    session.set_view_settings(settings).unwrap();
    let scene = session.render_scene();
    let [left, right] = &scene.hands;
    let left_body = mesh(left, "blade.body");
    let right_body = mesh(right, "blade.body");
    assert!(std::ptr::eq(left_body.mesh, right_body.mesh));
    assert_eq!(left_body.base_color_srgb, [0x28, 0x63, 0xad]);
    assert_eq!(left_body.frame_color_srgb, Some([0x28, 0x63, 0xad]));
    assert_eq!(right_body.frame_color_srgb, Some([0x52, 0xf4, 0xff]));
    assert_eq!(right_body.color_srgb(), [0x52, 0xf4, 0xff]);
    let left_rib = mesh(left, "blade.rib");
    let right_rib = mesh(right, "blade.rib");
    assert!(std::ptr::eq(left_rib.mesh, right_rib.mesh));
    assert_eq!(left_rib.base_color_srgb, [0x27, 0x5d, 0x88]);
    assert_eq!(left_rib.frame_color_srgb, Some([0x27, 0x5d, 0x88]));
    assert_eq!(right_rib.color_srgb(), [0x80, 0xe8, 0xf2]);
    assert_eq!(right_rib.mesh.material.emission, 1.5);
    assert_eq!(left_rib.mesh.positions_m.len(), left_rib.mesh.normals.len());
    assert_eq!(left_rib.mesh.positions_m.len(), left_rib.mesh.uvs.len());
    assert!(!right.pose.visible);
    assert_eq!(scene.camera, settings.camera);

    let json = scene.to_json();
    let right_meshes = json["hands"]["right"]["meshes"].as_array().unwrap();
    let body = right_meshes
        .iter()
        .find(|mesh| mesh["name"] == "blade.body")
        .unwrap();
    assert_eq!(body["frameColorSrgb"], json!([0x52, 0xf4, 0xff]));
    assert_eq!(body["surface"]["texture"]["kind"], "noise");
    assert_eq!(body["surface"]["texture"]["seed"], 7);
    assert_eq!(body["surface"]["normalMap"]["seed"], 7);
    assert_eq!(
        body["surface"]["matcap"]["lights"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let rib = right_meshes
        .iter()
        .find(|mesh| mesh["name"] == "blade.rib")
        .unwrap();
    assert_eq!(rib["frameColorSrgb"], json!([0x80, 0xe8, 0xf2]));
    assert_eq!(rib["surface"], body["surface"]);
    let handle = right_meshes
        .iter()
        .find(|mesh| mesh["name"] == "grip.handle")
        .unwrap();
    assert_eq!(handle["surface"]["texture"]["kind"], "stripes");
    assert_eq!(handle["surface"]["texture"]["axis"], "v");
    assert_eq!(handle["surface"]["texture"]["repeat"], 12);
    assert_eq!(handle["frameColorSrgb"], json!(null));
}

#[test]
fn frame_updates_follow_surviving_qualified_mesh_lifetimes() {
    let text = "blade {
        let rib = box(2mm, 2mm, 30mm).color(#777777)
        delete rib
        let rib = cylinder(2mm, 30mm)
    }
    grip { let rib = box(3mm, 3mm, 20mm) }
    on frame {
        blade.rib.color(#001122)
        blade.rib.color(#334455)
        grip.rib.color(#667788)
    }";
    let mut session = Session::new("lifetime.scriptsaber", text).unwrap();
    let mut settings = *session.view_settings();
    settings.frame_enabled = true;
    session.set_view_settings(settings).unwrap();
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
        "blade {{ let rib = box(2mm, 2mm, 20mm).color(#777777) }}
        on frame {{
            blade.rib.color(#112233)
            let t = saber.speed / (8m / 1s) / {divisor}
            blade.rib.color(mix(#000000, #FFFFFF, t))
        }}"
    );
    let mut session = Session::new("overflow.scriptsaber", source.as_str()).unwrap();
    let mut settings = *session.view_settings();
    settings.frame_enabled = true;
    settings.left.speed_mps = f32::MAX;
    session.set_view_settings(settings).unwrap();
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
    let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
    step(&mut session, 4);
    session.begin_drag(1, 1, 4, 4, "control1").unwrap();
    session.preview_drag(1, 1, [Some(-12.5), None]).unwrap();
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

    session.cancel_edit(1).unwrap();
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
