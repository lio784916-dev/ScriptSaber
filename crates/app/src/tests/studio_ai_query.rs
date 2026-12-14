use super::super::*;
use super::studio_support::reply;
use scriptsaber_views::DisplayMode;
use serde_json::json;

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
        assert_eq!(reply(&mut app, "ai bounds", "")["ok"], false);
    }
    let source = "blade { let used = sphere(20mm, segments = 64, rings = 32).flat()
        let body = torus(8mm, 2mm).radial(16) }";
    reply(&mut app, "ai write", source);
    assert_eq!(reply(&mut app, "ai get", "")["result"]["totalVertices"], 0);
    let bounds = reply(&mut app, "ai bounds", "");
    assert!(
        bounds["error"].as_str().unwrap().contains("8976 vertices"),
        "{bounds}"
    );
}

#[test]
fn ai_reports_the_revision_of_retained_steps_until_repaired() {
    let mut app = App::new().unwrap();
    let valid = "blade { let body = box(1mm, 2mm, 3mm) } grip {} trail {}";
    let mut views = Vec::new();
    for source in [valid, "blade { delete missing }", valid] {
        reply(&mut app, "ai write", source);
        let result = reply(&mut app, "ai get fields stepSource,steps,source", "");
        assert_eq!(result["result"]["source"], source);
        views.push(result["result"].clone());
    }
    assert_eq!(views[0]["steps"], views[1]["steps"]);
    assert!(!views[1]["steps"].as_array().unwrap().is_empty());
    for (i, view) in views.iter().enumerate() {
        let source = &view["stepSource"];
        assert_eq!(source["stale"], i == 1);
        assert_eq!(
            source["displayedRevision"] != source["currentRevision"],
            i == 1
        );
    }
    assert_eq!(
        views[0]["stepSource"]["displayedRevision"],
        views[1]["stepSource"]["displayedRevision"]
    );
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
        app.studio.as_ref().unwrap().display_mode_for_test(),
        DisplayMode::Preview
    );
    let scene = app.studio.as_ref().unwrap().session_for_test().scene();
    let [mesh] = scene.meshes.as_slice() else {
        panic!("expected one merged mesh");
    };
    assert_eq!(mesh.name, "blade.body");
    assert_eq!(mesh.positions_m.len(), 120);
}
