#[test]
fn oversized_sources_preserve_session_and_history() {
    let prefix = "\u{feff}// 刀\r\nblade {} grip {} trail {}\n//";
    let valid = format!(
        "{prefix}{}",
        " ".repeat(scriptsaber_abi::MAX_SOURCE_BYTES - prefix.len())
    );
    let oversized = format!("{valid} ");
    let mut session = super::Session::new("test.scriptsaber", valid.as_str()).unwrap();
    let before = session.snapshot().unwrap();
    assert!(super::Session::new("test.scriptsaber", oversized.as_str()).is_err());
    assert!(
        session
            .open_source("other.scriptsaber", oversized.as_str())
            .is_err()
    );
    assert!(session.replace(oversized.as_str()).is_err());
    assert!(
        session
            .replace_range(valid.len()..valid.len(), " ".into())
            .is_err()
    );
    assert_eq!(session.snapshot().unwrap(), before);
    let header = before.split_once("[sources]\n").unwrap().0;
    let state = format!(
        "{header}[sources]\nsource_1 = {}\n",
        serde_json::to_string(&oversized).unwrap()
    );
    assert!(super::Session::restore(&state).is_err());
    assert_eq!(session.snapshot().unwrap(), before);
    assert!(session.undo(1).is_err());
    session.replace("changed").unwrap();
    session.undo(2).unwrap();
    assert_eq!(session.current(), valid);
}

use super::*;

const ETCHED: &str = include_str!("../../../lang/tests/fixtures/etched-saber.scriptsaber");

#[test]
fn stale_commands_and_failed_changes_preserve_the_active_drag() {
    let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();

    select(&mut session, 18);
    assert!(session.begin_drag(0, 1, 18, 18, "control1").is_err());
    assert!(session.begin_drag(1, 1, 19, 18, "control1").is_err());
    assert!(session.begin_drag(1, 2, 18, 18, "control1").is_err());
    let mut key = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
    let mut stale = key;
    session.preview_drag(&mut key, [Some(-12.0), None]).unwrap();
    let controls = session.controls().unwrap();
    assert!(session.begin_drag(1, 1, 18, 18, "control2").is_err());
    assert!(
        session
            .preview_drag(&mut stale, [Some(-14.0), None])
            .is_err()
    );
    assert!(
        session
            .preview_drag(&mut key, [Some(f64::NAN), None])
            .is_err()
    );
    assert!(session.commit_edit(stale).is_err());
    assert!(session.cancel_edit(stale).is_err());
    assert!(session.undo(1).is_err());
    assert!(session.redo(1).is_err());
    assert!(session.snapshot().is_err());
    assert_eq!(session.controls().unwrap(), controls);
    assert_eq!(session.status()["displayedStop"]["revision"], key.revision);

    select(&mut session, 17);
    assert_eq!(
        session.status()["displayedStop"],
        json!({"revision": 1, "stop": 17})
    );
    assert!(session.commit_edit(key).is_err());

    select(&mut session, 18);
    let mut key = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
    assert_ne!(key, stale);
    session.preview_drag(&mut key, [Some(-12.0), None]).unwrap();
    session.replace("replacement body").unwrap();
    assert!(session.commit_edit(key).is_err());
    assert_eq!(session.current(), "replacement body");
    assert_eq!(session.undo(4).unwrap(), json!({"revision": 5, "stop": 18}));
    assert_eq!(session.current(), ETCHED);
}

#[test]
fn drag_history_tracks_the_live_cursor_and_noop_keeps_redo() {
    let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
    let line = 28;
    let cubic = ETCHED.lines().nth(line - 1).unwrap();
    let column = cubic.find("control2").unwrap() + 1;
    session.move_cursor(line as i64, column as i64).unwrap();
    select(&mut session, 18);
    let mut key = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
    session.preview_drag(&mut key, [Some(-12.5), None]).unwrap();
    let draft_cursor = session.editor_cursor();
    assert_eq!(draft_cursor, session.cursor_byte() + 2);
    session.move_cursor_byte(0);
    assert_eq!(session.editor_cursor(), 0);
    session.move_cursor(line as i64, column as i64).unwrap();
    session.commit_edit(key).unwrap();
    assert_eq!(session.cursor_byte(), draft_cursor);
    assert_eq!((session.line, session.column), (line, column + 2));
    select(&mut session, 19);
    assert_eq!(session.undo(3).unwrap(), json!({"revision": 4, "stop": 19}));
    assert_eq!((session.line, session.column), (line, column));
    assert_eq!(session.current(), ETCHED);

    let mut key = session.begin_drag(4, 4, 19, 18, "control1").unwrap();
    session.preview_drag(&mut key, [Some(-15.0), None]).unwrap();
    assert_eq!(
        {
            session.commit_edit(key).unwrap();
            session.displayed_stop()
        },
        json!({"revision": 4, "stop": 19})
    );
    assert_eq!(session.redo(4).unwrap(), json!({"revision": 6, "stop": 19}));
    assert!(session.current().contains("control1 = (-12.5mm, 8mm)"));
    assert_eq!((session.line, session.column), (line, column + 2));
}

#[test]
fn failed_steps_preserve_the_position_and_an_incomplete_whole_edit_keeps_the_old_view() {
    let text = include_str!("../../../lang/tests/fixtures/compact-prism.scriptsaber");
    let mut session = Session::new("working.scriptsaber", text).unwrap();
    let mut out = Vec::new();
    let final_stop = session.steps().steps.len();
    session.step(Some(final_stop), record(&mut out)).unwrap();
    session.move_cursor(4, 2).unwrap();
    let selected = session.snapshot().unwrap();
    let original_output = out.clone();
    assert!(session.step(None, record(&mut out)).is_err());
    assert!(session.step(Some(99), record(&mut out)).is_err());
    assert!(
        session
            .step(Some(0), |_| Err("output failed".into()))
            .is_err()
    );
    assert_eq!(session.snapshot().unwrap(), selected);
    assert_eq!(out, original_output);

    session.replace(text).unwrap();
    assert_eq!(session.preview.displayed.stop(), final_stop);
    assert_eq!((session.line, session.column), (1, 1));

    session.replace("blade {\n    delete missing\n}\n").unwrap();
    assert_eq!(session.preview.displayed.stop(), final_stop);
    assert!(session.preview.is_stale());
    assert!(session.step(None, record(&mut out)).is_err());
    assert_eq!(out, original_output);
    session.step(Some(0), record(&mut out)).unwrap();
    assert_eq!(session.status()["displayedStop"]["revision"], 1);
    assert_eq!(session.status()["displayedStop"]["stop"], 0);
    assert_eq!(
        session.status()["displayedStop"]["requestedStop"],
        final_stop
    );
}

#[test]
fn drag_cancellation_and_interruption_keep_independent_step_navigation() {
    let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();

    select(&mut session, 18);
    let mut key = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
    session.preview_drag(&mut key, [Some(-12.0), None]).unwrap();
    assert!(
        session
            .step_current_with(0, |_| panic!("draft is active"))
            .is_err()
    );
    select(&mut session, 19);
    assert_eq!(
        {
            session.cancel_edit(key).unwrap();
            session.displayed_stop()
        },
        json!({"revision": 1, "stop": 19})
    );

    select(&mut session, 18);
    let mut key = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
    session.preview_drag(&mut key, [Some(-12.0), None]).unwrap();
    select(&mut session, 19);
    let offset = ETCHED.find("40mm").unwrap();
    let edit = session
        .apply_ranges(
            1,
            vec![Replacement {
                range: offset..offset + 4,
                text: "0mm".into(),
            }],
        )
        .unwrap();
    assert_eq!(edit["currentRevision"], 4);
    assert_eq!(edit["revision"], 1);
    assert_eq!(edit["stop"], 19);
    assert!(session.commit_edit(key).is_err());
    assert_eq!(
        session.controls().unwrap()["controls"][1]["positionMm"],
        json!([-15.0, 8.0])
    );
    assert_eq!(session.undo(4).unwrap(), json!({"revision": 5, "stop": 19}));
}

#[test]
fn rejected_ranges_and_xy_motion_leave_the_latest_draft_commit_eligible() {
    let text = format!(
        "let shared = 8mm\n{}",
        ETCHED.replace("(-15mm, 8mm)", "(-15mm, shared)")
    );
    let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
    select(&mut session, 18);
    let mut key = session.begin_drag(1, 1, 18, 18, "control1").unwrap();
    session.preview_drag(&mut key, [Some(-12.0), None]).unwrap();
    let controls = session.controls().unwrap();

    assert!(
        session
            .replace_range(text.len()..text.len() + 1, "!".into())
            .is_err()
    );
    assert!(session.apply_ranges(2, Vec::new()).is_err());
    let error = session
        .preview_drag(&mut key, [Some(-11.0), Some(8.0)])
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("coordinate Y has no directly editable literal")
    );
    assert_eq!(session.controls().unwrap(), controls);
    assert_eq!(session.current(), text);
    assert!(session.undo(1).is_err());
    assert_eq!(
        {
            session.commit_edit(key).unwrap();
            session.displayed_stop()
        },
        json!({"revision": 3, "stop": 18})
    );
    assert_eq!(session.current(), text.replacen("-15mm", "-12mm", 1));
    session.undo(3).unwrap();
    assert_eq!(session.current(), text);
}

#[test]
fn a_candidate_that_breaks_the_section_cannot_be_committed() {
    let text = "blade { let shape = path2(0mm, 0mm).lineTo(5mm, 0mm).lineTo(0mm, 5mm).close() let body = shape.extrude(50mm) }\ngrip {}\ntrail {}";
    let mut session = Session::new("working.scriptsaber", text).unwrap();
    select(&mut session, 3);
    let controls = session.controls().unwrap();
    let mut key = session.begin_drag(1, 1, 3, 3, "end").unwrap();
    session.preview_drag(&mut key, [None, Some(4.0)]).unwrap();
    let stale = key;
    let invalid = session.preview_drag(&mut key, [None, Some(0.0)]).unwrap();
    assert_eq!(invalid, super::EditState::Invalid);
    assert!(session.commit_edit(stale).is_err());
    assert!(
        session
            .commit_edit(key)
            .unwrap_err()
            .to_string()
            .contains("nonzero area")
    );

    assert_eq!(session.current(), text);
    assert_eq!(session.displayed_stop(), json!({"revision": 1, "stop": 3}));
    assert_eq!(session.controls().unwrap(), controls);
    assert!(session.undo(1).is_err());
}

#[test]
fn a_repaired_control_can_commit_with_an_independent_diagnostic_beyond_it() {
    let path = "let edge = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()";
    for (rest, operation) in [
        ("delete missing", "delete"),
        ("let bad = box(1s, 1mm, 1mm)", "box"),
        (
            "let other = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()",
            "close",
        ),
        (
            "let body = edge.extrude(50mm).material(missing)",
            "material",
        ),
        (
            "let body = edge.extrude(50mm).move(z = 100000000000m)",
            "move",
        ),
    ] {
        let text = format!("blade {{ {path} {rest} }}\ngrip {{}}\ntrail {{}}");
        let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
        select(&mut session, 3);
        let mut key = session.begin_drag(1, 1, 3, 3, "end").unwrap();
        let state = session.preview_drag(&mut key, [None, Some(2.0)]).unwrap();
        assert_eq!(state, super::EditState::Committable);
        assert_eq!(
            session.displayed_stop()["evaluationStopped"]["operation"]["name"],
            operation
        );
        session.commit_edit(key).unwrap();
        let committed = session.displayed_stop();
        assert_eq!(committed["revision"], 3);
        assert_eq!(committed["stop"], 3);
        assert_eq!(
            session.current(),
            text.replacen("lineTo(2mm, 0mm)", "lineTo(2mm, 2mm)", 1)
        );
    }
}

#[test]
fn a_repair_cannot_commit_geometry_that_breaks_a_dependent_mesh() {
    let path = "let edge = path2(0mm, 0mm).lineTo(1mm, 0mm).lineTo(2mm, 0mm).close()";
    for (mesh, operation) in [
        ("edge.extrude(50mm, endScale = 0.25)", "extrude"),
        ("edge.extrude(50mm).move(y = 1mm)", "move"),
    ] {
        let text = format!("blade {{ {path} let body = {mesh} }}\ngrip {{}}\ntrail {{}}");
        let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
        select(&mut session, 3);
        let mut key = session.begin_drag(1, 1, 3, 3, "end").unwrap();
        let state = session.preview_drag(&mut key, [None, Some(1e-42)]).unwrap();
        assert_eq!(
            session.displayed_stop()["evaluationStopped"]["operation"]["name"],
            operation
        );
        assert_eq!(state, super::EditState::Invalid);
        assert!(session.commit_edit(key).is_err());
        assert_eq!(session.current(), text);
        let mut key = session.begin_drag(1, 1, 3, 3, "end").unwrap();
        session.preview_drag(&mut key, [None, Some(2.0)]).unwrap();
        assert_eq!(
            {
                session.commit_edit(key).unwrap();
                session.displayed_stop()
            },
            json!({"revision": 4, "stop": 3})
        );
    }
}

#[test]
fn a_collapsed_call_anchor_survives_until_its_name_is_typed_again() {
    let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
    select(&mut session, 16);
    let name = "move(z = 350mm)";
    let start = ETCHED.find(name).unwrap();
    let result = session
        .apply_ranges(
            1,
            vec![Replacement {
                range: start..start + name.len(),
                text: String::new(),
            }],
        )
        .unwrap();
    assert_eq!(result["stop"], 15);
    assert_eq!(result["requestedStop"], 16);
    assert!(result["stopResetReason"].is_null());

    let result = session
        .apply_ranges(
            2,
            vec![Replacement {
                range: start..start,
                text: "move(z = 351mm)".into(),
            }],
        )
        .unwrap();
    assert_eq!(result, json!({"revision": 3, "stop": 16}));
}

#[test]
fn renaming_a_binding_and_an_argument_keeps_the_call_selected() {
    let mut session = Session::new("etched.scriptsaber", ETCHED).unwrap();
    select(&mut session, 18);

    let declaration = ETCHED.find("let section").unwrap() + "let ".len();
    let use_site = ETCHED.find("section.extrude").unwrap();
    let control = ETCHED.find("-15mm").unwrap();
    let changes = vec![
        Replacement {
            range: declaration..declaration + "section".len(),
            text: "profile".into(),
        },
        Replacement {
            range: control..control + "-15".len(),
            text: "-13.5".into(),
        },
        Replacement {
            range: use_site..use_site + "section".len(),
            text: "profile".into(),
        },
    ];
    let result = session.apply_ranges(1, changes).unwrap();
    assert_eq!(result, json!({"revision": 2, "stop": 18}));
    let step = &session.preview.displayed.geometry.steps[17];
    assert_eq!(
        (&*step.target, &*step.operation),
        ("blade.profile", "cubicTo")
    );
}

#[test]
fn a_step_past_the_successful_prefix_reports_why_evaluation_stopped() {
    let call = "section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
    let text = ETCHED.replacen(call, "section.", 1);
    let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
    let steps = session.steps();
    assert_eq!(steps.entries().count(), 20);
    let halt = steps.metadata()["evaluationStopped"].clone();
    assert_eq!(
        halt["range"]["start"],
        text.find("section.").unwrap() + "section.".len()
    );
    assert_eq!(
        (halt["line"].as_u64(), halt["column"].as_u64()),
        (Some(32), Some(24))
    );

    let mut output = Vec::new();
    session.step(Some(20), record(&mut output)).unwrap();
    let status = session.status();
    assert_eq!(status["evaluationStopped"], halt);
    assert_eq!(output[0]["evaluationStopped"], halt);

    let old_output = output.clone();
    for stop in [None, Some(21)] {
        let error = session
            .step(stop, record(&mut output))
            .unwrap_err()
            .to_string();
        assert!(error.contains("after geometry stop 20 on line 32, column 24"));
        assert!(error.contains(halt["message"].as_str().unwrap()));
    }
    assert_eq!(session.status(), status);
    assert_eq!(output, old_output);
}

#[test]
fn a_cursor_inside_a_replacement_is_clamped_to_a_unicode_boundary() {
    let text = format!("// abcd\r\n{ETCHED}");
    let mut session = Session::new("working.scriptsaber", text.as_str()).unwrap();
    session.move_cursor(1, 5).unwrap();
    session.replace_range(3..7, "刀c".into()).unwrap();
    assert_eq!(session.status()["cursor"], json!({"line": 1, "column": 4}));
    assert!(session.current().starts_with("// 刀c\r\n"));
}

fn select(session: &mut Session, stop: usize) {
    session.step(Some(stop), |_| Ok(())).unwrap();
}

fn record(out: &mut Vec<Json>) -> impl FnOnce(Json) -> Result<()> + '_ {
    |view| {
        out.push(view);
        Ok(())
    }
}

#[test]
fn range_edits_validate_candidates_and_preserve_history() {
    let source = "// 刀\nblade {} grip {} trail {}";
    let mut session = Session::new("test.scriptsaber", source).unwrap();
    assert!(session.begin_range(2, 3..6).is_err());
    assert!(session.begin_range(1, 4..6).is_err());
    let mut key = session.begin_range(1, 3..6).unwrap();
    assert!(session.begin_range(1, 0..0).is_err());
    session.preview_range(&mut key, "A".into()).unwrap();
    let stale = key;
    session.preview_range(&mut key, "B".into()).unwrap();
    assert!(session.commit_edit(stale).is_err());
    assert_eq!(session.editor_source(), source.replace("刀", "B"));
    assert!(
        session
            .preview_range(&mut key, " ".repeat(scriptsaber_abi::MAX_SOURCE_BYTES))
            .is_err()
    );
    assert_eq!(
        session.edit_state(key).unwrap(),
        super::EditState::Committable
    );
    session.commit_edit(key).unwrap();
    assert_eq!(session.current(), source.replace("刀", "B"));
    session.undo(session.revision()).unwrap();
    let rev = session.revision();
    let before = session.displayed_stop();
    for cancel in [true, false] {
        let mut key = session.begin_range(rev, 3..6).unwrap();
        session.preview_range(&mut key, "C".into()).unwrap();
        if cancel {
            session.cancel_edit(key).unwrap()
        } else {
            session.preview_range(&mut key, "刀".into()).unwrap();
            session.commit_edit(key).unwrap()
        }
        assert_eq!(session.current(), source);
        assert_eq!(session.displayed_stop(), before);
        assert!(session.undo(rev).is_err());
    }
    session.redo(rev).unwrap();
    assert_eq!(session.current(), source.replace("刀", "B"));
    let key = session.begin_range(session.revision(), 0..0).unwrap();
    session.replace(source).unwrap();
    assert!(session.commit_edit(key).is_err());
    assert!(!session.is_editing());
}
