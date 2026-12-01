use std::fs::File;
use std::io::Write;
use std::path::Path;

use serde::Serialize;

use crate::diff::DiffResult;
use crate::verify::CommandResult;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultFile {
    pub run_id: String,
    pub ok: bool,
    pub root: String,
    pub diff: Option<DiffResult>,
    pub commands: Vec<CommandResult>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DoneFile {
    run_id: String,
    artifacts: Vec<String>,
}

pub fn new_run_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    format!("{millis}-{}", std::process::id())
}

pub fn write_result(path: &Path, result: &ResultFile) -> Result<(), String> {
    let text = serde_json::to_string_pretty(result)
        .map_err(|e| format!("cannot serialize the result: {e}"))?;
    std::fs::write(path, text + "\n").map_err(|e| format!("cannot write {}: {e}", path.display()))
}

pub fn write_done(run_dir: &Path, result: &ResultFile, result_path: &Path) -> Result<(), String> {
    let mut artifacts: Vec<String> = result
        .commands
        .iter()
        .map(|command| command.log.clone())
        .collect();
    artifacts.push(file_name(result_path)?);
    let done = DoneFile {
        run_id: result.run_id.clone(),
        artifacts,
    };
    let text = serde_json::to_string_pretty(&done)
        .map_err(|e| format!("cannot serialize the artifact list: {e}"))?;
    let temporary = run_dir.join("done.json.tmp");
    {
        let mut file = File::create(&temporary)
            .map_err(|e| format!("cannot create {}: {e}", temporary.display()))?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.write_all(b"\n"))
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("cannot write {}: {e}", temporary.display()))?;
    }
    std::fs::rename(&temporary, run_dir.join("done.json")).map_err(|e| {
        format!(
            "cannot publish {}: {e}",
            run_dir.join("done.json").display()
        )
    })
}

pub fn print_summary(result: &ResultFile, result_path: &Path) {
    if let Some(diff) = &result.diff {
        print_diff(diff);
    }
    let passed = result.commands.iter().filter(|command| command.ok).count();
    for command in &result.commands {
        let state = if command.ok {
            "ok".to_string()
        } else if command.timed_out {
            "timed out".to_string()
        } else if let Some(code) = command.exit_code {
            format!("failed (exit code {code})")
        } else {
            "failed".to_string()
        };
        println!("{}: {state} ({} ms)", command.id, command.duration_ms);
    }
    println!("{passed} of {} commands passed", result.commands.len());
    println!("result.json: {}", result_path.display());
}

fn print_diff(diff: &DiffResult) {
    if diff.ok {
        println!("diff against {}: ok", diff.base);
        return;
    }
    println!(
        "diff against {}: {} violation(s)",
        diff.base,
        diff.violations.len()
    );
    for violation in diff.violations.iter().take(20) {
        let location = match violation.line {
            Some(line) => format!("{}:{line}", violation.path),
            None => violation.path.clone(),
        };
        match &violation.text {
            Some(text) => println!("  {} {location}: {text}", violation.rule),
            None => println!("  {} {location}", violation.rule),
        }
    }
    if diff.violations.len() > 20 {
        println!("  {} more violation(s)", diff.violations.len() - 20);
    }
}

fn file_name(path: &Path) -> Result<String, String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.to_string())
        .ok_or_else(|| format!("cannot name {}", path.display()))
}
