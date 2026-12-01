#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
