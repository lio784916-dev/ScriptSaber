mod common;

use std::fs;
use std::process::Command;

use common::{Repo, latest_run};

const LOCK_COMMANDS: &str = "\
[commands.device]
lock = \"device\"
run = [[\"cmd\", \"/c\", \"echo\", \"ran\", \">\", \"ran.txt\"]]
";

const PARAM_COMMANDS: &str = "\
[commands.device]
params = [\"input\", \"requirePixels\"]
run = [[\"cmd\", \"/c\", \"echo\", \"{input}\"]]\n";

fn lock_path(repo: &Repo) -> std::path::PathBuf {
    repo.path().join("target/ai/device.lock")
}

/// PID of a process that has already finished, so the lock must be retaken.
fn finished_pid() -> u32 {
    let mut child = Command::new("cmd")
        .args(["/c", "exit", "0"])
        .spawn()
        .unwrap();
    child.wait().unwrap();
    child.id()
}

#[test]
fn lock_fails_when_the_pid_is_alive() {
    let repo = Repo::new(LOCK_COMMANDS);
    fs::create_dir_all(lock_path(&repo).parent().unwrap()).unwrap();
    fs::write(lock_path(&repo), format!("{}\n", std::process::id())).unwrap();

    let output = repo.verify(&["device"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["commands"][0]["ok"], false);
    assert!(!repo.path().join("ran.txt").exists());
    let log = fs::read_to_string(latest_run(repo.path()).join("logs/device.log")).unwrap();
    assert!(log.contains("lock:"), "log: {log}");
    assert!(lock_path(&repo).exists());
}

#[test]
fn lock_is_retaken_when_the_pid_is_dead() {
    let repo = Repo::new(LOCK_COMMANDS);
    fs::create_dir_all(lock_path(&repo).parent().unwrap()).unwrap();
    fs::write(lock_path(&repo), format!("{}\n", finished_pid())).unwrap();

    let output = repo.verify(&["device"]);
    let run = latest_run(repo.path());
    let log = fs::read_to_string(run.join("logs/device.log")).unwrap();
    assert_eq!(output.status.code(), Some(0), "log: {log}");
    assert!(repo.path().join("ran.txt").is_file());
    assert!(!lock_path(&repo).exists());
}

#[test]
fn device_requires_its_input_param() {
    let repo = Repo::new(PARAM_COMMANDS);

    let output = repo.verify(&["device"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--param input"));
}

#[test]
fn device_rejects_invalid_pixels() {
    let repo = Repo::new(PARAM_COMMANDS);

    let output = repo.verify(&[
        "device",
        "--param",
        "input=examples/blade.scriptsaber",
        "--param",
        "requirePixels=body",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("requirePixels"));
}
