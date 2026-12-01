use std::fs::File;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cli;
use crate::output;
use crate::paths;
use crate::process;

const MAX_MESSAGE_CHARS: usize = 30_000;
const HEADINGS: [&str; 3] = ["## 結論", "## 証拠", "## 確認できなかった点"];

#[derive(Deserialize)]
struct ConfigFile {
    worker: WorkerConfig,
}

#[derive(Deserialize)]
struct WorkerConfig {
    model: String,
    opencode: String,
    timeout: u64,
}

struct Settings {
    model: String,
    opencode: String,
    timeout: Duration,
}

impl Settings {
    fn load(root: &Path, args: &cli::RunArgs) -> Result<Settings, String> {
        let path = root.join("tools").join("ai").join("config.toml");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let config: ConfigFile =
            toml::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
        let worker = config.worker;
        if worker.model.is_empty() {
            return Err(format!("{}: worker.model is empty", path.display()));
        }
        if worker.opencode.is_empty() {
            return Err(format!("{}: worker.opencode is empty", path.display()));
        }
        let model = args.model.clone().unwrap_or(worker.model);
        let timeout = args.timeout.unwrap_or(worker.timeout);
        if timeout == 0 {
            return Err(format!(
                "{}: worker.timeout must be positive",
                path.display()
            ));
        }
        Ok(Settings {
            model,
            opencode: worker.opencode,
            timeout: Duration::from_secs(timeout),
        })
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Tokens {
    input: u64,
    output: u64,
    reasoning: u64,
    cache_read: u64,
    cache_write: u64,
}

#[derive(Debug, Serialize)]
struct DeniedTool {
    tool: String,
    error: String,
}

#[derive(Debug, Serialize)]
struct Checks {
    sections: bool,
    citations: bool,
    readonly: bool,
}

#[derive(Debug, Serialize)]
struct Citation {
    path: String,
    start: u32,
    end: u32,
    status: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RunResult {
    run_id: String,
    ok: bool,
    model: String,
    exit_code: Option<i32>,
    timed_out: bool,
    duration_ms: u64,
    cost: f64,
    tokens: Tokens,
    denied_tools: Vec<DeniedTool>,
    checks: Checks,
    citations: Vec<Citation>,
}

struct Extracted {
    report: Option<String>,
    cost: f64,
    tokens: Tokens,
    denied: Vec<DeniedTool>,
}

pub fn execute(args: &[String]) -> Result<u8, String> {
    let parsed = cli::run_args(args)?;
    let instruction = match (&parsed.instruction, &parsed.file) {
        (Some(text), None) => text.clone(),
        (None, Some(file)) => {
            std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?
        }
        _ => unreachable!(),
    };

    let paths = paths::discover()?;
    let settings = Settings::load(&paths.root, &parsed)?;
    let prompt_path = paths
        .root
        .join("tools")
        .join("ai")
        .join("prompts")
        .join("run.md");
    let template = std::fs::read_to_string(&prompt_path)
        .map_err(|e| format!("cannot read {}: {e}", prompt_path.display()))?;
    let message = format!(
        "{}\n## 依頼\n{}",
        template.trim_end_matches('\n'),
        instruction
    );
    if message.chars().count() > MAX_MESSAGE_CHARS {
        return Err(format!(
            "the message is longer than {MAX_MESSAGE_CHARS} characters"
        ));
    }

    let before = snapshot(&paths.root)?;

    let run_id = output::new_run_id();
    let run_dir = paths
        .original_root
        .join("target")
        .join("ai")
        .join("runs")
        .join(&run_id);
    std::fs::create_dir_all(&run_dir)
        .map_err(|e| format!("cannot create {}: {e}", run_dir.display()))?;
    let prompt_file = run_dir.join("prompt.md");
    std::fs::write(&prompt_file, &message)
        .map_err(|e| format!("cannot write {}: {e}", prompt_file.display()))?;

    let events_path = run_dir.join("events.jsonl");
    let stderr_path = run_dir.join("stderr.log");
    let events_file = File::create(&events_path)
        .map_err(|e| format!("cannot create {}: {e}", events_path.display()))?;
    let stderr_file = File::create(&stderr_path)
        .map_err(|e| format!("cannot create {}: {e}", stderr_path.display()))?;

    let opencode_config = paths.root.join("tools").join("ai").join("opencode.jsonc");
    let env = vec![(
        "OPENCODE_CONFIG".to_string(),
        opencode_config.display().to_string(),
    )];
    let arguments = vec![
        "run".to_string(),
        "--standalone".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "--agent".to_string(),
        "ai-read".to_string(),
        "--model".to_string(),
        settings.model.clone(),
        message.clone(),
    ];

    let started = Instant::now();
    let outcome = process::execute(
        process::Spec {
            program: &settings.opencode,
            args: &arguments,
            cwd: &paths.root,
            env: &env,
            stdout: Stdio::from(events_file),
            stderr: Stdio::from(stderr_file),
        },
        settings.timeout,
    )?;
    let duration_ms = started.elapsed().as_millis() as u64;

    let events = std::fs::read_to_string(&events_path)
        .map_err(|e| format!("cannot read {}: {e}", events_path.display()))?;
    let extracted = parse_events(&events);
    let readonly = before == snapshot(&paths.root)?;

    let sections = extracted.report.as_deref().is_some_and(sections_ok);
    let citations = extracted
        .report
        .as_deref()
        .map(|report| collect_citations(&paths.root, report))
        .unwrap_or_default();
    let citations_ok = !citations.is_empty() && citations.iter().all(|item| item.status == "ok");
    let stopped = extracted.report.is_some();
    let process_ok = !outcome.timed_out && outcome.exit_code == Some(0);
    let ok = process_ok && stopped && sections && citations_ok && readonly;

    let report_path = run_dir.join("report.md");
    std::fs::write(&report_path, extracted.report.as_deref().unwrap_or(""))
        .map_err(|e| format!("cannot write {}: {e}", report_path.display()))?;

    let result = RunResult {
        run_id: run_id.clone(),
        ok,
        model: settings.model,
        exit_code: outcome.exit_code,
        timed_out: outcome.timed_out,
        duration_ms,
        cost: extracted.cost,
        tokens: extracted.tokens,
        denied_tools: extracted.denied,
        checks: Checks {
            sections,
            citations: citations_ok,
            readonly,
        },
        citations,
    };
    let result_path = run_dir.join("result.json");
    output::write_json(&result_path, &result)?;
    let artifacts: Vec<String> = [
        "prompt.md",
        "events.jsonl",
        "stderr.log",
        "report.md",
        "result.json",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();
    output::write_done(&run_dir, &run_id, &artifacts)?;

    if let Some(report) = &extracted.report {
        print!("{report}");
        if !report.ends_with('\n') {
            println!();
        }
    }
    print_summary(&result, &result_path);
    Ok(if ok { 0 } else { 1 })
}

fn snapshot(root: &Path) -> Result<String, String> {
    let head = paths::git_output(root, &["rev-parse", "HEAD"])?;
    let status = paths::git_output(root, &["status", "--porcelain=v1", "--untracked-files=all"])?;
    Ok(format!("{head}\n{status}"))
}

fn parse_events(text: &str) -> Extracted {
    let mut texts: Vec<(String, String)> = Vec::new();
    let mut stop_message = None;
    let mut cost = 0.0;
    let mut tokens = Tokens::default();
    let mut denied = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(part) = event.get("part") else {
            continue;
        };
        match event.get("type").and_then(Value::as_str) {
            Some("text") => {
                let message = part
                    .get("messageID")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let text = part
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                texts.push((message, text));
            }
            Some("step_finish") => {
                if let Some(value) = part.get("cost").and_then(Value::as_f64) {
                    cost += value;
                }
                add_tokens(&mut tokens, part.get("tokens"));
                if part.get("reason").and_then(Value::as_str) == Some("stop") {
                    stop_message = part
                        .get("messageID")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
            }
            Some("tool_use") => {
                let state = part.get("state");
                if state
                    .and_then(|state| state.get("status"))
                    .and_then(Value::as_str)
                    == Some("error")
                {
                    let tool = part
                        .get("tool")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let error = state
                        .and_then(|state| state.get("error"))
                        .map(|value| match value.as_str() {
                            Some(text) => text.to_string(),
                            None => value.to_string(),
                        })
                        .unwrap_or_default();
                    denied.push(DeniedTool { tool, error });
                }
            }
            _ => {}
        }
    }

    let report = stop_message.map(|message| {
        texts
            .iter()
            .filter(|(id, _)| id == &message)
            .map(|(_, text)| text.as_str())
            .collect::<String>()
    });
    Extracted {
        report,
        cost,
        tokens,
        denied,
    }
}

fn add_tokens(total: &mut Tokens, value: Option<&Value>) {
    let Some(value) = value else {
        return;
    };
    total.input += value.get("input").and_then(Value::as_u64).unwrap_or(0);
    total.output += value.get("output").and_then(Value::as_u64).unwrap_or(0);
    total.reasoning += value.get("reasoning").and_then(Value::as_u64).unwrap_or(0);
    if let Some(cache) = value.get("cache") {
        total.cache_read += cache.get("read").and_then(Value::as_u64).unwrap_or(0);
        total.cache_write += cache.get("write").and_then(Value::as_u64).unwrap_or(0);
    }
}

fn sections_ok(report: &str) -> bool {
    let mut next = 0;
    for line in report.lines() {
        if next < HEADINGS.len() && line.trim() == HEADINGS[next] {
            next += 1;
        }
    }
    next == HEADINGS.len()
}

fn collect_citations(root: &Path, report: &str) -> Vec<Citation> {
    let mut citations = Vec::new();
    let mut in_evidence = false;
    for line in report.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## ") {
            in_evidence = trimmed == "## 証拠";
            continue;
        }
        if !in_evidence {
            continue;
        }
        let item = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        let item = item.trim_start_matches('`');
        let Some((path, start, end)) = parse_citation(item) else {
            continue;
        };
        let path = path.replace('\\', "/");
        let status = citation_status(root, &path, start, end);
        citations.push(Citation {
            path,
            start,
            end,
            status: status.to_string(),
        });
    }
    citations
}

fn parse_citation(text: &str) -> Option<(String, u32, u32)> {
    let colon = text.find(':')?;
    let path = &text[..colon];
    if path.is_empty() || path.chars().any(char::is_whitespace) {
        return None;
    }
    let (start, after) = leading_number(&text[colon + 1..])?;
    let mut end = start;
    if let Some(after) = after.strip_prefix('-') {
        let (value, _) = leading_number(after)?;
        end = value;
    }
    Some((path.to_string(), start, end))
}

fn leading_number(text: &str) -> Option<(u32, &str)> {
    let end = text
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    let value = text[..end].parse().ok()?;
    Some((value, &text[end..]))
}

fn citation_status(root: &Path, path: &str, start: u32, end: u32) -> &'static str {
    if Path::new(path).is_absolute() || path.split('/').any(|part| part == "..") {
        return "missing-file";
    }
    let full = root.join(path);
    if !full.is_file() {
        return "missing-file";
    }
    let Ok(text) = std::fs::read_to_string(&full) else {
        return "missing-file";
    };
    let lines = text.lines().count() as u32;
    if start == 0 || end < start || end > lines {
        return "line-out-of-range";
    }
    "ok"
}

fn print_summary(result: &RunResult, result_path: &Path) {
    println!("{}", "-".repeat(60));
    println!("sections: {}", state(result.checks.sections));
    println!("citations: {}", state(result.checks.citations));
    println!("readonly: {}", state(result.checks.readonly));
    for citation in result
        .citations
        .iter()
        .filter(|citation| citation.status != "ok")
        .take(20)
    {
        println!(
            "citation: {}:{}-{} ({})",
            citation.path, citation.start, citation.end, citation.status
        );
    }
    println!("denied tools: {}", result.denied_tools.len());
    println!("cost: {}", result.cost);
    println!("result.json: {}", result_path.display());
}

fn state(value: bool) -> &'static str {
    if value { "ok" } else { "failed" }
}
