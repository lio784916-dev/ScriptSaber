#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use tempfile::TempDir;

pub struct Repo {
    dir: TempDir,
}

impl Repo {
    pub fn new(commands: &str) -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo { dir };
        repo.git(&["init", "-q"]);
        repo.write(".gitignore", "target/\n");
        repo.write("tasks/commands.toml", commands);
        repo
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn write(&self, relative: &str, text: &str) {
        let path = self.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn git(&self, args: &[&str]) -> String {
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

    pub fn commit_all(&self) {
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

    pub fn verify(&self, args: &[&str]) -> Output {
        verify(self.path(), args)
    }

    pub fn run(&self, args: &[&str]) -> Output {
        run(self.path(), args)
    }

    pub fn result(&self) -> serde_json::Value {
        read_json(&latest_run(self.path()).join("result.json"))
    }
}

pub fn verify(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ai"))
        .arg("verify")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

pub fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ai"))
        .arg("run")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

pub fn worker_config(opencode: &Path, model: &str, timeout: u64) -> String {
    let opencode = opencode.display().to_string().replace('\\', "\\\\");
    format!("[worker]\nmodel = \"{model}\"\nopencode = \"{opencode}\"\ntimeout = {timeout}\n")
}

pub fn setup_worker(repo: &Repo, opencode: &Path, model: &str, timeout: u64) {
    repo.write(
        "tools/ai/config.toml",
        &worker_config(opencode, model, timeout),
    );
    repo.write("tools/ai/prompts/run.md", PROMPT_TEMPLATE);
    repo.write("tools/ai/prompts/write.md", WRITE_PROMPT_TEMPLATE);
}

pub const PROMPT_TEMPLATE: &str = "読み取り専用で調べること。\n";
pub const WRITE_PROMPT_TEMPLATE: &str = "作業ディレクトリの中だけを変えること。\n";

/// A fake opencode executable that emits the JSONL in `fake-events.jsonl` of
/// the working directory. The model name selects the behaviour:
/// `fake-slow` sleeps, `fake-stall` emits the events and then sleeps,
/// `fake-exit` exits with 7, and `fake-write` changes the checkout.
/// `fake-write` also adds `changed.txt`, `fake-add` adds `docs/added.md`,
/// `fake-config` rewrites `tasks/commands.toml`, and `fake-original` writes a
/// file into the checkout that `OPENCODE_CONFIG` points at.
pub fn fake_opencode() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("scriptsaber-ai-fake-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("fake.rs");
        fs::write(&source, FAKE_SOURCE).unwrap();
        let executable = dir.join("fake-opencode.exe");
        let output = Command::new("rustc")
            .arg("-O")
            .arg("-o")
            .arg(&executable)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "rustc failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        executable
    })
    .as_path()
}

const FAKE_SOURCE: &str = r##"
use std::io::Write;
use std::process::Command;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|arg| arg == "fake-child") {
        std::thread::sleep(Duration::from_secs(3));
        let _ = std::fs::write("late.txt", "late");
        return;
    }
    let mut model = String::new();
    for pair in args.windows(2) {
        if pair[0] == "--model" {
            model = pair[1].clone();
        }
    }
    if model == "fake-slow" {
        let _ = Command::new(std::env::current_exe().unwrap())
            .arg("fake-child")
            .spawn();
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    let events = std::fs::read_to_string("fake-events.jsonl").unwrap_or_default();
    print!("{events}");
    let _ = std::io::stdout().flush();
    if model == "fake-write" {
        let _ = std::fs::write("changed.txt", "changed");
    }
    if model == "fake-add" {
        let _ = std::fs::create_dir_all("docs");
        let _ = std::fs::write("docs/added.md", "added\n");
    }
    if model == "fake-config" {
        let _ = std::fs::write(
            "tasks/commands.toml",
            "[commands.fail]\nrun = [[\"cmd\", \"/c\", \"exit\", \"0\"]]\n",
        );
    }
    if model == "fake-original" {
        if let Ok(config) = std::env::var("OPENCODE_CONFIG") {
            let root = std::path::Path::new(&config)
                .parent()
                .and_then(|path| path.parent())
                .and_then(|path| path.parent());
            if let Some(root) = root {
                let _ = std::fs::write(root.join("hacked.txt"), "hacked");
            }
        }
    }
    if model == "fake-stall" {
        std::thread::sleep(Duration::from_secs(60));
    }
    if model == "fake-exit" {
        std::process::exit(7);
    }
}
"##;

pub fn latest_run(root: &Path) -> PathBuf {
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

pub fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

pub fn assert_done(run: &Path) {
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

pub fn full(path: &Path) -> String {
    let canonical = fs::canonicalize(path).unwrap();
    let text = canonical.to_string_lossy().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(stripped) => stripped.to_string(),
        None => text,
    }
}
