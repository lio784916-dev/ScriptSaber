mod common;

use std::fs;
use std::thread;
use std::time::Duration;

use common::{
    PROMPT_TEMPLATE, Repo, assert_done, fake_opencode, latest_run, read_json, setup_worker,
};
use serde_json::json;

const VALID_REPORT: &str = "\
## 結論
見出しは ScriptSaber。

## 証拠
- README.md:1 # ScriptSaber

## 確認できなかった点
なし
";

fn events(lines: &[serde_json::Value]) -> String {
    let mut text = lines
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    text.push('\n');
    text
}

fn simple_events(report: &str) -> String {
    events(&[
        json!({"type": "text", "part": {"messageID": "m1", "type": "text", "text": report}}),
        json!({"type": "step_finish", "part": {"messageID": "m1", "reason": "stop", "cost": 0.001, "tokens": {"input": 1, "output": 2, "reasoning": 0, "cache": {"read": 0, "write": 0}}}}),
    ])
}

#[test]
fn extracts_report_cost_tokens_and_denied_tools() {
    let repo = Repo::new("");
    repo.write("README.md", "# ScriptSaber\n");
    setup_worker(&repo, fake_opencode(), "fake", 60);
    let first = "## 結論\n見出しは ScriptSaber。\n\n## 証拠\n";
    let second = "- README.md:1 # ScriptSaber\n\n## 確認できなかった点\nなし\n";
    repo.write(
        "fake-events.jsonl",
        &events(&[
            json!({"type": "step_start", "part": {"messageID": "m1", "type": "step-start"}}),
            json!({"type": "text", "part": {"messageID": "m1", "type": "text", "text": first}}),
            json!({"type": "tool_use", "part": {"tool": "shell", "state": {"status": "error", "error": "Permission denied: shell"}}}),
            json!({"type": "text", "part": {"messageID": "m2", "type": "text", "text": "ignored"}}),
            json!({"type": "text", "part": {"messageID": "m1", "type": "text", "text": second}}),
            json!({"type": "step_finish", "part": {"messageID": "m1", "reason": "tool-calls", "cost": 0.001, "tokens": {"input": 10, "output": 20, "reasoning": 0, "cache": {"read": 5, "write": 2}}}}),
            json!({"type": "step_finish", "part": {"messageID": "m1", "reason": "stop", "cost": 0.002, "tokens": {"input": 1, "output": 2, "reasoning": 0, "cache": {"read": 3, "write": 4}}}}),
        ]),
    );
    repo.commit_all();

    let output = repo.run(&["調べて"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let result = repo.result();
    assert_eq!(result["ok"], true);
    assert_eq!(result["mode"], "read");
    assert_eq!(result["model"], "fake");
    let cost = result["cost"].as_f64().unwrap();
    assert!((cost - 0.003).abs() < 1e-9, "cost: {cost}");
    assert_eq!(result["tokens"]["input"], 11);
    assert_eq!(result["tokens"]["output"], 22);
    assert_eq!(result["tokens"]["reasoning"], 0);
    assert_eq!(result["tokens"]["cacheRead"], 8);
    assert_eq!(result["tokens"]["cacheWrite"], 6);
    assert_eq!(result["deniedTools"][0]["tool"], "shell");
    assert_eq!(
        result["deniedTools"][0]["error"],
        "Permission denied: shell"
    );
    assert_eq!(result["checks"]["sections"], true);
    assert_eq!(result["checks"]["citations"], true);
    assert_eq!(result["checks"]["readonly"], true);

    let run = latest_run(repo.path());
    let report = fs::read_to_string(run.join("report.md")).unwrap();
    assert_eq!(report, format!("{first}{second}"));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(&report));
}

#[test]
fn writes_the_six_artifacts_and_matches_done() {
    let repo = Repo::new("");
    repo.write("README.md", "# ScriptSaber\n");
    repo.write("fake-events.jsonl", &simple_events(VALID_REPORT));
    setup_worker(&repo, fake_opencode(), "fake", 60);
    repo.commit_all();

    let output = repo.run(&["調べて"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = latest_run(repo.path());
    let expected = [
        "prompt.md",
        "events.jsonl",
        "stderr.log",
        "report.md",
        "result.json",
    ];
    for name in expected {
        assert!(run.join(name).is_file(), "missing {name}");
    }
    assert_done(&run);
    let done = read_json(&run.join("done.json"));
    let artifacts: Vec<String> = done["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect();
    assert_eq!(artifacts, expected);

    let prompt = fs::read_to_string(run.join("prompt.md")).unwrap();
    assert_eq!(
        prompt,
        format!(
            "{}\n## 依頼\n調べて",
            PROMPT_TEMPLATE.trim_end_matches('\n')
        )
    );
}

#[test]
fn timeout_stops_the_process_tree() {
    let repo = Repo::new("");
    setup_worker(&repo, fake_opencode(), "fake-slow", 1);
    repo.commit_all();

    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(1));

    let result = repo.result();
    assert_eq!(result["ok"], false);
    assert_eq!(result["timedOut"], true);

    thread::sleep(Duration::from_secs(4));
    assert!(!repo.path().join("late.txt").exists());
}

#[test]
fn nonzero_exit_fails_even_with_a_stop_report() {
    let repo = report_repo(VALID_REPORT, "fake-exit");
    let output = repo.run(&["調べて"]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let result = repo.result();
    assert_eq!(result["ok"], false);
    assert_eq!(result["exitCode"], 7);
    assert_eq!(result["timedOut"], false);
    assert_eq!(result["checks"]["sections"], true);
    assert_eq!(result["checks"]["citations"], true);

    let report = fs::read_to_string(latest_run(repo.path()).join("report.md")).unwrap();
    assert_eq!(report, VALID_REPORT);
    assert!(String::from_utf8_lossy(&output.stdout).contains(VALID_REPORT));
}

#[test]
fn timeout_fails_even_with_a_stop_report() {
    let repo = Repo::new("");
    repo.write("README.md", "# ScriptSaber\n");
    repo.write("fake-events.jsonl", &simple_events(VALID_REPORT));
    setup_worker(&repo, fake_opencode(), "fake-stall", 1);
    repo.commit_all();

    let output = repo.run(&["調べて"]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let result = repo.result();
    assert_eq!(result["ok"], false);
    assert_eq!(result["timedOut"], true);

    let report = fs::read_to_string(latest_run(repo.path()).join("report.md")).unwrap();
    assert_eq!(report, VALID_REPORT);
    assert!(String::from_utf8_lossy(&output.stdout).contains(VALID_REPORT));
}

fn report_repo(report: &str, model: &str) -> Repo {
    let repo = Repo::new("");
    repo.write("README.md", "# ScriptSaber\n");
    repo.write("tools/commands.toml", "[defaults]\n");
    repo.write("fake-events.jsonl", &simple_events(report));
    setup_worker(&repo, fake_opencode(), model, 60);
    repo.commit_all();
    repo
}

fn report_with_evidence(evidence: &str) -> String {
    format!("## 結論\nok\n\n## 証拠\n{evidence}\n\n## 確認できなかった点\nなし\n")
}

#[test]
fn sections_check_accepts_the_three_headings_in_order() {
    let repo = report_repo(VALID_REPORT, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(repo.result()["checks"]["sections"], true);
}

#[test]
fn sections_check_rejects_a_missing_heading() {
    let report = "## 結論\nok\n\n## 証拠\n- README.md:1 x\n";
    let repo = report_repo(report, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(repo.result()["checks"]["sections"], false);
}

#[test]
fn citations_check_accepts_existing_file_and_line_range() {
    let report = report_with_evidence("- README.md:1 # ScriptSaber");
    let repo = report_repo(&report, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(0));
    let result = repo.result();
    assert_eq!(result["checks"]["citations"], true);
    assert_eq!(result["citations"][0]["status"], "ok");
}

#[test]
fn citations_check_rejects_a_missing_file() {
    let report = report_with_evidence("- missing.md:1 存在しない");
    let repo = report_repo(&report, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(1));
    let result = repo.result();
    assert_eq!(result["checks"]["citations"], false);
    assert_eq!(result["citations"][0]["status"], "missing-file");
}

#[test]
fn citations_check_rejects_a_line_out_of_range() {
    let report = report_with_evidence("- README.md:99 範囲外");
    let repo = report_repo(&report, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(1));
    let result = repo.result();
    assert_eq!(result["checks"]["citations"], false);
    assert_eq!(result["citations"][0]["status"], "line-out-of-range");
}

#[test]
fn citations_check_rejects_a_report_without_citations() {
    let report = report_with_evidence("- README.md を読んだ");
    let repo = report_repo(&report, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(1));
    let result = repo.result();
    assert_eq!(result["checks"]["citations"], false);
    assert_eq!(result["citations"].as_array().unwrap().len(), 0);
}

#[test]
fn citations_check_normalizes_backslash_paths() {
    let report = report_with_evidence("- tools\\commands.toml:1 [defaults]");
    let repo = report_repo(&report, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(0));
    let result = repo.result();
    assert_eq!(result["checks"]["citations"], true);
    assert_eq!(result["citations"][0]["path"], "tools/commands.toml");
    assert_eq!(result["citations"][0]["status"], "ok");
}

#[test]
fn citations_check_ignores_a_leading_backtick() {
    let report = report_with_evidence("- `README.md:1` # ScriptSaber");
    let repo = report_repo(&report, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(0));
    let result = repo.result();
    assert_eq!(result["checks"]["citations"], true);
    assert_eq!(result["citations"][0]["path"], "README.md");
    assert_eq!(result["citations"][0]["status"], "ok");
}

#[test]
fn readonly_check_accepts_an_unchanged_checkout() {
    let repo = report_repo(VALID_REPORT, "fake");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(repo.result()["checks"]["readonly"], true);
}

#[test]
fn readonly_check_rejects_a_changed_checkout() {
    let repo = report_repo(VALID_REPORT, "fake-write");
    let output = repo.run(&["調べて"]);
    assert_eq!(output.status.code(), Some(1));
    let result = repo.result();
    assert_eq!(result["checks"]["readonly"], false);
    assert!(repo.path().join("changed.txt").is_file());
}

#[test]
fn usage_errors_exit_two() {
    let repo = Repo::new("");
    setup_worker(&repo, fake_opencode(), "fake", 60);
    repo.commit_all();

    assert_eq!(repo.run(&[]).status.code(), Some(2));

    assert_eq!(
        repo.run(&["hello", "--file", "missing"]).status.code(),
        Some(2)
    );

    let long = "a".repeat(30_001);
    assert_eq!(repo.run(&[&long]).status.code(), Some(2));

    setup_worker(
        &repo,
        std::path::Path::new("missing-opencode-executable"),
        "fake",
        60,
    );
    assert_eq!(repo.run(&["調べて"]).status.code(), Some(2));
}
