mod common;

use std::fs;
use std::thread;
use std::time::Duration;

use common::{Repo, assert_done, full, latest_run, read_json, verify};

const FAIL_COMMANDS: &str = "\
[defaults]
timeout = 30

[commands.fail]
run = [[\"cmd\", \"/c\", \"exit\", \"4\"]]

[commands.after]
run = [[\"cmd\", \"/c\", \"echo\", \"ran\", \">\", \"after.txt\"]]
";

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
fn timeout_counts_the_deadline_of_the_whole_command() {
    let repo = Repo::new(
        "\
[commands.slow_steps]
timeout = 3
run = [
    [\"powershell\", \"-NoProfile\", \"-Command\", \"Start-Sleep -Milliseconds 1800; Set-Content -LiteralPath 'first.txt' -Value done\"],
    [\"powershell\", \"-NoProfile\", \"-Command\", \"Start-Sleep -Milliseconds 1800; Set-Content -LiteralPath 'second.txt' -Value done\"],
]
",
    );

    let output = repo.verify(&["slow_steps"]);
    let run = latest_run(repo.path());
    let log = fs::read_to_string(run.join("logs/slow_steps.log")).unwrap();
    assert_eq!(output.status.code(), Some(1), "log: {log}");

    let result = repo.result();
    assert_eq!(result["commands"][0]["timedOut"], true, "log: {log}");
    assert!(repo.path().join("first.txt").is_file(), "log: {log}");
    assert!(!repo.path().join("second.txt").exists(), "log: {log}");
    let headers = log.lines().filter(|line| line.starts_with("> ")).count();
    assert_eq!(headers, 2, "log: {log}");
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
