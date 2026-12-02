use std::fs;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;
use toml::Table;

#[path = "cli/engine_actions.rs"]
mod engine_actions;
#[path = "cli/handoff.rs"]
mod handoff;
#[path = "cli/incomplete_source.rs"]
mod incomplete_source;
#[path = "cli/render.rs"]
mod render;

const SOURCE: &str = "my saber.scriptsaber";
const REPLACEMENT: &str = "new buffer.scriptsaber";
const ORIGINAL: &str =
    "\u{feff}blade {\r\n    // 開いた内容 \"引用\"\r\n    let body = box(1mm, 1mm, 1mm)\r\n}\r\n";
const EDITED: &str = "刀😀\r\n// \"\"\" ''' \\ \t\u{7f}\r最後\n";
const ETCHED: &str = include_str!("../../../examples/etched-saber.scriptsaber");

struct Studio {
    directory: TempDir,
}

impl Studio {
    fn new() -> Self {
        let studio = Self {
            directory: tempfile::tempdir().unwrap(),
        };
        studio.write(SOURCE, ORIGINAL);
        studio.write(REPLACEMENT, EDITED);
        studio
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        fs::write(self.path(name), content).unwrap();
    }

    fn source(&self) -> Vec<u8> {
        fs::read(self.path(SOURCE)).unwrap()
    }

    fn start(&self, args: &[&str], commands: &str) -> Child {
        let mut process = Command::new(env!("CARGO_BIN_EXE_scriptsaber-studio"))
            .args(args)
            .current_dir(self.directory.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = process.stdin.take().unwrap().write_all(commands.as_bytes());
        // A rejected invocation can close stdin before the commands are sent.
        // The caller checks its exit status and diagnostic from the process output.
        if let Err(error) = input {
            assert_eq!(error.kind(), ErrorKind::BrokenPipe, "{error}");
        }
        process
    }

    fn run(&self, args: &[&str], commands: &str) -> Output {
        self.start(args, commands).wait_with_output().unwrap()
    }

    fn success(&self, args: &[&str], commands: &str) -> String {
        let result = self.run(args, commands);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(result.stderr.is_empty());
        String::from_utf8(result.stdout).unwrap()
    }

    fn failure(&self, args: &[&str], commands: &str, diagnostic: &str) {
        let result = self.run(args, commands);
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(stderr.contains(diagnostic), "{stderr}");
    }
}

fn table(text: &str) -> Table {
    text.parse().unwrap()
}

fn assert_clean_dump(dump: &str, expected: &str) {
    let session = table(dump);
    assert_eq!(session["document"]["saved"], session["document"]["current"]);
    let sources = session["sources"].as_table().unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources["source_1"].as_str(), Some(expected));
}

#[test]
fn unsaved_state_round_trips_in_a_new_process() {
    let studio = Studio::new();
    let dump = studio.success(
        &["open", SOURCE],
        &format!("replace {REPLACEMENT}\ncursor 1 3\ndump\n"),
    );
    let state = table(&dump);
    assert!(dump.contains("source_1 = \"\"\"\n\u{feff}blade {\\r\n    // "));
    assert_eq!(state["format"].as_str(), Some("scriptsaber-studio-state"));
    assert_eq!(state["version"].as_integer(), Some(5));
    assert_eq!(state["document"]["name"].as_str(), Some(SOURCE));
    assert_eq!(state["document"]["saved"].as_str(), Some("source_1"));
    assert_eq!(state["document"]["current"].as_str(), Some("source_2"));
    assert_eq!(state["sources"]["source_1"].as_str(), Some(ORIGINAL));
    assert_eq!(state["sources"]["source_2"].as_str(), Some(EDITED));
    assert_eq!(state["cursor"]["line"].as_integer(), Some(1));
    assert_eq!(state["cursor"]["column"].as_integer(), Some(3));
    assert_eq!(
        state["execution"]["displayed_source"].as_str(),
        Some("source_2")
    );
    assert_eq!(state["execution"]["displayed_stop"].as_integer(), Some(0));
    assert!(state["execution"].get("requested").is_none());
    assert!(!state.contains_key("view"));
    assert_eq!(studio.source(), ORIGINAL.as_bytes());

    studio.write("handoff.toml", &dump);
    fs::remove_file(studio.path(SOURCE)).unwrap();
    assert_eq!(studio.success(&["restore", "handoff.toml"], "dump\n"), dump);
    assert_eq!(
        studio.success(&["restore", "handoff.toml"], "show\n"),
        EDITED
    );
    assert!(!studio.path(SOURCE).exists());
}

#[test]
fn check_lists_surviving_meshes_from_the_current_buffer_in_source_order() {
    let studio = Studio::new();
    studio.write(REPLACEMENT, ETCHED);
    let output = studio.success(
        &["open", SOURCE],
        &format!("replace {REPLACEMENT}\ncursor 4 1\ndump before.toml\ncheck\ndump\n"),
    );
    let (result, snapshot) = output.split_once('\n').unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(result).unwrap(),
        json!({"meshes": ["blade.body", "blade.rib", "grip.handle", "grip.collar"]})
    );
    assert_eq!(
        fs::read_to_string(studio.path("before.toml")).unwrap(),
        snapshot
    );
    assert_eq!(studio.source(), ORIGINAL.as_bytes());

    fs::remove_file(studio.path(SOURCE)).unwrap();
    assert_eq!(
        studio.success(&["restore", "before.toml"], "check\ndump\n"),
        output
    );
}

#[test]
fn check_reports_the_first_core_diagnostic_and_stops_the_batch() {
    let studio = Studio::new();
    let valid = include_str!("../../../examples/compact-prism-core.scriptsaber");
    studio.write(SOURCE, valid);
    studio.write(
        REPLACEMENT,
        "\u{feff}// 刀😀\r\nblade {\r\n    let body = box(1mm, 1mm, 1mm)\r\n    delete missing\r\n    delete second\r\n}\r\n",
    );
    let output = studio.run(
        &["open", SOURCE],
        &format!("replace {REPLACEMENT}\ncheck\nsave\n"),
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim_end(),
        "studio: 4:12: unknown mesh `missing`"
    );
    assert_eq!(studio.source(), valid.as_bytes());
}

#[test]
fn geometry_steps_show_each_call_and_the_geometry_at_that_point() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    let output = studio.success(
        &["open", SOURCE],
        "steps\nstep 0\nstep\nstep\nstep\nstep 6\nstep\nstep 13\ncheck\nstep\nstep 22\n",
    );
    let results: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();

    let calls = results[0]["steps"].as_array().unwrap();
    let expected_operations = [
        "box", "move", "path2", "cubicTo", "lineTo", "close", "extrude", "material", "cylinder",
        "move", "material", "color", "emission", "delete", "cylinder", "move", "material",
        "cylinder", "move", "material", "color", "let",
    ];
    assert_eq!(calls.len(), expected_operations.len());
    for (index, (call, operation)) in calls.iter().zip(expected_operations).enumerate() {
        assert_eq!(call["stop"], index + 1);
        assert_eq!(call["operation"], operation);
    }
    let source_range = |fragment: &str| {
        let start = ETCHED.find(fragment).unwrap();
        json!({"start": start, "end": start + fragment.len()})
    };
    assert_eq!(
        calls[0],
        json!({"stop": 1, "line": 28, "column": 17, "target": "blade.guide", "operation": "box",
            "nameSpan": source_range("box"), "callSpan": source_range("box(40mm, 12mm, 700mm)")})
    );
    assert_eq!(
        calls[13],
        json!({"stop": 14, "line": 44, "column": 5, "target": "blade.guide", "operation": "delete",
            "nameSpan": source_range("delete"), "callSpan": source_range("delete guide")})
    );

    assert_eq!(
        results[1],
        json!({"stop": 0, "total": 22, "call": null, "meshes": [], "sections": []})
    );
    assert_eq!(results[2]["call"], calls[0]);
    assert_eq!(
        results[2]["meshes"][0]["boundsMm"],
        json!([[-20.0, -6.0, -350.0], [20.0, 6.0, 350.0]])
    );
    assert_eq!(
        results[3]["meshes"][0]["boundsMm"],
        json!([[-20.0, -6.0, 0.0], [20.0, 6.0, 700.0]])
    );
    assert_eq!(
        results[4]["sections"][0],
        json!({"name": "blade.section", "points": 1, "closed": false,
            "boundsMm": [[-20.0, 0.0], [-20.0, 0.0]], "sizeMm": [0.0, 0.0]})
    );
    assert_eq!(results[5]["sections"][0]["closed"], true);
    assert_eq!(results[5]["sections"][0]["sizeMm"], json!([40.0, 11.0]));
    assert_eq!(
        results[6]["meshes"][1],
        json!({"name": "blade.body", "boundsMm": [[-20.0, -5.0, 0.0], [20.0, 6.0, 700.0]],
            "sizeMm": [40.0, 11.0, 700.0], "endScale": 0.15})
    );

    let names = |view: &Value| {
        let names: Vec<_> = view["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|mesh| &mesh["name"])
            .collect();
        json!(names)
    };
    assert_eq!(
        names(&results[7]),
        json!(["blade.guide", "blade.body", "blade.rib"])
    );
    assert_eq!(names(&results[9]), json!(["blade.body", "blade.rib"]));
    assert_eq!(names(&results[10]), results[8]["meshes"]);
}

#[test]
fn geometry_step_and_cursor_restore_independently_from_unsaved_text() {
    let studio = Studio::new();
    studio.write(REPLACEMENT, ETCHED);
    let output = studio.success(
        &["open", SOURCE],
        &format!("replace {REPLACEMENT}\nstep 13\ncursor 31 4\nsteps\ndump handoff.toml\nstep\n"),
    );
    assert_eq!(studio.source(), ORIGINAL.as_bytes());
    let snapshot = fs::read_to_string(studio.path("handoff.toml")).unwrap();
    let state = table(&snapshot);
    assert_eq!(state["version"].as_integer(), Some(5));
    let execution = &state["execution"];
    assert_eq!(execution["displayed_source"].as_str(), Some("source_2"));
    assert_eq!(execution["displayed_stop"].as_integer(), Some(13));
    assert_eq!(execution["requested"]["source"].as_str(), Some("source_2"));
    assert_eq!(execution["requested"]["stop"].as_integer(), Some(13));

    fs::remove_file(studio.path(SOURCE)).unwrap();
    fs::remove_file(studio.path(REPLACEMENT)).unwrap();
    let restore = ["restore", "handoff.toml"];
    assert_eq!(studio.success(&restore, "dump\n"), snapshot);
    let status: Value = serde_json::from_str(&studio.success(&restore, "status\n")).unwrap();
    assert_eq!(status["cursor"], json!({"line": 31, "column": 4}));
    assert_eq!(status["stop"], 13);
    assert_eq!(status["dirty"], true);
    assert_eq!(
        studio.success(&restore, "step\n").trim_end(),
        output.lines().last().unwrap()
    );
    let output = studio.success(&restore, "step 0\ndump\n");
    let reset = table(output.split_once('\n').unwrap().1);
    assert_eq!(reset["version"], state["version"]);
    assert_eq!(reset["execution"]["displayed_stop"].as_integer(), Some(0));
    assert!(reset["execution"].get("requested").is_none());
}

#[test]
fn geometry_step_validates_numbers_and_reports_the_end() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    for (commands, diagnostic) in [
        ("step 23\n", "geometry stop must be from 0 through 22"),
        (
            "step -1\n",
            "step requires a nonnegative integer stop number",
        ),
    ] {
        studio.failure(&["open", SOURCE], commands, diagnostic);
    }
    let end = studio.run(&["open", SOURCE], "step 22\nstep\n");
    assert_eq!(end.status.code(), Some(1));
    assert_eq!(String::from_utf8(end.stdout).unwrap().lines().count(), 1);
    assert!(
        String::from_utf8(end.stderr)
            .unwrap()
            .contains("already at the final geometry stop (22)")
    );
}

#[test]
fn drag_renders_drafts_and_undoes_one_exact_source_edit() {
    let studio = Studio::new();
    let source = format!(
        "\u{feff}{}",
        ETCHED
            .replace("control1 = (-15mm, 8mm)", "control1 = (-1.500cm, +008.0mm)")
            .replace('\n', "\r\n")
    );
    let edited = source.replace("-1.500cm", "-1.200cm");
    studio.write(SOURCE, &source);
    let output = studio.success(
        &["open", SOURCE],
        "step 4\ncontrols\nrender before.png\nbegin-drag 1 1 4 4 control1\n\
         preview-drag 1 1 -11 7\npreview-drag 1 2 -12 -\ncontrols\nrender draft.png\n\
         save\nstatus\ncommit-edit 1 2\ndump committed.toml\nrender commit.png\n\
         undo 4\ndump undone.toml\nrender undo.png\nredo 5\ndump redone.toml\nrender redo.png\n\
         begin-drag 6 6 4 4 control1\npreview-drag 2 1 -13 -\ncancel-edit 2\nrender canceled.png\n",
    );
    let output: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let find_control = |view: &Value| {
        view["controls"]
            .as_array()
            .unwrap()
            .iter()
            .find(|control| control["step"] == 4 && control["role"] == "control1")
            .unwrap()
            .clone()
    };
    let before = find_control(&output[1]);
    assert_eq!(
        (output[1]["revision"].as_u64(), output[1]["stop"].as_u64()),
        (Some(1), Some(4))
    );
    assert_eq!(before["positionMm"], json!([-15.0, 8.0]));
    for (axis, (number, unit)) in [("-1.500", "cm"), ("+008.0", "mm")].into_iter().enumerate() {
        let start = source.find(number).unwrap();
        assert_eq!(
            before["coordinates"][axis],
            json!({"start": start, "end": start + number.len(), "unit": unit})
        );
    }
    assert_eq!(output[2], json!({"revision": 1, "stop": 4}));
    assert_eq!(output[3], json!({"editId": 1}));
    assert_eq!(
        output[5],
        json!({"revision": 3, "stop": 4, "editId": 1, "sequence": 2})
    );
    assert_eq!(find_control(&output[6])["positionMm"], json!([-12.0, 8.0]));
    assert_eq!(output[7], json!({"revision": 3, "stop": 4}));
    assert_eq!(output[8]["dirty"], false);
    assert_eq!(output[8]["revision"], 1);
    assert_eq!(output[8]["displayedStop"], output[7]);
    assert_eq!(output[9], json!({"revision": 4, "stop": 4}));
    assert_eq!(output[11], json!({"revision": 5, "stop": 4}));
    assert_eq!(output[13], json!({"revision": 6, "stop": 4}));
    assert_eq!(output[17], json!({"revision": 6, "stop": 4}));

    assert_eq!(studio.source(), source.as_bytes());
    for path in ["committed.toml", "redone.toml"] {
        let state = table(&fs::read_to_string(studio.path(path)).unwrap());
        assert_eq!(state["sources"]["source_1"].as_str(), Some(source.as_str()));
        assert_eq!(state["sources"]["source_2"].as_str(), Some(edited.as_str()));
        assert_eq!(state["execution"]["displayed_stop"].as_integer(), Some(4));
    }
    assert_clean_dump(
        &fs::read_to_string(studio.path("undone.toml")).unwrap(),
        &source,
    );

    let png = |path| fs::read(studio.path(path)).unwrap();
    assert_eq!(&png("before.png")[..8], b"\x89PNG\r\n\x1a\n");
    assert_ne!(png("before.png"), png("draft.png"));
    assert_eq!(png("before.png"), png("undo.png"));
    for path in ["commit.png", "redo.png", "canceled.png"] {
        assert_eq!(png("draft.png"), png(path));
    }
}

#[test]
fn drag_preserves_long_fractional_padding() {
    let studio = Studio::new();
    let old_number = format!("-15.{}mm", "0".repeat(65_536));
    let new_number = format!("-12.{}mm", "0".repeat(65_536));
    let source = ETCHED.replace("-15mm", &old_number);
    studio.write(SOURCE, &source);
    studio.success(
        &["open", SOURCE],
        "step 4\nbegin-drag 1 1 4 4 control1\npreview-drag 1 1 -12 -\ncommit-edit 1 1\nsave\n",
    );
    assert_eq!(
        studio.source(),
        source.replace(&old_number, &new_number).as_bytes()
    );
}

#[test]
fn render_refuses_existing_paths_including_source_and_state_aliases() {
    let studio = Studio::new();
    studio.write(SOURCE, ETCHED);
    fs::hard_link(studio.path(SOURCE), studio.path("source alias.png")).unwrap();
    studio.failure(
        &["open", SOURCE],
        "render source alias.png\n",
        "different from the source and session files",
    );
    studio.success(&["open", SOURCE], "dump state.toml\n");
    let state = fs::read(studio.path("state.toml")).unwrap();
    studio.failure(
        &["restore", "state.toml"],
        "render state.toml\n",
        "different from the source and session files",
    );
    studio.failure(
        &[
            "restore",
            "state.toml",
            "--source",
            "new source.scriptsaber",
        ],
        "render new source.scriptsaber\n",
        "different from the source and session files",
    );
    assert!(!studio.path("new source.scriptsaber").exists());
    assert_eq!(fs::read(studio.path("state.toml")).unwrap(), state);
    assert_eq!(studio.source(), ETCHED.as_bytes());

    studio.success(&["open", SOURCE], "render view.png\n");
    let view = fs::read(studio.path("view.png")).unwrap();
    let output = studio.run(&["open", SOURCE], "step 4\nrender view.png\n");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("view.png"));
    assert_eq!(fs::read(studio.path("view.png")).unwrap(), view);
}

#[test]
fn open_and_successful_save_write_a_single_copy_of_the_body() {
    let studio = Studio::new();
    let dump = studio.success(&["open", SOURCE], "dump\n");
    assert_clean_dump(&dump, ORIGINAL);
    let output = studio.success(
        &["open", SOURCE],
        &format!("replace {REPLACEMENT}\nsave\nstatus\ndump\n"),
    );
    let (status, dump) = output.split_once('\n').unwrap();
    let status: Value = serde_json::from_str(status).unwrap();
    assert_eq!(status["dirty"], false);
    assert_clean_dump(dump, EDITED);
    assert_eq!(studio.source(), EDITED.as_bytes());
}

#[test]
fn lf_source_stays_readable_and_preserves_leading_lf_and_trailing_quotes() {
    let studio = Studio::new();
    let source = "\n刀😀\n末尾 ''";
    studio.write(SOURCE, source);
    let dump = studio.success(&["open", SOURCE], "dump\n");
    assert!(dump.contains(&format!("source_1 = '''\n{source}'''\n")));
    assert_clean_dump(&dump, source);
}

#[test]
fn cursor_counts_unicode_scalars_and_preserves_all_line_endings() {
    let studio = Studio::new();
    let source = "\u{feff}A\r\n😀\u{301}\r末尾\n";
    studio.write(SOURCE, source);
    let output = studio.success(
        &["open", SOURCE],
        "cursor 2 3\nstatus\ncursor 3 3\nstatus\ncursor 4 1\nstatus\ncursor 1 2\ndump\n",
    );
    let mut parts = output.splitn(4, '\n');
    for (line, column) in [(2, 3), (3, 3), (4, 1)] {
        let status: Value = serde_json::from_str(parts.next().unwrap()).unwrap();
        assert_eq!(status["cursor"], json!({"line": line, "column": column}));
    }
    let dump = parts.next().unwrap();
    let state = table(dump);
    assert_eq!(state["cursor"]["line"].as_integer(), Some(1));
    assert_eq!(state["cursor"]["column"].as_integer(), Some(2));
    assert_clean_dump(dump, source);
    studio.failure(&["open", SOURCE], "cursor 1 3\n", "cursor column");
    studio.failure(&["open", SOURCE], "cursor 5 1\n", "cursor line");
}

#[test]
fn restoring_to_a_destination_requires_explicit_save() {
    let studio = Studio::new();
    let output = studio.success(
        &["open", SOURCE],
        &format!("replace {REPLACEMENT}\ndump my handoff.toml\n"),
    );
    assert!(output.is_empty());
    let with_source = ["restore", "my handoff.toml", "--source", SOURCE];
    let status = studio.success(&with_source, "status\n");
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["dirty"], true);
    assert_eq!(status["name"], SOURCE);
    assert_eq!(
        status["source"],
        dunce::canonicalize(studio.path(SOURCE))
            .unwrap()
            .to_str()
            .unwrap()
    );
    assert_eq!(studio.source(), ORIGINAL.as_bytes());

    studio.failure(&["restore", "my handoff.toml"], "save\n", "--source");
    assert_eq!(studio.source(), ORIGINAL.as_bytes());
    let dump = studio.success(&with_source, "save\ndump\n");
    assert_clean_dump(&dump, EDITED);
    assert_eq!(studio.source(), EDITED.as_bytes());
}

#[test]
fn restores_a_bom_prefixed_state_file_to_a_new_source() {
    let studio = Studio::new();
    let state = "\u{feff}\
        format = \"scriptsaber-studio-state\"\r\n\
        version = 5\r\n\
        [document]\r\n\
        name = \"元の名前.scriptsaber\"\r\n\
        saved = \"old\"\r\n\
        current = \"new\"\r\n\
        [cursor]\r\n\
        line = 2\r\n\
        column = 2\r\n\
        [execution]\r\n\
        displayed_source = \"new\"\r\n\
        displayed_stop = 0\r\n\
        [sources]\r\n\
        old = 'first'\r\n\
        new = \"\"\"\r\n\
        first\\r\r\n\
        😀\"\"\"\r\n";
    studio.write("state.toml", state);
    let args = ["restore", "state.toml", "--source", "復元先.scriptsaber"];
    assert_eq!(studio.success(&args, "show\n"), "first\r\n😀");
    assert!(!studio.path("復元先.scriptsaber").exists());
    assert_clean_dump(&studio.success(&args, "save\ndump\n"), "first\r\n😀");
    assert_eq!(
        fs::read(studio.path("復元先.scriptsaber")).unwrap(),
        "first\r\n😀".as_bytes()
    );
    assert_eq!(
        fs::read(studio.path("state.toml")).unwrap(),
        state.as_bytes()
    );
}

#[test]
fn rejects_source_aliases_as_state_destinations_and_stops_the_batch() {
    let studio = Studio::new();
    fs::hard_link(studio.path(SOURCE), studio.path("alias.toml")).unwrap();
    for destination in [SOURCE, "alias.toml"] {
        studio.failure(
            &["open", SOURCE],
            &format!("replace {REPLACEMENT}\ndump {destination}\nsave\n"),
            "different from the source file",
        );
    }
    assert_eq!(studio.source(), ORIGINAL.as_bytes());
    assert_eq!(
        fs::read(studio.path("alias.toml")).unwrap(),
        ORIGINAL.as_bytes()
    );

    studio.success(&["open", SOURCE], "dump state.toml\n");
    fs::hard_link(
        studio.path("state.toml"),
        studio.path("state-copy.scriptsaber"),
    )
    .unwrap();
    studio.failure(
        &[
            "restore",
            "state.toml",
            "--source",
            "state-copy.scriptsaber",
        ],
        "save\n",
        "source file and state file must be different",
    );
}

#[test]
fn rejects_malformed_state_before_running_commands() {
    let studio = Studio::new();
    let dump = studio.success(&["open", SOURCE], "dump\n");
    let with_unknown_execution_field = dump.replacen("[execution]\n", "[execution]\ntime = 0\n", 1);
    let mut without_execution = dump.clone();
    without_execution.replace_range(
        dump.find("[execution]\n").unwrap()..dump.find("[sources]\n").unwrap(),
        "",
    );
    let states = [
        (
            dump.replace("current = \"source_1\"", "current = \"missing\""),
            "document.current",
        ),
        (
            with_unknown_execution_field,
            "unsupported fields in [execution]: time",
        ),
        (without_execution, "state requires a [execution] table"),
        (
            dump.replacen("version = 5\n", "version = 5\nview = true\n", 1),
            "state requires a [view] table",
        ),
        (dump.replace("column = 1", "column = true"), "cursor column"),
    ];
    let unsupported_versions = [1, 2, 3, 4, 6].map(|version| {
        (
            dump.replacen("version = 5", &format!("version = {version}"), 1),
            "unsupported state version",
        )
    });
    for (invalid, diagnostic) in states.into_iter().chain(unsupported_versions) {
        studio.write("invalid.toml", invalid);
        studio.failure(
            &["restore", "invalid.toml", "--source", SOURCE],
            "save\n",
            diagnostic,
        );
        assert_eq!(studio.source(), ORIGINAL.as_bytes());
    }
}

#[cfg(windows)]
#[test]
fn rejects_a_case_alias_of_a_new_source_as_the_state_destination() {
    let studio = Studio::new();
    studio.success(&["open", SOURCE], "dump state.toml\n");
    studio.failure(
        &["restore", "state.toml", "--source", "Édit.scriptsaber"],
        "dump édit.SCRIPTSABER\nsave\n",
        "different from the source file",
    );
    assert!(!studio.path("Édit.scriptsaber").exists());
}

#[cfg(unix)]
#[test]
fn rejects_a_fifo_as_the_state_destination_without_waiting() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::time::{Duration, Instant};

    let studio = Studio::new();
    let fifo = CString::new(studio.path("state.fifo").as_os_str().as_bytes()).unwrap();
    // The C path buffer is nul-terminated and remains live for this call.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let mut process = studio.start(&["open", SOURCE], "dump state.fifo\n");
    let deadline = Instant::now() + Duration::from_secs(5);
    while process.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = process.kill();
            let _ = process.wait();
            panic!("dump did not reject a FIFO without a reader or writer");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = process.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("not a regular file"));
}

#[test]
fn rejects_invalid_utf8_without_saving_a_replacement() {
    let studio = Studio::new();
    studio.write(REPLACEMENT, [0xff]);
    studio.failure(
        &["open", SOURCE],
        &format!("replace {REPLACEMENT}\nsave\n"),
        "valid UTF-8",
    );
    assert_eq!(studio.source(), ORIGINAL.as_bytes());
}

#[test]
fn rejects_an_option_in_place_of_the_restore_destination() {
    let studio = Studio::new();
    studio.success(&["open", SOURCE], "dump state.toml\n");
    let output = studio.run(&["restore", "state.toml", "--source", "--help"], "save\n");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--source requires a file path"));
    assert!(!studio.path("--help").exists());
}
