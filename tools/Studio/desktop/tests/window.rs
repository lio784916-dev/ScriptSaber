#![cfg(windows)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use studio_engine::Camera;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};
use windows::core::BOOL;

#[test]
#[ignore = "requires an interactive Windows desktop with WebView2"]
fn opens_source_and_preserves_unsaved_session_when_navigation_is_blocked() {
    let test = tempfile::tempdir().unwrap();
    let executable = test.path().join("scriptsaber-studio-desktop.exe");
    let fixture = test.path().join("起動 テスト.scriptsaber");
    let report = test.path().join("report.json");
    fs::copy(
        env!("CARGO_BIN_EXE_scriptsaber-studio-desktop"),
        &executable,
    )
    .unwrap();
    let source = include_bytes!("../../../../examples/compact-prism-core.scriptsaber");
    fs::write(&fixture, source).unwrap();
    let mut child = Command::new(executable)
        .current_dir(test.path())
        .arg(&fixture)
        .arg("--smoke-test")
        .arg(&report)
        .env("SCRIPTSABER_STUDIO_TEST_BLOCKED_NAVIGATION", "1")
        .spawn()
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(45);
    let exit = loop {
        if let Some(exit) = child.try_wait().unwrap() {
            break exit;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("Studio window timed out: {:?}", fs::read_to_string(&report));
        }
        thread::sleep(Duration::from_millis(50));
    };
    let report: Value = serde_json::from_slice(
        &fs::read(&report).unwrap_or_else(|error| panic!("Studio exited {exit}: {error}")),
    )
    .unwrap();
    assert!(exit.success(), "Studio exited {exit}: {report:#}");
    assert_eq!(report["stage"], "complete");
    assert_eq!(report["ok"], true);
    assert_eq!(report["sceneDrawn"], true);
    assert_eq!(report["glError"], 0);
    assert_eq!(report["externalRequests"], report["blockedProbeRequests"]);
    assert_eq!(report["wasmRequests"], 0);
    assert_eq!(report["blockedNavigations"], 2);
    assert_eq!(report["navigation"]["sameDocument"], true);
    assert_eq!(report["navigation"]["sourcePreserved"], true);
    assert_eq!(report["navigation"]["dirty"], true);
    assert_eq!(report["ipc"]["name"], "起動 テスト.scriptsaber");
    assert_eq!(report["ipc"]["dirty"], false);
    assert_eq!(report["ipc"]["hasFile"], true);
    assert_eq!(fs::read(fixture).unwrap(), source);
    eprintln!("{report:#}");
}

#[test]
#[ignore = "requires an interactive Windows desktop with WebView2"]
fn saves_the_visible_preview_as_an_opaque_png() {
    let (folder, _temp) = test_directory("preview-png.");
    eprintln!("Desktop PNG results: {}", folder.display());
    let fixture = folder.join("Compact Prism.scriptsaber");
    let report = folder.join("report.json");
    let png = report.with_extension("preview.png");
    let executable = folder.join("scriptsaber-studio-desktop.exe");
    fs::copy(
        env!("CARGO_BIN_EXE_scriptsaber-studio-desktop"),
        &executable,
    )
    .unwrap();
    fs::write(
        &fixture,
        include_bytes!("../../../../examples/compact-prism-core.scriptsaber"),
    )
    .unwrap();
    let mut desktop = DesktopChild(
        Command::new(executable)
            .current_dir(&folder)
            .arg(&fixture)
            .arg("--smoke-test")
            .arg(&report)
            .env("SCRIPTSABER_STUDIO_TEST_PREVIEW_PNG", "1")
            .env_remove("SCRIPTSABER_STUDIO_TEST_BLOCKED_NAVIGATION")
            .env_remove("SCRIPTSABER_STUDIO_TEST_LIVE")
            .spawn()
            .unwrap(),
    );
    let observation = desktop.wait_for(&report, "preview PNG", |report| report["ok"] == true);
    assert_eq!(observation["sceneDrawn"], true);
    assert_eq!(observation["glError"], 0);
    assert_eq!(observation["externalRequests"], 0);
    assert_eq!(observation["wasmRequests"], 0);
    let preview = &observation["previewPng"];
    let width = preview["width"].as_u64().unwrap();
    let height = preview["height"].as_u64().unwrap();
    assert_eq!(preview["canvasWidth"], width);
    assert_eq!(preview["canvasHeight"], height);
    assert_eq!(preview["opaque"], width * height);
    assert!(preview["darkPixels"].as_u64().unwrap() > width * height / 2);
    assert!(preview["redPixels"].as_u64().unwrap() > 100);
    assert!(preview["bluePixels"].as_u64().unwrap() > 100);
    assert!(preview["draws"].as_u64().unwrap() > 0);
    assert_eq!(preview["uploads"], 0);
    assert_eq!(
        preview["notice"],
        "Download started for Compact Prism-preview.png."
    );

    let download = desktop.wait_for(&png.with_extension("json"), "download", |report| {
        report["state"].is_string()
    });
    assert_eq!(download["state"], "completed", "{download:#}");
    assert_eq!(download["receivedBytes"], preview["bytes"]);
    let bytes = fs::read(&png).unwrap();
    assert_eq!(bytes.len() as u64, preview["bytes"]);
    assert!(bytes.len() > 24);
    assert_eq!(&bytes[..16], b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR");
    assert_eq!(
        u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as u64,
        width
    );
    assert_eq!(
        u32::from_be_bytes(bytes[20..24].try_into().unwrap()) as u64,
        height
    );
    let checksum = bytes.iter().fold(0x811c_9dc5_u32, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    assert_eq!(preview["checksum"], checksum);
    desktop.close_window();
    assert!(desktop.wait_for_exit().success());
    assert_eq!(fs::read(&png).unwrap(), bytes);
    eprintln!("{observation:#}");
}

#[test]
#[ignore = "requires an interactive Windows desktop with WebView2 and the Windows Studio CLI"]
fn separate_cli_updates_the_same_visible_session_and_saves_source() {
    let default_cli = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../target/x86_64-pc-windows-msvc/release/scriptsaber-studio.exe");
    let cli = std::env::var_os("SCRIPTSABER_STUDIO_TEST_CLI").map_or(default_cli, PathBuf::from);
    assert!(
        cli.is_file(),
        "Build the Studio CLI or set SCRIPTSABER_STUDIO_TEST_CLI: {cli:?}"
    );
    let cli = cli.canonicalize().unwrap();
    let (folder, _temp) = test_directory("window.");
    eprintln!("Live desktop results: {}", folder.display());
    let executable = folder.join("scriptsaber-studio-desktop.exe");
    let fixture = folder.join("ライブ編集.scriptsaber");
    let report = folder.join("report.json");
    let observation = report.with_extension("live.json");
    let saved_state = folder.join("共有 セッション.toml");
    let pipe = format!(
        "scriptsaber-live-window-{}",
        folder.file_name().unwrap().to_string_lossy()
    );
    let source = format!(
        "\u{feff}{}",
        include_str!("../../../../examples/etched-saber.scriptsaber")
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
    );
    fs::copy(
        env!("CARGO_BIN_EXE_scriptsaber-studio-desktop"),
        &executable,
    )
    .unwrap();
    fs::write(&fixture, &source).unwrap();
    let mut desktop = DesktopChild(
        Command::new(executable)
            .current_dir(&folder)
            .arg(&fixture)
            .args(["--pipe", &pipe, "--smoke-test"])
            .arg(&report)
            .env("SCRIPTSABER_STUDIO_TEST_LIVE", "1")
            .env_remove("SCRIPTSABER_STUDIO_TEST_BLOCKED_NAVIGATION")
            .spawn()
            .unwrap(),
    );
    let run = |command: &str| live_cli(&cli, &pipe, command);
    let read = |command: &str| {
        let output = run(command);
        assert!(output.status.success(), "{command}: {output:?}");
        assert!(output.stderr.is_empty(), "{command}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let status = || serde_json::from_str::<Value>(&read("status")).unwrap();
    let startup = desktop.wait_for(&report, "initial scene", |report| report["ok"] == true);
    assert_eq!(startup["sceneDrawn"], true);
    assert_eq!(startup["externalRequests"], 0);
    assert_eq!(startup["wasmRequests"], 0);
    desktop.wait_for(&observation, "IME start", |ui| {
        ui["status"] == "Composing text…"
    });
    let initial = status();
    assert_eq!(initial["revision"], 1);
    assert_eq!(initial["hasFile"], true);

    // A client closing before the end of its frame must leave the listener usable.
    let mut partial = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!(r"\\.\pipe\{pipe}"))
        .unwrap();
    partial.write_all(&[100, 0, 0, 0, b's']).unwrap();
    drop(partial);
    assert_eq!(status(), initial);
    assert_error(&run("unknown-live-command"), "unknown logical command");
    let start = source.find("#2863AD").unwrap();
    let edits = json!([{ "start": start, "end": start + 7, "text": "#36DF5F" }]);
    let replace = format!("replace-text 1 {edits}");
    assert_error(&run(&replace), "Studio is busy");
    assert_eq!(read("show"), source);
    let idle = desktop.wait_for(&observation, "IME end", |ui| ui["status"] == "Engine ready");

    let edited_source = source.replace("#2863AD", "#36DF5F");
    read(&replace);
    let edit = desktop.wait_for(&observation, "editor and 3D update", |ui| {
        ui["revision"] == 2
            && ui["displayedRevision"] == 2
            && ui["dirty"] == true
            && ui["draws"].as_u64() > idle["draws"].as_u64()
            && ui["canvas"] == "drawn"
            && ui["undo"] == true
    });
    assert!(edit["code"].as_str().unwrap().contains("#36DF5F"));
    assert_eq!(edit["glError"], 0);
    let cli_context = read("ai-context");
    assert!(cli_context.contains(&edited_source));
    assert!(cli_context.contains("## Restore session"));
    let sharing = desktop.wait_for(&observation, "AI / Share prompt", |ui| {
        ui["shareOpen"] == true
            && ui["sharePrompt"]
                .as_str()
                .is_some_and(|prompt| prompt.contains("#36DF5F"))
    });
    let prompt = sharing["sharePrompt"].as_str().unwrap();
    assert!(prompt.contains("## ScriptSaber DSL Reference"));
    assert!(prompt.contains("## Verified Examples"));
    assert!(!prompt.contains("## Restore session"));
    assert!(!prompt.contains("## Current Diagnostics"));
    let source_in_textarea = edited_source.replace("\r\n", "\n");
    assert!(prompt.ends_with(&format!(
        "## Current Source\n\n```scriptsaber\n{source_in_textarea}```\n"
    )));
    assert_eq!(status()["revision"], 2);
    let frame_before_share = read("frame get");
    assert_error(&run("frame off"), "Studio is busy");
    assert_eq!(read("frame get"), frame_before_share);
    desktop.wait_for(&observation, "AI / Share closed", |ui| {
        ui["shareOpen"] == false
    });

    // A failed pasted batch still publishes its committed prefix and diagnostics.
    let start = edited_source.find("1.5mm, 680mm").unwrap();
    let invalid = json!([{ "start": start, "end": start + 5, "text": "1.5s" }]);
    let batch = json!(format!("replace-text 2 {invalid}\nunknown-live-command"));
    assert_error(
        &run(&format!("paste-commands {batch}")),
        "paste-commands line 2",
    );
    desktop.wait_for(&observation, "failed batch diagnostics", |ui| {
        ui["revision"] == 3 && ui["diagnostics"].as_u64().is_some_and(|count| count > 0)
    });
    read("undo 3");
    desktop.wait_for(&observation, "undo and redo controls", |ui| {
        ui["revision"] == 4 && ui["diagnostics"] == 0 && ui["redo"] == true
    });
    assert_eq!(read("show"), edited_source);

    read("cursor 1 4");
    desktop.wait_for(&observation, "editor cursor", |ui| ui["caretColumn"] == 4);
    read("speed right 0");
    read("frame on");
    let frame = desktop.wait_for(&observation, "frame enabled", |ui| {
        ui["frame"] == true && ui["rightSpeed"] == "0.0 m/s"
    });
    read("speed right 8");
    let speed = desktop.wait_for(&observation, "speed and 3D redraw", |ui| {
        ui["rightSpeed"] == "8.0 m/s"
            && ui["revision"] == 4
            && ui["matrix"].is_array()
            && ui["draws"].as_u64() > frame["draws"].as_u64()
    });
    assert_eq!(speed["uploads"], frame["uploads"]);
    assert_eq!(speed["caretColumn"], 4);
    let defaults = Camera::default();
    let [x, y, z] = defaults.target_m;
    read(&format!(
        "camera set {} {} {} {} {x} {y} {z}",
        defaults.yaw_deg, defaults.pitch_deg, defaults.roll_deg, defaults.distance_m
    ));
    let explicit = desktop.wait_for(&observation, "explicit default camera projection", |ui| {
        ui["fit"].is_array()
            && ui["fit"] != speed["fit"]
            && ui["draws"].as_u64() > speed["draws"].as_u64()
    });
    assert_eq!(explicit["uploads"], speed["uploads"]);
    read("camera reset");
    let auto = desktop.wait_for(&observation, "camera reset auto-fit", |ui| {
        ui["fit"] == speed["fit"] && ui["draws"].as_u64() > explicit["draws"].as_u64()
    });
    assert_eq!(auto["uploads"], explicit["uploads"]);
    read("camera set 10 20 30 2");
    let camera = desktop.wait_for(&observation, "camera redraw", |ui| {
        ui["matrix"] != auto["matrix"]
            && ui["matrix"].is_array()
            && ui["draws"].as_u64() > auto["draws"].as_u64()
    });
    assert_eq!(camera["uploads"], auto["uploads"]);

    read("swing on");
    read("swing time 0.2");
    let swing = desktop.wait_for(&observation, "static swing trail", |ui| {
        ui["swing"] == true && ui["additiveDraws"].as_u64() > Some(0) && ui["glError"] == 0
    });
    read("swing ebpm 90");
    let paused = desktop.wait_for(&observation, "swing playback paused", |ui| {
        ui["swingPlayback"] == "paused"
    });
    let added =
        paused["additiveDraws"].as_u64().unwrap() - swing["additiveDraws"].as_u64().unwrap();
    assert!(
        added >= 30,
        "swing playback added {added} trail draws: {paused:#}"
    );
    assert!(
        paused["draws"].as_u64() > swing["draws"].as_u64(),
        "{paused:#}"
    );
    let saved_swing = serde_json::from_str::<Value>(&read("swing get")).unwrap();
    assert_eq!(saved_swing["enabled"].as_bool(), Some(true));
    assert_eq!(saved_swing["ebpm"].as_f64(), Some(90.0));
    let time_s = saved_swing["timeS"].as_f64().unwrap();
    assert!(
        time_s != 0.2 && (0.0..2.0 * 60.0 / 90.0).contains(&time_s),
        "{saved_swing:#}"
    );

    read("swing off");
    let off = desktop.wait_for(&observation, "swing disabled", |ui| ui["swing"] == false);
    let draws = off["draws"].as_u64().unwrap();
    let additive_draws = off["additiveDraws"].as_u64().unwrap();
    read("camera set 10 20 30 2");
    desktop.wait_for(&observation, "swing off redraw", |ui| {
        ui["draws"].as_u64() > Some(draws) && ui["additiveDraws"].as_u64() == Some(additive_draws)
    });

    let preview = json!("pose right set true 0 -0.12 0 0 35 0\nstep 4");
    read(&format!("paste-commands {preview}"));
    desktop.wait_for(&observation, "2D stop and preview controls", |ui| {
        ui["frame"] == true
            && ui["rightYaw"] == "35"
            && ui["stop"] == 4
            && ui["step"] == 4
            && ui["mode"] == "2d"
            && ui["section"] == "open"
            && ui["sectionGeometry"] == 1
    });
    assert!(read("save").is_empty());
    desktop.wait_for(&observation, "clean saved document", |ui| {
        ui["dirty"] == false
    });
    assert_eq!(status()["dirty"], false);
    assert_eq!(fs::read(&fixture).unwrap(), edited_source.as_bytes());

    fs::write(&saved_state, read("dump")).unwrap();
    read("example blade-and-grip");
    desktop.wait_for(&observation, "example switch", |ui| {
        ui["example"] == "blade-and-grip"
    });
    assert!(read(&format!("restore {}", saved_state.display())).is_empty());
    desktop.wait_for(&observation, "restored document and view", |ui| {
        ui["revision"] == 1
            && ui["example"].is_null()
            && ui["name"] == "ライブ編集.scriptsaber"
            && ui["stop"] == 4
            && ui["step"] == 4
            && ui["mode"] == "2d"
            && ui["section"] == "open"
            && ui["frame"] == true
            && ui["rightSpeed"] == "8.0 m/s"
            && ui["rightYaw"] == "35"
            && ui["undo"] == false
            && ui["redo"] == false
            && ui["glError"] == 0
    });
    assert_eq!(status()["hasFile"], false);
    assert_eq!(read("show"), edited_source);
    assert_error(&run("save"), "No source file is bound");

    desktop.close_window();
    assert!(desktop.wait_for_exit().success());
    assert!(!run("status").status.success());
}

fn test_directory(prefix: &str) -> (PathBuf, Option<tempfile::TempDir>) {
    let mut builder = tempfile::Builder::new();
    let builder = builder.prefix(prefix);
    if let Some(parent) = std::env::var_os("SCRIPTSABER_STUDIO_TEST_RUN_DIR") {
        return (builder.tempdir_in(parent).unwrap().keep(), None);
    }
    let temp = builder.tempdir().unwrap();
    (temp.path().to_owned(), Some(temp))
}

fn live_cli(cli: &Path, pipe: &str, command: &str) -> Output {
    let mut child = Command::new(cli)
        .args(["live", "--pipe", pipe, "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(command.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn assert_error(output: &Output, expected: &str) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(expected),
        "{output:?}"
    );
}

struct DesktopChild(Child);

impl DesktopChild {
    fn wait_for(&mut self, file: &Path, stage: &str, matches: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            let observation = fs::read(file)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
            if let Some(observation) = observation.as_ref().filter(|value| matches(value)) {
                eprintln!(
                    "{stage}: {}",
                    json!({
                        "revision": observation["revision"], "stop": observation["stop"],
                        "draws": observation["draws"], "uploads": observation["uploads"],
                    })
                );
                return observation.clone();
            }
            let exit = self.0.try_wait().unwrap();
            assert!(
                exit.is_none() && Instant::now() < deadline,
                "{stage}: exit={exit:?} observation={observation:#?}"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn close_window(&self) {
        unsafe extern "system" fn find_window(window: HWND, context: LPARAM) -> BOOL {
            let (pid, found) = unsafe { &mut *(context.0 as *mut (u32, Option<HWND>)) };
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(window, Some(&mut owner));
            }
            if owner == *pid {
                *found = Some(window);
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut context = (self.0.id(), None::<HWND>);
        unsafe {
            let _ = EnumWindows(Some(find_window), LPARAM(&raw mut context as isize));
            PostMessageW(
                Some(context.1.expect("Studio window")),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
            .unwrap();
        }
    }

    fn wait_for_exit(&mut self) -> ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(exit) = self.0.try_wait().unwrap() {
                return exit;
            }
            assert!(
                Instant::now() < deadline,
                "Studio did not exit after WM_CLOSE"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for DesktopChild {
    fn drop(&mut self) {
        if self.0.try_wait().is_ok_and(|exit| exit.is_none()) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
