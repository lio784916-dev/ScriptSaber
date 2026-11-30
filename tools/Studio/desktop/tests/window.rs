#![cfg(windows)]

use std::fs;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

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
