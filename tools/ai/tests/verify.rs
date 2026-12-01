use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::time::Duration;

use tempfile::TempDir;

const FAIL_COMMANDS: &str = "\
[defaults]
timeout = 30

[commands.fail]
run = [[\"cmd\", \"/c\", \"exit\", \"4\"]]

[commands.after]
run = [[\"cmd\", \"/c\", \"echo\", \"ran\", \">\", \"after.txt\"]]
";

struct Repo {
    dir: TempDir,
}

impl Repo {
    fn new(commands: &str) -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo { dir };
        repo.git(&["init", "-q"]);
        repo.write("tasks/commands.toml", commands);
        repo
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(self.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).to_string()
    }

    fn commit_all(&self) {
        self.git(&["add", "-A"]);
        self.git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "test",
        ]);
    }

    fn verify(&self, args: &[&str]) -> Output {
        verify(self.path(), args)
    }

    fn result(&self) -> serde_json::Value {
        read_json(&latest_run(self.path()).join("result.json"))
    }
}

fn verify(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ai"))
        .arg("verify")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn latest_run(root: &Path) -> PathBuf {
    let runs = root.join("target").join("ai").join("runs");
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(&runs).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let modified = entry.metadata().unwrap().modified().unwrap();
        if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
            newest = Some((modified, entry.path()));
        }
    }
    newest.expect("no run directory").1
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn assert_done(run: &Path) {
    let done = read_json(&run.join("done.json"));
    let artifacts: Vec<String> = done["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect();
    assert!(artifacts.iter().any(|artifact| artifact == "result.json"));
    assert!(
        artifacts
            .iter()
            .all(|artifact| run.join(artifact).is_file())
    );
    assert!(!run.join("done.json.tmp").exists());
}

#[test]
fn timeout_stops_the_process_tree() {
    let repo = Repo::new(
        "\
[commands.slow]
timeout = 1
run = [[\"powershell\", \"-NoProfile\", \"-File\", \"tests/slow.ps1\"]]
",
    );
    repo.write(
        "tests/slow.ps1",
        "$marker = (Join-Path $PSScriptRoot 'late.txt').Replace(\"'\", \"''\")\n\
         Start-Process -FilePath 'powershell' -WindowStyle Hidden -ArgumentList \
'-NoProfile', '-Command', \"Start-Sleep -Seconds 2; Set-Content -LiteralPath '$marker' -Value done\"\n\
         Start-Sleep -Seconds 30\n",
    );

    let output = repo.verify(&["slow"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["ok"], false);
    assert_eq!(result["commands"][0]["ok"], false);
    assert_eq!(result["commands"][0]["timedOut"], true);
    assert_done(&latest_run(repo.path()));

    thread::sleep(Duration::from_secs(3));
    assert!(!repo.path().join("tests/late.txt").exists());
}

#[test]
fn failing_command_exits_one_and_continues() {
    let repo = Repo::new(FAIL_COMMANDS);

    let output = repo.verify(&["fail", "after"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["ok"], false);
    assert_eq!(result["commands"].as_array().unwrap().len(), 2);
    assert_eq!(result["commands"][0]["exitCode"], 4);
    assert_eq!(result["commands"][1]["ok"], true);
    assert!(repo.path().join("after.txt").is_file());
    assert_done(&latest_run(repo.path()));
}

#[test]
fn fail_fast_stops_after_the_first_failure() {
    let repo = Repo::new(FAIL_COMMANDS);

    let output = repo.verify(&["--fail-fast", "fail", "after"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["commands"].as_array().unwrap().len(), 1);
    assert!(!repo.path().join("after.txt").exists());
}

#[test]
fn unknown_id_exits_two() {
    let repo = Repo::new(FAIL_COMMANDS);

    let output = repo.verify(&["missing"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown command or group"));
}

#[test]
fn root_and_game_dir_resolve_in_a_worktree() {
    let repo = Repo::new(
        "\
[commands.paths]
run = [[\"cmd\", \"/c\", \"echo\", \"{root}\", \"{gameDir}\"]]
",
    );
    repo.write("README.md", "test\n");
    repo.commit_all();

    let worktree = repo.path().join("wt");
    repo.git(&["worktree", "add", "-q", worktree.to_str().unwrap()]);

    let output = verify(&worktree, &["paths"]);
    assert_eq!(output.status.code(), Some(0));

    let run = latest_run(repo.path());
    let result = read_json(&run.join("result.json"));
    assert_eq!(result["root"], full(&worktree));

    fs::create_dir_all(repo.path().join("target/harness/instance")).unwrap();
    let log = fs::read_to_string(run.join("logs/paths.log"))
        .unwrap()
        .to_lowercase();
    let game_dir = full(&repo.path().join("target/harness/instance")).to_lowercase();
    assert!(log.contains(&full(&worktree).to_lowercase()), "log: {log}");
    assert!(log.contains(&game_dir), "log: {log}");
    assert_done(&run);
}

fn full(path: &Path) -> String {
    let canonical = fs::canonicalize(path).unwrap();
    let text = canonical.to_string_lossy().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(stripped) => stripped.to_string(),
        None => text,
    }
}
