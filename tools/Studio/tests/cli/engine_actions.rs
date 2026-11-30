use super::*;

fn replies(stdout: &str) -> Vec<Value> {
    stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn view_controls_survive_text_history_and_geometry_steps_and_reset_independently() {
    let studio = Studio::new();
    let edit = json!([{"start":0,"end":0,"text":"// Editing while the view is fixed\n"}]);
    let output = studio.success(
        &["example", "etched-saber"],
        &format!(
            "camera set 30 -5 12 1.4 0.05 0.01 0.3\n\
             pose left set false -0.01 0.16 0.05 2 3 4\n\
             pose right set true 0.02 -0.15 -0.02 -2 -3 -4\n\
             speed left 8\nspeed right 2\nframe on\nstep 4\n\
             replace-text 1 {edit}\nundo 2\nstep 5\n\
             camera\npose left\npose right\nspeed left\nspeed right\nframe\n\
             pose left reset\nspeed left\ncamera reset\nframe off\n"
        ),
    );
    let reply = replies(&output);
    assert_eq!(reply[0], reply[10]);
    assert_eq!(reply[0]["targetM"], json!([0.05, 0.01, 0.3]));
    assert_eq!(reply[0]["rollDeg"], 12.0);
    assert_eq!(reply[11]["visible"], false);
    assert_eq!(reply[11]["positionM"], reply[1]["positionM"]);
    assert_eq!(reply[11]["speedMps"], 8.0);
    assert_eq!(reply[12]["positionM"], reply[2]["positionM"]);
    assert_eq!(reply[12]["speedMps"], 2.0);
    assert_eq!(reply[3], reply[13]);
    assert_eq!(reply[4], reply[14]);
    assert_eq!(reply[5], reply[15]);
    assert_eq!(reply[16]["visible"], true);
    assert_eq!(reply[17]["speedMps"], 8.0);
    assert_eq!(reply[18]["distanceM"], 1.0);
    assert_eq!(reply[19]["enabled"], false);
    assert_eq!(reply[9]["stop"], 5);

    for (command, diagnostic) in [
        ("camera set 0 -5 12 0", "camera distance"),
        ("pose left set true 0 inf 0 0 0 0", "saber position"),
        ("pose right set true 0 0 0 0 361 0", "saber rotation"),
        ("speed left -0.1", "saber speed"),
        ("speed right NaN", "saber speed"),
    ] {
        studio.failure(
            &["example", "etched-saber"],
            &format!("{command}\n"),
            diagnostic,
        );
    }
}

#[test]
fn restores_view_and_an_older_display_without_the_original_file() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let offset = ETCHED.find("40mm").unwrap();
    let edit = json!([{"start":offset,"end":offset+4,"text":"0mm"}]);
    let before = replies(&studio.success(
        &["open", SOURCE],
        &format!(
            "camera set -5 18 0 1.1\npose right set false 0 -0.15 0 0 5 2\n\
             speed left 8\nframe on\nstep 4\nreplace-text 1 {edit}\ndump view.toml\nstatus\n"
        ),
    ));
    let snapshot = fs::read_to_string(studio.path("view.toml")).unwrap();
    let state = table(&snapshot);
    assert_eq!(state["version"].as_integer(), Some(4));
    assert_eq!(state["view"]["right"]["visible"].as_bool(), Some(false));
    assert_ne!(
        state["document"]["current"],
        state["execution"]["displayed_source"]
    );
    fs::remove_file(studio.path(SOURCE)).unwrap();
    let after = replies(&studio.success(
        &["restore", "view.toml"],
        "camera\npose right\nspeed left\nframe\nstatus\ndump roundtrip.toml\n",
    ));
    assert_eq!(&before[..4], &after[..4]);
    assert_eq!(before[6]["stop"], after[4]["stop"]);
    assert_eq!(after[4]["displayedStop"]["readOnly"], true);
    assert_eq!(
        snapshot,
        fs::read_to_string(studio.path("roundtrip.toml")).unwrap()
    );

    let invalid = snapshot.replacen("speed_mps = 8.0", "speed_mps = inf", 1);
    assert_ne!(invalid, snapshot);
    studio.write("invalid.toml", invalid);
    studio.failure(&["restore", "invalid.toml"], "status\n", "saber speed");
}

#[test]
fn built_in_examples_work_without_files_and_switching_detaches_the_previous_source() {
    let studio = Studio::new();
    let listed = replies(&studio.success(&["examples"], ""));
    let examples = [
        "green-prism",
        "blade-and-grip",
        "etched-saber",
        "compact-prism-core",
        "etched-blade",
        "etched-saber-motion",
        "etched-saber-static",
    ];
    assert_eq!(listed[0]["examples"], json!(examples));
    for example in examples {
        let output =
            replies(&studio.success(&["example", example], "examples\ncheck\nstatus\nsteps\n"));
        assert_eq!(output[0], listed[0]);
        assert!(!output[1]["meshes"].as_array().unwrap().is_empty());
        assert!(output[2]["source"].is_null());
        match example {
            "green-prism" => {
                assert_eq!(output[1]["meshes"], json!(["blade.body"]));
                assert_eq!(output[3]["steps"].as_array().unwrap().len(), 4);
            }
            "blade-and-grip" => {
                assert_eq!(output[1]["meshes"], json!(["blade.body", "grip.body"]));
                assert_eq!(output[3]["steps"].as_array().unwrap().len(), 8);
            }
            "compact-prism-core" => {
                assert_eq!(output[1]["meshes"], json!(["blade.body"]));
                assert_eq!(output[3]["steps"].as_array().unwrap().len(), 2);
            }
            _ => {}
        }
    }
    studio.write("etched-saber.scriptsaber", ORIGINAL);
    let switched = studio.run(
        &["open", "etched-saber.scriptsaber"],
        "example etched-saber\nstatus\nsave\n",
    );
    assert_eq!(switched.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&switched.stderr).contains("choose where save writes"));
    let status = replies(&String::from_utf8(switched.stdout).unwrap());
    assert!(status[1]["source"].is_null());
    assert_eq!(status[1]["revision"], 2);
    assert_eq!(
        fs::read(studio.path("etched-saber.scriptsaber")).unwrap(),
        ORIGINAL.as_bytes()
    );
}

#[test]
fn ai_can_copy_state_and_apply_source_in_one_undo() {
    let studio = Studio::new();
    let changed = "// 刀 ```\r\nblade { delete missing }\r\n";
    let plain = json!(changed);
    let render_state = studio.success(
        &["open", SOURCE],
        &format!("paste-source 1 {plain}\nspeed right 3\nframe on\nai-context\n"),
    );
    assert!(render_state.contains(&format!("````scriptsaber\n{changed}````")));
    assert!(render_state.contains("unknown mesh `missing`"));
    assert!(render_state.contains("\"cursor\""));
    assert!(render_state.contains("\"displayedStop\""));
    assert!(render_state.contains("\"speedMps\": 3.0"));
    assert!(render_state.contains("```toml\nformat = \"scriptsaber-studio-state\"\nversion = 4"));

    let fenced = json!(format!(
        "First, some other data.\r\n```toml\r\nversion = 4\r\n```\r\n\r\n  ````ScriptSaber\r\n{changed}  ````\r\n"
    ));
    let edited = studio.success(&["open", SOURCE], &format!("paste-source {fenced}\nshow\n"));
    assert_eq!(edited.split_once('\n').unwrap().1, changed);
    let undo = studio.success(
        &["open", SOURCE],
        &format!("paste-source {fenced}\nundo 2\nshow\n"),
    );
    assert_eq!(undo.splitn(3, '\n').last().unwrap(), ORIGINAL);
    studio.failure(
        &["open", SOURCE],
        &format!("paste-source 2 {fenced}\n"),
        "base revision 2 is stale",
    );
    let active = studio.run(
        &["example", "etched-saber"],
        "step 4\nbegin-drag 1 1 4 4 control1\npreview-drag 1 1 -12 -\nai-context\n",
    );
    assert_eq!(active.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&active.stdout).contains("## Current source"));
    assert!(String::from_utf8_lossy(&active.stderr).contains("commit or cancel the active edit"));
}

#[test]
fn command_paste_returns_ordered_results_and_reports_the_first_error_line() {
    let studio = Studio::new();
    let commands = json!("camera set 0 0 0 1.5\r\n\r\nspeed left 8\rcursor 1 1\nframe on");
    let output = replies(&studio.success(
        &["example", "etched-saber"],
        &format!("paste-commands {commands}\nframe\n"),
    ));
    let commands = output[0]["commands"].as_array().unwrap();
    assert_eq!(commands[0]["result"]["distanceM"], 1.5);
    assert_eq!(commands[1]["line"], 3);
    assert_eq!(commands[1]["result"]["speedMps"], 8.0);
    assert!(commands[2]["result"].is_null());
    assert_eq!(commands[3]["result"], output[1]);

    let invalid = json!("frame on\n\nsave\nframe off");
    studio.failure(
        &["open", SOURCE],
        &format!("paste-commands {invalid}\n"),
        "paste-commands line 3: unknown logical command: save",
    );
    assert_eq!(studio.source(), ORIGINAL.as_bytes());
}
