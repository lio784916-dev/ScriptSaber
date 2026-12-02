use std::fs;

use serde_json::{Value, json};
use toml::Table;

use super::incomplete_source::{assert_display, control, replace_text, replies, span};
use super::{ETCHED, REPLACEMENT, SOURCE, Studio, table};

const HANDOFF: &str = "handoff.toml";
const RESTORE: &[&str] = &["restore", HANDOFF];

fn png(studio: &Studio, name: &str) -> Vec<u8> {
    fs::read(studio.path(name)).unwrap()
}

fn snapshot(studio: &Studio) -> String {
    fs::read_to_string(studio.path(HANDOFF)).unwrap()
}

fn assert_sources(snapshot: &str, sources: &[&str]) -> Table {
    let state = table(snapshot);
    assert_eq!(state["version"].as_integer(), Some(5));
    assert_eq!(state["sources"].as_table().unwrap().len(), sources.len());
    for (index, source) in sources.iter().enumerate() {
        let id = format!("source_{}", index + 1);
        assert_eq!(state["sources"][&id].as_str(), Some(*source), "{id}");
    }
    state
}

fn without_original_files(studio: &Studio) {
    fs::remove_file(studio.path(SOURCE)).unwrap();
    fs::remove_file(studio.path(REPLACEMENT)).unwrap();
}

fn revision(value: &Value) -> u64 {
    value["revision"].as_u64().unwrap()
}

#[test]
fn restores_three_distinct_sources_and_resumes_the_current_source_after_repair() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let displayed = ETCHED.replacen("-15mm", "-12mm", 1);
    let current = displayed.replacen("box(40mm", "box(0mm", 1);
    let break_first = replace_text(3, &[(span(&displayed, "box(40mm"), "box(0mm")]);
    let original = replies(&studio.success(
        &["open", SOURCE],
        &format!(
            "step 4\nrender saved.png\nbegin-drag 1 1 4 4 control1\npreview-drag 1 1 -12 -\ncommit-edit 1 1\n\
             {break_first}cursor 1 7\nstatus\nrender before.png\ndump {HANDOFF}\nstep\nrender next.png\n"
        ),
    ));
    let [.., original_status, original_render, original_next, _] = original.as_slice() else {
        panic!("unexpected replies: {original:?}");
    };
    assert_eq!(original_status["revision"], 4);
    assert_display(&original_status["displayedStop"], 3, 4, true);
    assert_display(original_render, 3, 4, true);
    assert_display(original_next, 3, 5, true);
    assert_eq!(original_next["call"]["operation"], "lineTo");
    assert_ne!(png(&studio, "saved.png"), png(&studio, "before.png"));
    assert_ne!(png(&studio, "before.png"), png(&studio, "next.png"));
    assert_eq!(studio.source(), ETCHED.as_bytes());

    let dump = snapshot(&studio);
    let state = assert_sources(&dump, &[ETCHED, &current, &displayed]);
    assert_eq!(state["document"]["saved"].as_str(), Some("source_1"));
    assert_eq!(state["document"]["current"].as_str(), Some("source_2"));
    assert_eq!(
        state["execution"]["displayed_source"].as_str(),
        Some("source_3")
    );
    assert_eq!(state["execution"]["displayed_stop"].as_integer(), Some(4));
    assert_eq!(
        state["execution"]["requested"]["source"].as_str(),
        Some("source_3")
    );

    without_original_files(&studio);
    assert_eq!(studio.success(RESTORE, "show\n"), current);
    assert_eq!(studio.success(RESTORE, "dump\n"), dump);
    studio.failure(RESTORE, "undo 1\n", "no edit to undo");
    studio.failure(RESTORE, "redo 1\n", "no edit to redo");
    studio.failure(RESTORE, "save\n", "--source");

    let repair = replace_text(1, &[(span(&current, "box(0mm"), "box(40mm")]);
    let restored = replies(&studio.success(
        RESTORE,
        &format!(
            "status\ncontrols\nrender restored.png\ndiagnostics\nstep\nrender restored-next.png\n\
             {repair}status\ncontrols\nrender repaired.png\n"
        ),
    ));
    let [
        status,
        controls,
        render,
        diagnostics,
        next,
        _,
        _,
        repaired,
        editable,
        _,
    ] = restored.as_slice()
    else {
        panic!("unexpected replies: {restored:?}");
    };
    assert_eq!(status["revision"], 1);
    assert_eq!(status["cursor"], original_status["cursor"]);
    assert_eq!(status["dirty"], true);
    let old = revision(&status["displayedStop"]);
    assert_ne!(old, 1);
    assert_display(&status["displayedStop"], old, 4, true);
    assert_eq!(status["displayedStop"]["requestedRevision"], old);
    assert_display(controls, old, 4, true);
    assert_display(render, old, 4, true);
    assert_eq!(render["evaluationStopped"]["revision"], 1);
    assert_eq!(
        render["evaluationStopped"]["operation"],
        original_render["evaluationStopped"]["operation"]
    );
    assert_eq!(diagnostics["revision"], 1);
    assert_eq!(diagnostics["diagnostics"].as_array().unwrap().len(), 1);
    let old_control = control(controls, "control1");
    assert_eq!(old_control["positionMm"], json!([-12.0, 8.0]));
    assert_eq!(old_control["readOnly"], true);
    assert_display(next, old, 5, true);
    assert_eq!(next["call"], original_next["call"]);
    assert_eq!(png(&studio, "restored.png"), png(&studio, "before.png"));
    assert_eq!(png(&studio, "restored-next.png"), png(&studio, "next.png"));
    studio.failure(
        RESTORE,
        &format!("begin-drag 1 {old} 4 4 control1\n"),
        "read-only",
    );

    let repaired_revision = revision(repaired);
    assert_ne!(repaired_revision, old);
    assert_ne!(repaired_revision, 1);
    assert_display(&repaired["displayedStop"], repaired_revision, 4, false);
    assert!(repaired["displayedStop"]["evaluationStopped"].is_null());
    assert_eq!(repaired["dirty"], true);
    assert_eq!(
        control(editable, "control1")["positionMm"],
        json!([-12.0, 8.0])
    );
    assert_ne!(control(editable, "control1")["readOnly"], true);
    assert_eq!(png(&studio, "repaired.png"), png(&studio, "before.png"));
    assert!(!studio.path(SOURCE).exists());
    assert!(!studio.path(REPLACEMENT).exists());
}

#[test]
fn restores_a_different_pending_anchor_source_and_a_partial_display_source() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let origin = ETCHED.replacen("-15mm", "-12mm", 1);
    let material = "material(etchedSteel)";
    let body = "section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
    let material_start = span(&origin, body).end - material.len();
    let comment = "// 部品の草稿\n";
    let displayed = format!(
        "{comment}{}{}{}",
        &origin[..material_start],
        "material(",
        &origin[material_start + material.len()..],
    );
    let current = displayed.replacen("box(40mm", "box(0mm", 1);
    let make_origin = replace_text(1, &[(span(ETCHED, "-15mm"), "-12mm")]);
    let make_partial = replace_text(
        2,
        &[
            (0..0, comment),
            (material_start..material_start + material.len(), "material("),
        ],
    );
    let break_first = replace_text(3, &[(span(&displayed, "box(40mm"), "box(0mm")]);
    let original = replies(&studio.success(
        &["open", SOURCE],
        &format!(
            "{make_origin}step 8\n{make_partial}{break_first}step 6\n\
             render partial.png\ndump {HANDOFF}\nstep\nrender partial-next.png\n"
        ),
    ));
    assert_display(&original[2], 3, 7, false);
    assert_display(&original[5], 3, 6, true);
    assert_eq!(original[5]["requestedRevision"], 2);
    assert_eq!(original[5]["requestedStop"], 8);
    assert_display(&original[6], 3, 7, true);
    assert_eq!(original[6]["call"]["operation"], "extrude");

    let dump = snapshot(&studio);
    let state = assert_sources(&dump, &[ETCHED, &current, &displayed, &origin]);
    assert_eq!(
        state["execution"]["displayed_source"].as_str(),
        Some("source_3")
    );
    assert_eq!(
        state["execution"]["requested"]["source"].as_str(),
        Some("source_4")
    );
    assert_eq!(
        state["execution"]["requested"]["stop"].as_integer(),
        Some(8)
    );
    without_original_files(&studio);

    assert_eq!(studio.success(RESTORE, "dump\n"), dump);
    let first_repair = replace_text(1, &[(span(&current, "box(0mm"), "box(40mm")]);
    let restored = replies(&studio.success(
        RESTORE,
        &format!(
            "status\nrender restored-partial.png\nstep\nrender restored-partial-next.png\n\
             {first_repair}status\n"
        ),
    ));
    let [stale, _, next, _, _, partial] = restored.as_slice() else {
        panic!("unexpected replies: {restored:?}");
    };
    let old = &stale["displayedStop"];
    let old_revision = revision(old);
    let origin_revision = old["requestedRevision"].as_u64().unwrap();
    assert_eq!(stale["revision"], 1);
    assert_ne!(old_revision, 1);
    assert_ne!(origin_revision, 1);
    assert_ne!(origin_revision, old_revision);
    assert_display(old, old_revision, 6, true);
    assert_eq!(old["requestedStop"], 8);
    assert_display(next, old_revision, 7, true);
    assert_eq!(next["call"], original[6]["call"]);
    assert_eq!(
        png(&studio, "restored-partial.png"),
        png(&studio, "partial.png")
    );
    assert_eq!(
        png(&studio, "restored-partial-next.png"),
        png(&studio, "partial-next.png")
    );
    let rebased_revision = revision(partial);
    assert!(![1, old_revision, origin_revision].contains(&rebased_revision));
    let view = &partial["displayedStop"];
    assert_display(view, rebased_revision, 7, false);
    assert_eq!(view["requestedRevision"], origin_revision);
    assert_eq!(view["requestedStop"], 8);
    assert_eq!(view["evaluationStopped"]["operation"]["name"], "material");
    let repair_range =
        (material_start + comment.len())..(material_start + comment.len() + "material(".len());
    let last_repair = replace_text(rebased_revision, &[(repair_range, material)]);
    let output = studio.success(
        RESTORE,
        &format!("{first_repair}{last_repair}status\ncheck\nshow\n"),
    );
    let fixed = format!("{comment}{origin}");
    let output = replies(output.strip_suffix(&fixed).unwrap());
    let status = &output[2];
    assert_display(&status["displayedStop"], revision(status), 8, false);
    assert!(status["displayedStop"]["stopResetReason"].is_null());
    assert_eq!(
        output[3]["meshes"],
        json!(["blade.body", "blade.rib", "grip.handle", "grip.collar"])
    );

    let cannot_go_past_partial = studio.run(RESTORE, "step\nstep\n");
    assert_eq!(cannot_go_past_partial.status.code(), Some(1));
    assert_eq!(
        replies(&String::from_utf8(cannot_go_past_partial.stdout).unwrap()).len(),
        1
    );
    let stderr = String::from_utf8_lossy(&cannot_go_past_partial.stderr);
    assert!(
        stderr.contains("evaluation stopped after geometry stop 7"),
        "{stderr}"
    );
}

#[test]
fn restores_a_valid_empty_scene_and_current_partial_stops() {
    let studio = Studio::new();
    let source = "blade {\n    let guide = box(2mm, 3mm, 4mm)\n    delete guide\n    let body = box(5mm, 6mm, 7mm)\n}\n";
    studio.write(SOURCE, source);
    let broken = source.replacen("5mm", "0mm", 1);
    let break_last = replace_text(1, &[(span(source, "5mm"), "0mm")]);
    studio.success(
        &["open", SOURCE],
        &format!("step 3\n{break_last}render empty.png\ndump {HANDOFF}\n"),
    );
    let dump = snapshot(&studio);
    let state = assert_sources(&dump, &[source, &broken]);
    assert_eq!(
        state["execution"]["displayed_source"].as_str(),
        Some("source_2")
    );
    assert_eq!(
        state["execution"]["requested"]["source"].as_str(),
        Some("source_1")
    );
    without_original_files(&studio);

    assert_eq!(studio.success(RESTORE, "dump\n"), dump);
    let restored = replies(&studio.success(
        RESTORE,
        "status\nrender restored-empty.png\nstep 1\nrender restored-guide.png\ndump selected.toml\n",
    ));
    assert_display(&restored[0]["displayedStop"], 1, 2, false);
    assert_eq!(restored[0]["displayedStop"]["requestedStop"], 3);
    assert_display(&restored[1], 1, 2, false);
    assert_eq!(restored[1]["evaluationStopped"]["operation"]["name"], "box");
    assert_eq!(
        png(&studio, "restored-empty.png"),
        png(&studio, "empty.png")
    );
    assert_display(&restored[2], 1, 1, false);
    assert_ne!(
        png(&studio, "restored-guide.png"),
        png(&studio, "empty.png")
    );
    let explicit = fs::read_to_string(studio.path("selected.toml")).unwrap();
    let explicit_state = assert_sources(&explicit, &[source, &broken]);
    assert_eq!(
        explicit_state["execution"]["requested"]["source"].as_str(),
        Some("source_2")
    );
    let restored_again = replies(&studio.success(
        &["restore", "selected.toml"],
        "step\nrender empty-again.png\n",
    ));
    assert_display(&restored_again[0], 1, 2, false);
    assert_eq!(restored_again[0]["meshes"], json!([]));
    assert_eq!(png(&studio, "empty-again.png"), png(&studio, "empty.png"));

    let repair = replace_text(1, &[(span(&broken, "0mm"), "5mm")]);
    let repaired = replies(&studio.success(RESTORE, &format!("{repair}status\n")));
    let repaired_status = &repaired[1];
    assert_display(
        &repaired_status["displayedStop"],
        revision(repaired_status),
        3,
        false,
    );
}

#[test]
fn dumping_during_a_drag_refuses_both_output_destinations() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    studio.write(HANDOFF, "existing snapshot");
    let active = "step 4\nbegin-drag 1 1 4 4 control1\npreview-drag 1 1 -12 -\n";
    let before_dump = studio.success(&["open", SOURCE], active);
    for dump in ["dump", "dump handoff.toml", "dump new.toml"] {
        let failed = studio.run(&["open", SOURCE], &format!("{active}{dump}\nsave\n"));
        assert_eq!(failed.status.code(), Some(1), "{dump}");
        assert_eq!(failed.stdout, before_dump.as_bytes(), "{dump}");
        let stderr = String::from_utf8_lossy(&failed.stderr);
        assert!(
            stderr.contains("commit or cancel the active edit"),
            "{stderr}"
        );
        assert_eq!(snapshot(&studio), "existing snapshot");
        assert!(!studio.path("new.toml").exists());
        assert_eq!(studio.source(), ETCHED.as_bytes());
    }
    let canceled = studio.success(&["open", SOURCE], &format!("{active}cancel-edit 1\ndump\n"));
    let canceled_snapshot = canceled.lines().skip(4).collect::<Vec<_>>().join("\n");
    let state = assert_sources(&canceled_snapshot, &[ETCHED]);
    assert_eq!(state["execution"]["displayed_stop"].as_integer(), Some(4));
}

#[test]
fn restores_a_stale_stop_zero_without_discarding_its_source_or_request() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let break_first = replace_text(1, &[(span(ETCHED, "box(40mm"), "box(0mm")]);
    let original = replies(&studio.success(
        &["open", SOURCE],
        &format!("step 4\n{break_first}step 0\ndump {HANDOFF}\nstep\n"),
    ));
    assert_display(&original[2], 1, 0, true);
    assert_eq!(original[2]["requestedStop"], 4);
    without_original_files(&studio);

    let restored = replies(&studio.success(RESTORE, "status\nstep\n"));
    let visible = &restored[0]["displayedStop"];
    let old = revision(visible);
    assert_ne!(old, 1);
    assert_display(visible, old, 0, true);
    assert_eq!(visible["requestedStop"], 4);
    assert_display(&restored[1], old, 1, true);
    assert_eq!(restored[1]["call"], original[3]["call"]);
}

#[test]
fn restores_a_pending_call_after_its_name_was_deleted_and_retyped() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let broken = ETCHED.replacen("box(40mm", "box(0mm", 1);
    let name = span(&broken, "cubicTo");
    let call = span(
        &broken,
        "cubicTo(control1 = (-15mm, 8mm), control2 = (15mm, 8mm), end = (20mm, 0mm))",
    );
    let break_first = replace_text(1, &[(span(ETCHED, "box(40mm"), "box(0mm")]);
    let delete_name = replace_text(2, &[(name.clone(), "")]);
    let retype_name = replace_text(3, &[(name.start..name.start, "cubicTo")]);
    studio.success(
        &["open", SOURCE],
        &format!("step 4\n{break_first}{delete_name}{retype_name}dump {HANDOFF}\n"),
    );
    let dump = snapshot(&studio);
    let state = assert_sources(&dump, &[ETCHED, &broken]);
    let request = &state["execution"]["requested"];
    for (field, expected) in [("name_range", name), ("call_range", call)] {
        let range = request[field].as_array().unwrap();
        assert_eq!(
            range[0].as_integer(),
            Some(expected.start as i64),
            "{field}"
        );
        assert_eq!(range[1].as_integer(), Some(expected.end as i64), "{field}");
    }
    without_original_files(&studio);
    assert_eq!(studio.success(RESTORE, "dump\n"), dump);

    let repair = replace_text(
        1,
        &[
            (span(&broken, "box(0mm"), "box(40mm"),
            (broken.len()..broken.len(), "\n// Retyped call\n"),
        ],
    );
    let restored = replies(&studio.success(RESTORE, &format!("status\n{repair}status\n")));
    let initial = &restored[0]["displayedStop"];
    assert_display(initial, revision(initial), 4, true);
    assert_display(
        &restored[2]["displayedStop"],
        revision(&restored[2]),
        4,
        false,
    );
}

fn replace_field(snapshot: &str, key: &str, value: &str) -> String {
    let field = format!("{key} = ");
    let line = snapshot
        .lines()
        .find(|line| line.starts_with(&field))
        .unwrap();
    snapshot.replacen(line, &format!("{field}{value}"), 1)
}

#[test]
fn rejects_malformed_execution_states_before_creating_or_overwriting_files() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let displayed = ETCHED.replacen("-15mm", "-12mm", 1);
    let current = displayed.replacen("box(40mm", "box(0mm", 1);
    let edit = replace_text(1, &[(span(ETCHED, "-15mm"), "-12mm")]);
    let break_first = replace_text(2, &[(span(&displayed, "box(40mm"), "box(0mm")]);
    studio.success(
        &["open", SOURCE],
        &format!("{edit}step 4\n{break_first}dump {HANDOFF}\n"),
    );
    let dump = snapshot(&studio);
    assert_sources(&dump, &[ETCHED, &current, &displayed]);
    let bad_boundary = span(&current, "全").start + 1;
    let boundary = format!("[{bad_boundary}, {bad_boundary}]");
    let outside = format!("[0, {}]", current.len() + 1);
    let later_call = span(&current, "lineTo");
    let disjoint = format!("[{}, {}]", later_call.start, later_call.end);
    let invalid_fields = [
        ("unknown saved source", "saved", "\"missing\""),
        ("unknown current source", "current", "\"missing\""),
        (
            "unknown displayed source",
            "displayed_source",
            "\"missing\"",
        ),
        ("unknown requested source", "source", "\"missing\""),
        ("wrong displayed source", "displayed_source", "\"source_2\""),
        ("wrong requested source", "source", "\"source_2\""),
        ("display beyond available stops", "displayed_stop", "23"),
        ("negative displayed stop", "displayed_stop", "-1"),
        ("request beyond available stops", "stop", "23"),
        ("origin operation mismatch", "operation", "\"lineTo\""),
        ("origin target mismatch", "target", "\"blade.body\""),
        ("reversed name range", "name_range", "[4, 3]"),
        ("call end outside source", "call_range", &outside),
        ("call does not contain name", "call_range", "[0, 0]"),
        ("disjoint ranges after the halt", "call_range", &disjoint),
        (
            "endpoint inside a multibyte scalar",
            "name_range",
            &boundary,
        ),
        ("name range with extra endpoint", "name_range", "[0, 0, 0]"),
    ];
    studio.write("existing.scriptsaber", "existing source");
    let reject = |case: &str, state: &[u8]| {
        studio.write("invalid.toml", state);
        for destination in ["existing.scriptsaber", "missing.scriptsaber"] {
            let failed = studio.run(
                &["restore", "invalid.toml", "--source", destination],
                "status\nsave\nrender forbidden.png\ndump forbidden.toml\n",
            );
            assert_eq!(
                failed.status.code(),
                Some(1),
                "{case} to {destination}: {}",
                String::from_utf8_lossy(&failed.stderr)
            );
            assert!(failed.stdout.is_empty(), "{case} reached CLI commands");
            assert!(!failed.stderr.is_empty(), "{case} lacked a diagnostic");
            assert_eq!(
                fs::read(studio.path("invalid.toml")).unwrap(),
                state,
                "{case}"
            );
            assert_eq!(
                fs::read(studio.path("existing.scriptsaber")).unwrap(),
                b"existing source",
                "{case}"
            );
            assert!(!studio.path("missing.scriptsaber").exists(), "{case}");
            assert!(!studio.path("forbidden.png").exists(), "{case}");
            assert!(!studio.path("forbidden.toml").exists(), "{case}");
        }
    };
    for (case, key, value) in invalid_fields {
        reject(case, replace_field(&dump, key, value).as_bytes());
    }
    reject(
        "stop reset with an operation request",
        dump.replacen(
            "[execution]\n",
            "[execution]\nreset_reason = \"missing-operation\"\n",
            1,
        )
        .as_bytes(),
    );
    reject(
        "unreferenced source",
        dump.replacen("[sources]\n", "[sources]\nextra = \"unused\"\n", 1)
            .as_bytes(),
    );
    let mut invalid_utf8 = dump.into_bytes();
    invalid_utf8.push(0xff);
    reject("invalid UTF-8", &invalid_utf8);
}
