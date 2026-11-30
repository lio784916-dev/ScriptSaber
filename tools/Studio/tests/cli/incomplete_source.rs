use std::fs;
use std::ops::Range;

use serde_json::{Value, json};

use super::{ETCHED, SOURCE, Studio, table};

const BODY: &str = "section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
const SECTION_DRAFT: &str = "section.";
const MATERIAL_DRAFT: &str = "section.extrude(700mm, endScale = 0.15).material(";
const RIB: &str = "let rib = cylinder(1.5mm, 680mm)";
const FAKE_AND_RIB: &str =
    "// let example = box(0s, 0s, 0s) }\n    let rib = cylinder(1.5s, 680mm)";

pub(super) fn span(source: &str, text: &str) -> Range<usize> {
    let start = source
        .find(text)
        .unwrap_or_else(|| panic!("missing {text}"));
    start..start + text.len()
}

pub(super) fn replace_text(revision: u64, replacements: &[(Range<usize>, &str)]) -> String {
    let replacements: Vec<_> = replacements
        .iter()
        .map(|(range, text)| json!({"start": range.start, "end": range.end, "text": text}))
        .collect();
    format!("replace-text {revision} {}\n", json!(replacements))
}

pub(super) fn replies(output: &str) -> Vec<Value> {
    output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}")))
        .collect()
}

fn names<'a>(values: &'a Value, key: &str) -> Vec<&'a str> {
    values
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value[key].as_str().unwrap())
        .collect()
}

fn source_at<'a>(source: &'a str, range: &Value) -> &'a str {
    let start = range["start"].as_u64().unwrap() as usize;
    let end = range["end"].as_u64().unwrap() as usize;
    &source[start..end]
}

pub(super) fn assert_display(view: &Value, revision: u64, stop: usize, stale: bool) {
    assert_eq!(view["revision"], revision, "{view}");
    assert_eq!(view["stop"], stop, "{view}");
    assert_eq!(view["stale"].as_bool().unwrap_or(false), stale, "{view}");
    assert_eq!(view["readOnly"].as_bool().unwrap_or(false), stale, "{view}");
}

pub(super) fn control<'a>(view: &'a Value, role: &str) -> &'a Value {
    view["controls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|control| control["step"] == 4 && control["role"] == role)
        .unwrap()
}

#[test]
fn completes_etched_drafts_and_renders_the_current_partial_geometry() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let baseline = replies(&studio.success(
        &["open", SOURCE],
        "step 6\nrender closed.png\nstep 7\nrender extruded.png\nstep 22\nrender valid.png\ncheck\n",
    ));
    let section = ETCHED.replace(BODY, SECTION_DRAFT);
    let material = section
        .replace(SECTION_DRAFT, MATERIAL_DRAFT)
        .replace(RIB, FAKE_AND_RIB);
    let section_offset = span(&section, SECTION_DRAFT).end;
    let material_offset = span(&material, MATERIAL_DRAFT).end;
    let draft_line = section[..section_offset]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1;
    let draft_column = section[..section_offset]
        .rsplit('\n')
        .next()
        .unwrap()
        .chars()
        .count()
        + 1;
    let enter_section = replace_text(1, &[(span(ETCHED, BODY), SECTION_DRAFT)]);
    let enter_material = replace_text(
        2,
        &[
            (span(&section, RIB), FAKE_AND_RIB),
            (span(&section, SECTION_DRAFT), MATERIAL_DRAFT),
        ],
    );
    let repair = replace_text(
        3,
        &[
            (span(&material, MATERIAL_DRAFT), BODY),
            (span(&material, FAKE_AND_RIB), RIB),
        ],
    );
    let output = studio.success(
        &["open", SOURCE],
        &format!(
            "step 8\n{enter_section}cursor {draft_line} {draft_column}\ncomplete\n\
             status\nrender section-draft.png\n{enter_material}complete {material_offset}\n\
             diagnostics\nstatus\nrender material-draft.png\n{repair}status\n\
             step 22\nrender repaired.png\ncheck\n"
        ),
    );
    let output = replies(&output);
    let [
        _,
        _,
        section_completion,
        section_status,
        section_render,
        _,
        material_completion,
        analysis,
        material_status,
        material_render,
        _,
        repaired,
        final_step,
        _,
        final_check,
    ] = output.as_slice()
    else {
        panic!("unexpected replies: {output:?}");
    };

    assert_eq!(section_completion["revision"], 2);
    assert_eq!(section_completion["offset"], section_offset);
    assert_eq!(
        names(&section_completion["candidates"], "label"),
        ["extrude"]
    );
    assert_display(&section_status["displayedStop"], 2, 6, false);
    assert_display(section_render, 2, 6, false);
    assert_eq!(section_render["evaluationStopped"]["revision"], 2);

    assert_eq!(material_completion["revision"], 3);
    assert_eq!(
        names(&material_completion["candidates"], "label"),
        ["etchedSteel", "wrappedGrip"]
    );
    let signature = &material_completion["signature"];
    assert_eq!(signature["operation"], "material");
    assert_eq!(signature["activeParameter"], 0);
    assert_eq!(signature["parameters"][0]["type"], "Material");

    assert_eq!(analysis["revision"], 3);
    let diagnostics = analysis["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 2, "{analysis}");
    assert_eq!(diagnostics[0]["start"], material_offset);
    assert_eq!(source_at(&material, &diagnostics[1]), "1.5s");
    let declarations = names(&analysis["declarations"], "name");
    assert!(declarations.contains(&"rib") && declarations.contains(&"handle"));
    assert!(!declarations.contains(&"example"));
    assert_display(&material_status["displayedStop"], 3, 7, false);
    assert_display(material_render, 3, 7, false);
    assert_eq!(
        material_render["evaluationStopped"]["operation"]["name"],
        "material"
    );

    assert_display(&repaired["displayedStop"], 4, 8, false);
    assert!(repaired["displayedStop"]["evaluationStopped"].is_null());
    assert_eq!(final_step, &baseline[4]);
    assert_eq!(final_check, &baseline[6]);
    let png = |path| fs::read(studio.path(path)).unwrap();
    assert_eq!(png("section-draft.png"), png("closed.png"));
    assert_eq!(png("material-draft.png"), png("extruded.png"));
    assert_ne!(png("section-draft.png"), png("material-draft.png"));
    assert_eq!(png("repaired.png"), png("valid.png"));
    assert_eq!(studio.source(), ETCHED.as_bytes());
}

#[test]
fn stale_preview_has_old_geometry_and_rejects_interaction_until_repair() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let broken = ETCHED.replacen("box(40mm", "box(0mm", 1);
    let break_first_operation = replace_text(1, &[(span(ETCHED, "box(40mm"), "box(0mm")]);
    let repair_first_operation = replace_text(2, &[(span(&broken, "box(0mm"), "box(40mm")]);
    let output = studio.success(
        &["open", SOURCE],
        &format!(
            "step 4\nrender stopped.png\n{break_first_operation}status\ncontrols\n\
             render stale.png\ndiagnostics\nstep\n{repair_first_operation}status\nrender repaired.png\n"
        ),
    );
    let output = replies(&output);
    let [
        _,
        _,
        _,
        stale_status,
        stale_controls,
        stale_render,
        analysis,
        old_next,
        _,
        repaired,
        _,
    ] = output.as_slice()
    else {
        panic!("unexpected replies: {output:?}");
    };
    assert_eq!(stale_status["revision"], 2);
    assert_display(&stale_status["displayedStop"], 1, 4, true);
    assert_display(stale_controls, 1, 4, true);
    assert_display(stale_render, 1, 4, true);
    assert_eq!(
        control(stale_controls, "control1")["positionMm"],
        json!([-15.0, 8.0])
    );
    assert_eq!(control(stale_controls, "control1")["readOnly"], true);
    assert_eq!(stale_render["evaluationStopped"]["revision"], 2);
    assert_eq!(
        stale_render["evaluationStopped"]["operation"]["name"],
        "box"
    );
    assert_eq!(analysis["revision"], 2);
    assert_eq!(source_at(&broken, &analysis["diagnostics"][0]), "0mm");
    assert_display(old_next, 1, 5, true);
    assert_eq!(old_next["call"]["operation"], "lineTo");
    assert_display(&repaired["displayedStop"], 3, 4, false);
    let png = |path| fs::read(studio.path(path)).unwrap();
    assert_eq!(png("stopped.png"), png("stale.png"));
    assert_eq!(png("stopped.png"), png("repaired.png"));

    let rejected = studio.run(
        &["open", SOURCE],
        &format!("step 4\n{break_first_operation}begin-drag 2 1 4 4 control1\nsave\n"),
    );
    assert_eq!(rejected.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&rejected.stderr);
    assert!(stderr.contains("read-only"), "{stderr}");
    assert_eq!(studio.source(), ETCHED.as_bytes());
}

#[test]
fn a_successful_empty_partial_scene_and_stop_zero_use_the_current_revision() {
    let studio = Studio::new();
    let source = "blade {\n    let guide = box(2mm, 3mm, 4mm)\n    delete guide\n    let body = box(5mm, 6mm, 7mm)\n}\n";
    studio.write(SOURCE, source);
    let break_after_delete = replace_text(1, &[(span(source, "5mm"), "0mm")]);
    let output = replies(&studio.success(
        &["open", SOURCE],
        &format!("step 3\n{break_after_delete}status\nrender empty.png\nstep 0\nstatus\nrender zero.png\n"),
    ));
    assert_display(&output[2]["displayedStop"], 2, 2, false);
    assert_display(&output[3], 2, 2, false);
    assert_eq!(output[3]["evaluationStopped"]["operation"]["name"], "box");
    assert_eq!(output[4]["meshes"], json!([]));
    assert_display(&output[5]["displayedStop"], 2, 0, false);
    assert_display(&output[6], 2, 0, false);
    assert_eq!(
        fs::read(studio.path("empty.png")).unwrap(),
        fs::read(studio.path("zero.png")).unwrap()
    );
}

#[test]
fn maps_the_selected_operation_and_explains_a_removed_or_ambiguous_operation() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let move_start = span(ETCHED, ".move(z = 350mm)").start;
    let add_move = replace_text(1, &[(move_start..move_start, ".move(x = 1mm)")]);
    let inserted = ETCHED.replacen(".move(z = 350mm)", ".move(x = 1mm).move(z = 350mm)", 1);
    let remove_delete = replace_text(2, &[(span(&inserted, "    delete guide\n"), "")]);
    let output = replies(&studio.success(
        &["open", SOURCE],
        &format!("step 14\n{add_move}status\n{remove_delete}status\ncheck\ndump reset.toml\n"),
    ));
    assert_display(&output[2]["displayedStop"], 2, 15, false);
    assert!(output[2]["displayedStop"]["stopResetReason"].is_null());
    assert_display(&output[4]["displayedStop"], 3, 0, false);
    assert_eq!(
        output[4]["displayedStop"]["stopResetReason"],
        "missing-operation"
    );
    assert_eq!(output[5]["meshes"][0], "blade.guide");
    let restored = replies(&studio.success(&["restore", "reset.toml"], "status\n"));
    assert_display(&restored[0]["displayedStop"], 1, 0, false);
    assert_eq!(
        restored[0]["displayedStop"]["stopResetReason"],
        "missing-operation"
    );

    let split_move = replace_text(
        1,
        &[(
            span(ETCHED, ".move(z = 350mm)"),
            ".move(x = 10mm).move(y = 20mm)",
        )],
    );
    let output =
        replies(&studio.success(&["open", SOURCE], &format!("step 2\n{split_move}status\n")));
    assert_display(&output[2]["displayedStop"], 2, 0, false);
    assert_eq!(
        output[2]["displayedStop"]["stopResetReason"],
        "ambiguous-operation"
    );
}

#[test]
fn commits_a_drag_with_other_diagnostics_and_cancels_only_its_later_draft() {
    let studio = Studio::new();
    let source = ETCHED.replace(BODY, SECTION_DRAFT);
    studio.write(SOURCE, &source);
    let output = studio.success(
        &["open", SOURCE],
        "step 4\nbegin-drag 1 1 4 4 control1\npreview-drag 1 1 -12 -\n\
         diagnostics\ncommit-edit 1 1\ncontrols\nrender committed.png\n\
         begin-drag 3 3 4 4 control1\npreview-drag 2 1 -10 -\n\
         controls\nrender draft.png\ncancel-edit 2\ncontrols\nrender canceled.png\n\
         diagnostics\nsave\nundo 3\ncontrols\nshow\n",
    );
    let output = replies(
        output
            .strip_suffix(&source)
            .expect("undo restored the exact text"),
    );
    assert_eq!(output[3]["revision"], 2);
    assert_eq!(output[3]["diagnostics"].as_array().unwrap().len(), 1);
    assert_display(&output[4], 3, 4, false);
    assert_eq!(
        control(&output[5], "control1")["positionMm"],
        json!([-12.0, 8.0])
    );
    assert_eq!(
        control(&output[9], "control1")["positionMm"],
        json!([-10.0, 8.0])
    );
    assert_display(&output[11], 3, 4, false);
    assert_eq!(output[12], output[5]);
    assert_eq!(output[14]["revision"], 3);
    assert_eq!(output[14]["diagnostics"], output[3]["diagnostics"]);
    assert_eq!(
        control(&output[16], "control1")["positionMm"],
        json!([-15.0, 8.0])
    );

    let png = |path| fs::read(studio.path(path)).unwrap();
    assert_ne!(png("committed.png"), png("draft.png"));
    assert_eq!(png("committed.png"), png("canceled.png"));
    assert_eq!(
        studio.source(),
        source.replacen("-15mm", "-12mm", 1).as_bytes()
    );
}

#[test]
fn expression_and_shared_coordinate_ranges_are_reported_and_xy_is_atomic() {
    let studio = Studio::new();
    let source = format!(
        "let sharedY = 8mm\n{}",
        ETCHED
            .replacen("(-15mm, 8mm)", "(-15mm, sharedY)", 1)
            .replacen("(15mm, 8mm)", "(10mm + 5mm, 8mm)", 1)
    );
    studio.write(SOURCE, &source);
    let output = replies(&studio.success(&["open", SOURCE], "step 4\ncontrols\n"));
    let shared = &control(&output[1], "control1")["provenance"][1];
    assert_eq!(source_at(&source, &shared["expression"]), "sharedY");
    assert!(shared["editable"].is_null());
    assert_eq!(
        source_at(&source, &shared["references"][0]["reference"]),
        "sharedY"
    );
    let binding = &shared["references"][0]["binding"];
    assert_eq!(source_at(&source, binding), "sharedY");
    assert_eq!(binding["start"], span(&source, "sharedY").start);
    let expression = &control(&output[1], "control2")["provenance"][0];
    assert_eq!(source_at(&source, &expression["expression"]), "10mm + 5mm");
    assert!(expression["editable"].is_null());
    assert_eq!(expression["references"], json!([]));

    for (role, position, axis) in [("control1", "-12 7", 'Y'), ("control2", "12 7", 'X')] {
        let result = studio.run(
            &["open", SOURCE],
            &format!("step 4\nbegin-drag 1 1 4 4 {role}\npreview-drag 1 1 {position}\ncommit-edit 1 1\nsave\n"),
        );
        assert_eq!(result.status.code(), Some(1));
        assert_eq!(replies(&String::from_utf8(result.stdout).unwrap()).len(), 2);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains(&format!(
                "coordinate {axis} has no directly editable literal"
            )),
            "{stderr}"
        );
        assert!(stderr.contains("expression"), "{stderr}");
        assert_eq!(studio.source(), source.as_bytes());
    }
}

#[test]
fn a_new_text_edit_discards_drag_drafts_and_rejects_late_notifications() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let insert_comment = replace_text(1, &[(0..0, "// 別の編集\n")]);
    let prefix = format!(
        "step 4\nbegin-drag 1 1 4 4 control1\npreview-drag 1 1 -12 -\n\
         {insert_comment}controls\ndiagnostics\n"
    );
    let output = replies(&studio.success(&["open", SOURCE], &prefix));
    assert_display(&output[4], 3, 4, false);
    assert_eq!(
        control(&output[4], "control1")["positionMm"],
        json!([-15.0, 8.0])
    );
    assert_eq!(output[5]["revision"], 3);
    for (event, expected) in [
        ("preview-drag 1 2 -10 -", "1 is not active"),
        ("commit-edit 1 1", "1 is not active"),
        ("begin-drag 3 2 4 4 control1", "stale"),
    ] {
        let result = studio.run(&["open", SOURCE], &format!("{prefix}{event}\nsave\n"));
        assert_eq!(result.status.code(), Some(1));
        assert_eq!(replies(&String::from_utf8(result.stdout).unwrap()), output);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(stderr.contains(expected), "{stderr}");
        assert_eq!(studio.source(), ETCHED.as_bytes());
    }
}

#[test]
fn multiple_utf8_ranges_are_applied_in_one_revision_with_cursor_and_history() {
    let studio = Studio::new();
    let source = format!("\u{feff}// 刀😀ab\r\n{}", ETCHED.replace('\n', "\r\n"));
    studio.write(SOURCE, &source);
    let edits = replace_text(
        1,
        &[
            (span(&source, "-15mm"), "-12mm"),
            (span(&source, "刀"), "鋼の"),
        ],
    );
    let edited = source.replace('刀', "鋼の").replacen("-15mm", "-12mm", 1);
    let output = replies(&studio.success(
        &["open", SOURCE],
        &format!("step 4\ncursor 1 7\n{edits}status\ndump edited.toml\nundo 2\nstatus\ndump undone.toml\nredo 3\ndump redone.toml\n"),
    ));
    assert_display(&output[2]["displayedStop"], 2, 4, false);
    assert_eq!(output[2]["cursor"], json!({"line": 1, "column": 8}));
    assert_eq!(output[4]["cursor"], json!({"line": 1, "column": 7}));
    let edited_dump = fs::read_to_string(studio.path("edited.toml")).unwrap();
    let redone_dump = fs::read_to_string(studio.path("redone.toml")).unwrap();
    assert_eq!(edited_dump, redone_dump);
    assert_eq!(
        table(&edited_dump)["sources"]["source_2"].as_str(),
        Some(edited.as_str())
    );
    super::assert_clean_dump(
        &fs::read_to_string(studio.path("undone.toml")).unwrap(),
        &source,
    );

    let emoji = span(&source, "😀");
    for (bad, expected) in [
        (
            replace_text(1, &[(emoji.start + 1..emoji.end, "X")]),
            "UTF-8",
        ),
        (
            replace_text(
                1,
                &[(emoji.clone(), "X"), (emoji.start..emoji.end + 1, "Y")],
            ),
            "overlap",
        ),
        (replace_text(2, &[(emoji, "X")]), "base revision 2 is stale"),
    ] {
        studio.failure(&["open", SOURCE], &format!("{bad}save\n"), expected);
    }
    assert_eq!(studio.source(), source.as_bytes());
}
