mod common;

use std::fs;
use std::path::Path;

use common::{Repo, assert_done, fake_opencode, latest_run, setup_worker};
use serde_json::json;

const REPORT: &str = "\
## 結論
docs/added.md を追加した。

## 変更
- docs/added.md: 追加した

## 確認できなかった点
なし
";

const COMMANDS: &str = "\
[defaults]
timeout = 30

[commands.fail]
run = [[\"cmd\", \"/c\", \"exit\", \"4\"]]

[commands.device]
params = [\"input\"]
run = [[\"cmd\", \"/c\", \"exit\", \"0\"]]
";

fn events(report: &str) -> String {
    let text = [
        json!({"type": "text", "part": {"messageID": "m1", "type": "text", "text": report}}),
        json!({"type": "step_finish", "part": {"messageID": "m1", "reason": "stop", "cost": 0.002, "tokens": {"input": 3, "output": 4, "reasoning": 0, "cache": {"read": 0, "write": 0}}}}),
    ]
    .iter()
    .map(|value| value.to_string())
    .collect::<Vec<_>>()
    .join("\n");
    text + "\n"
}

fn write_repo(commands: &str, model: &str) -> Repo {
    let repo = Repo::new(commands);
    repo.write("README.md", "# ScriptSaber\n");
    repo.write("fake-events.jsonl", &events(REPORT));
    setup_worker(&repo, fake_opencode(), model, 60);
    repo.commit_all();
    repo.git(&["config", "user.name", "Test"]);
    repo.git(&["config", "user.email", "test@example.com"]);
    repo
}

fn run_id_of(repo: &Repo) -> String {
    latest_run(repo.path())
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string()
}

fn worktree_names(repo: &Repo) -> Vec<String> {
    fs::read_dir(repo.path().join("target/ai/worktrees"))
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().to_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn changes_are_committed_to_the_run_branch_and_the_worktree_is_removed() {
    let repo = write_repo("", "fake-add");

    let output = repo.run(&["--write", "--scope", "docs/**", "docs/added.md を追加して"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let result = repo.result();
    assert_eq!(result["mode"], "write");
    assert_eq!(result["ok"], true);
    assert_eq!(result["checks"]["sections"], true);
    assert_eq!(result["checks"]["diff"], true);
    assert_eq!(result["checks"]["commands"], true);
    assert_eq!(result["checks"]["original"], true);
    assert_eq!(result["worktreeRemoved"], true);

    let run_id = run_id_of(&repo);
    assert_eq!(result["branch"], format!("ai/{run_id}"));
    let commit = result["commit"].as_str().unwrap();
    assert!(
        result["diffStat"]
            .as_str()
            .unwrap()
            .contains("docs/added.md")
    );
    assert_eq!(
        repo.git(&["show", &format!("{commit}:docs/added.md")]),
        "added\n"
    );
    assert!(worktree_names(&repo).is_empty());
    assert_eq!(repo.git(&["worktree", "list"]).lines().count(), 1);

    let run = latest_run(repo.path());
    assert_done(&run);
}

#[test]
fn a_run_without_changes_keeps_no_branch() {
    let repo = write_repo("", "fake");

    let output = repo.run(&["--write", "直して"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let result = repo.result();
    assert_eq!(result["ok"], true);
    assert_eq!(result["branch"], serde_json::Value::Null);
    assert_eq!(result["commit"], serde_json::Value::Null);
    assert_eq!(result["diffStat"], serde_json::Value::Null);
    assert_eq!(result["worktreeRemoved"], true);
    assert!(worktree_names(&repo).is_empty());
    assert!(repo.git(&["branch", "--list", "ai/*"]).trim().is_empty());
}

#[test]
fn a_diff_violation_fails_the_run_and_keeps_the_commit() {
    let repo = write_repo("", "fake-write");

    let output = repo.run(&["--write", "--scope", "docs/**", "直して"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["ok"], false);
    assert_eq!(result["checks"]["diff"], false);
    let rules: Vec<&str> = result["diff"]["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|violation| violation["rule"].as_str().unwrap())
        .collect();
    assert!(rules.contains(&"scope"), "violations: {rules:?}");
    assert!(result["branch"].is_string());
    assert!(result["commit"].is_string());
    assert!(result["worktreeRemoved"].as_bool().unwrap());
}

#[test]
fn checks_use_the_definitions_of_the_current_checkout() {
    let repo = write_repo(COMMANDS, "fake-config");

    let output = repo.run(&["--write", "--check", "fail", "直して"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["checks"]["commands"], false);
    assert_eq!(result["commands"][0]["id"], "fail");
    assert_eq!(result["commands"][0]["ok"], false);
    assert_eq!(result["commands"][0]["exitCode"], 4);

    let commit = result["commit"].as_str().unwrap();
    let rewritten = repo.git(&["show", &format!("{commit}:tasks/commands.toml")]);
    assert!(rewritten.contains("\"exit\", \"0\""));

    let run = latest_run(repo.path());
    assert!(run.join("logs/fail.log").is_file());
    assert_done(&run);
}

#[test]
fn a_change_in_the_original_checkout_fails_the_original_check() {
    let repo = write_repo("", "fake-original");

    let output = repo.run(&["--write", "直して"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["checks"]["original"], false);
    assert!(repo.path().join("hacked.txt").is_file());
    assert_ne!(result["checks"]["sections"], false);
    assert_eq!(result["branch"], serde_json::Value::Null);
    assert_eq!(result["worktreeRemoved"], true);
}

#[test]
fn write_usage_errors_exit_two_before_creating_a_worktree() {
    let repo = write_repo(COMMANDS, "fake");
    let worktrees = repo.path().join("target/ai/worktrees");

    assert_eq!(
        repo.run(&["--check", "fail", "直して"]).status.code(),
        Some(2)
    );
    assert_eq!(
        repo.run(&["--scope", "docs/**", "直して"]).status.code(),
        Some(2)
    );
    assert_eq!(
        repo.run(&["--write", "--check", "missing", "直して"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        repo.run(&["--write", "--check", "device", "直して"])
            .status
            .code(),
        Some(2)
    );
    assert!(!worktrees.exists());
}

#[test]
fn a_missing_opencode_executable_exits_two_and_cleans_up() {
    let repo = write_repo("", "fake");
    setup_worker(&repo, Path::new("missing-opencode-executable"), "fake", 60);
    repo.commit_all();

    assert_eq!(repo.run(&["--write", "直して"]).status.code(), Some(2));
    assert!(worktree_names(&repo).is_empty());
    assert!(repo.git(&["branch", "--list", "ai/*"]).trim().is_empty());
}
