use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;

use crate::cli;
use crate::config;
use crate::diff::{self, DiffResult};
use crate::output;
use crate::paths::{self, Paths};
use crate::verify::{self, CommandResult};
use crate::worker::{self, DeniedTool, Settings, Tokens, Workspace};

const HEADINGS: [&str; 3] = ["## 結論", "## 変更", "## 確認できなかった点"];

#[derive(Debug, Serialize)]
struct Checks {
    sections: bool,
    diff: bool,
    commands: bool,
    original: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WriteResult {
    run_id: String,
    ok: bool,
    mode: &'static str,
    model: String,
    exit_code: Option<i32>,
    timed_out: bool,
    duration_ms: u64,
    cost: f64,
    tokens: Tokens,
    denied_tools: Vec<DeniedTool>,
    checks: Checks,
    base: String,
    branch: Option<String>,
    commit: Option<String>,
    diff_stat: Option<String>,
    worktree_removed: bool,
    diff: DiffResult,
    commands: Vec<CommandResult>,
}

/// A throwaway worktree and its branch. Unless the flow removes them itself,
/// dropping the guard removes both, so that a failed run leaves nothing behind.
struct Worktree {
    root: PathBuf,
    path: PathBuf,
    branch: String,
    handled: bool,
}

impl Worktree {
    fn create(root: &Path, path: &Path, branch: &str, base: &str) -> Result<Worktree, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        paths::git_output(
            root,
            &[
                "worktree",
                "add",
                "-b",
                branch,
                &path.display().to_string(),
                base,
            ],
        )?;
        Ok(Worktree {
            root: root.to_path_buf(),
            path: path.to_path_buf(),
            branch: branch.to_string(),
            handled: false,
        })
    }

    fn remove(&mut self) -> bool {
        let removed = paths::git_output(
            &self.root,
            &[
                "worktree",
                "remove",
                "--force",
                &self.path.display().to_string(),
            ],
        )
        .is_ok();
        self.handled = true;
        removed
    }
}

impl Drop for Worktree {
    fn drop(&mut self) {
        if self.handled {
            return;
        }
        let _ = paths::git_output(
            &self.root,
            &[
                "worktree",
                "remove",
                "--force",
                &self.path.display().to_string(),
            ],
        );
        let _ = paths::git_output(&self.root, &["branch", "-D", &self.branch]);
    }
}

pub fn execute(
    paths: &Paths,
    settings: &Settings,
    args: &cli::RunArgs,
    instruction: &str,
) -> Result<u8, String> {
    let config = config::load(&paths.root.join("tasks").join("commands.toml"))?;
    let order = config::resolve(&config, &args.checks)?;
    config::validate(&config, &order)?;
    config::validate_params(&config, &order, &args.params)?;

    let message = worker::build_message(&paths.root, "write.md", instruction)?;
    let base = paths::git_output(&paths.root, &["rev-parse", "HEAD"])?
        .trim()
        .to_string();
    let run_id = output::new_run_id();
    let branch = format!("ai/{run_id}");
    let worktree_path = paths
        .original_root
        .join("target")
        .join("ai")
        .join("worktrees")
        .join(&run_id);
    let mut worktree = Worktree::create(&paths.root, &worktree_path, &branch, &base)?;
    let worktree_path = worktree.path.clone();

    let before = worker::snapshot(&paths.root)?;
    let workspace = Workspace::create(&paths.original_root, &run_id, &message)?;
    let config_path = paths.root.join("tools").join("ai").join("opencode.jsonc");
    let started = Instant::now();
    let outcome = workspace.launch(settings, "ai-write", &worktree_path, &message, &config_path)?;
    let duration_ms = started.elapsed().as_millis() as u64;

    let extracted = worker::parse_events(&workspace.events()?);
    let original = before == worker::snapshot(&paths.root)?;
    let diff = diff::inspect(
        &worktree_path,
        &diff::Options {
            base: base.clone(),
            scope: args.scope.clone(),
            allow_test_change: args.allow_test_change.clone(),
            allow_deps: args.allow_deps.clone(),
        },
    )?;

    let logs = workspace.run_dir.join("logs");
    std::fs::create_dir_all(&logs).map_err(|e| format!("cannot create {}: {e}", logs.display()))?;
    let runner = verify::Runner {
        config: &config,
        root: &worktree_path,
        original_root: &paths.original_root,
        game_dir: &paths.game_dir,
        run_dir: &workspace.run_dir,
        params: &args.params,
    };
    let mut commands = Vec::new();
    for id in &order {
        commands.push(runner.run(id)?);
    }

    let status = paths::git_output(
        &worktree_path,
        &["status", "--porcelain=v1", "--untracked-files=all"],
    )?;
    let changed = !status.trim().is_empty();
    let (kept_branch, commit, diff_stat) = if changed {
        paths::git_output(&worktree_path, &["add", "-A"])?;
        paths::git_output(
            &worktree_path,
            &["commit", "-m", &format!("ai run {run_id}")],
        )?;
        let commit = paths::git_output(&worktree_path, &["rev-parse", "HEAD"])?
            .trim()
            .to_string();
        let stat = paths::git_output(&worktree_path, &["diff", "--stat", &base, &commit])?;
        (
            Some(branch.clone()),
            Some(commit),
            Some(stat.trim_end().to_string()),
        )
    } else {
        (None, None, None)
    };

    let worktree_removed = worktree.remove();
    if worktree_removed && !changed {
        let _ = paths::git_output(&paths.root, &["branch", "-D", &branch]);
    }

    let sections = extracted
        .report
        .as_deref()
        .is_some_and(|report| worker::sections_ok(report, &HEADINGS));
    let diff_ok = diff.ok;
    let commands_ok = commands.iter().all(|command| command.ok);
    let stopped = extracted.report.is_some();
    let process_ok = !outcome.timed_out && outcome.exit_code == Some(0);
    let ok = process_ok && stopped && sections && diff_ok && commands_ok && original;

    let result = WriteResult {
        run_id,
        ok,
        mode: "write",
        model: settings.model.clone(),
        exit_code: outcome.exit_code,
        timed_out: outcome.timed_out,
        duration_ms,
        cost: extracted.cost,
        tokens: extracted.tokens,
        denied_tools: extracted.denied,
        checks: Checks {
            sections,
            diff: diff_ok,
            commands: commands_ok,
            original,
        },
        base,
        branch: kept_branch,
        commit,
        diff_stat,
        worktree_removed,
        diff,
        commands,
    };

    let mut artifacts: Vec<String> = [
        "prompt.md",
        "events.jsonl",
        "stderr.log",
        "report.md",
        "result.json",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();
    artifacts.extend(result.commands.iter().map(|command| command.log.clone()));
    let result_path = workspace.finish(
        extracted.report.as_deref().unwrap_or(""),
        &result,
        &artifacts,
    )?;

    if let Some(report) = &extracted.report {
        print!("{report}");
        if !report.ends_with('\n') {
            println!();
        }
    }
    print_summary(&result, &result_path);
    Ok(if ok { 0 } else { 1 })
}

fn print_summary(result: &WriteResult, result_path: &Path) {
    println!("{}", "-".repeat(60));
    println!("branch: {}", result.branch.as_deref().unwrap_or("(none)"));
    println!("commit: {}", result.commit.as_deref().unwrap_or("(none)"));
    if let Some(stat) = &result.diff_stat {
        println!("{stat}");
    }
    println!("sections: {}", worker::state(result.checks.sections));
    println!("diff: {}", worker::state(result.checks.diff));
    println!("commands: {}", worker::state(result.checks.commands));
    println!("original: {}", worker::state(result.checks.original));
    output::print_violations(&result.diff);
    for command in &result.commands {
        println!("{}: {}", command.id, worker::state(command.ok));
    }
    println!("denied tools: {}", result.denied_tools.len());
    println!("cost: {}", result.cost);
    println!("result.json: {}", result_path.display());
}
