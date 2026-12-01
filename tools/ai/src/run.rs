use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config::Config;

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const DEFAULT_TIMEOUT_SECONDS: u64 = 1800;
const OPTIONAL_PARAM: &str = "requirePixels";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub id: String,
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub log: String,
}

pub struct Runner<'a> {
    pub config: &'a Config,
    pub root: &'a Path,
    pub original_root: &'a Path,
    pub game_dir: &'a Path,
    pub run_dir: &'a Path,
    pub params: &'a BTreeMap<String, String>,
}

struct Step {
    exit_code: Option<i32>,
    timed_out: bool,
}

impl Runner<'_> {
    pub fn run(&self, id: &str) -> Result<CommandResult, String> {
        let definition = &self.config.commands[id];
        let log_name = format!("logs/{id}.log");
        let log_path = self.run_dir.join("logs").join(format!("{id}.log"));
        let mut log = File::create(&log_path)
            .map_err(|e| format!("cannot create {}: {e}", log_path.display()))?;

        let started = Instant::now();
        let _lock = match &definition.lock {
            Some(name) => match Lock::acquire(&self.lock_path(name)) {
                Ok(lock) => Some(lock),
                Err(message) => {
                    let _ = writeln!(log, "lock: {message}");
                    log.flush()
                        .map_err(|e| format!("cannot write {}: {e}", log_path.display()))?;
                    return Ok(CommandResult {
                        id: id.to_string(),
                        ok: false,
                        exit_code: None,
                        timed_out: false,
                        duration_ms: started.elapsed().as_millis() as u64,
                        log: log_name,
                    });
                }
            },
            None => None,
        };

        let cwd = definition
            .cwd
            .as_ref()
            .map_or_else(|| self.root.to_path_buf(), |cwd| self.root.join(cwd));
        let host = definition.host.as_deref();
        let timeout = Duration::from_secs(
            definition
                .timeout
                .or(self.config.defaults.timeout)
                .unwrap_or(DEFAULT_TIMEOUT_SECONDS),
        );

        let mut ok = true;
        let mut timed_out = false;
        let mut exit_code = None;
        for step in &definition.run {
            let args = self.argv(step, host, &cwd)?;
            write_header(&mut log, &args, &cwd);
            // The timeout of an ID is the deadline for all of its commands.
            let budget = timeout.saturating_sub(started.elapsed());
            let outcome = run_step(&args, &cwd, budget, &mut log)?;
            exit_code = outcome.exit_code;
            if !outcome.timed_out && exit_code == Some(0) {
                continue;
            }
            ok = false;
            timed_out = outcome.timed_out;
            break;
        }
        log.flush()
            .map_err(|e| format!("cannot write {}: {e}", log_path.display()))?;

        Ok(CommandResult {
            id: id.to_string(),
            ok,
            exit_code,
            timed_out,
            duration_ms: started.elapsed().as_millis() as u64,
            log: log_name,
        })
    }

    fn lock_path(&self, name: &str) -> PathBuf {
        self.original_root
            .join("target")
            .join("ai")
            .join(format!("{name}.lock"))
    }

    fn argv(&self, step: &[String], host: Option<&str>, cwd: &Path) -> Result<Vec<String>, String> {
        let powershell_command = is_powershell_command(step);
        let mut args = Vec::new();
        for element in step {
            args.push(self.substitute(element, powershell_command)?);
        }
        if host == Some("wsl") {
            let mut wsl = vec![
                "wsl.exe".to_string(),
                "--cd".to_string(),
                cwd.display().to_string(),
            ];
            wsl.append(&mut args);
            args = wsl;
        }
        Ok(args)
    }

    fn substitute(&self, element: &str, powershell: bool) -> Result<String, String> {
        let escape = |value: &str| {
            if powershell {
                value.replace('\'', "''")
            } else {
                value.to_string()
            }
        };
        let pixels = match self.params.get(OPTIONAL_PARAM) {
            Some(value) if !value.is_empty() => pixel_fragment(value)?,
            _ => String::new(),
        };
        let mut text = element
            .replace("{root}", &escape(&self.root.display().to_string()))
            .replace("{gameDir}", &escape(&self.game_dir.display().to_string()))
            .replace(&format!("{{{OPTIONAL_PARAM}}}"), &pixels);
        for (name, value) in self.params {
            if name == OPTIONAL_PARAM {
                continue;
            }
            text = text.replace(&format!("{{{name}}}"), &escape(value));
        }
        Ok(text)
    }
}

fn is_powershell_command(step: &[String]) -> bool {
    let Some(program) = step.first() else {
        return false;
    };
    let name = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    (name == "powershell" || name == "powershell.exe")
        && step.iter().any(|argument| argument == "-Command")
}

pub fn parse_pixels(value: &str) -> Result<Vec<String>, String> {
    let mut parts = Vec::new();
    for part in value.split(',') {
        let Some((kind, name)) = part.split_once('.') else {
            return Err(format!("invalid requirePixels part: {part}"));
        };
        let valid = (kind == "blade" || kind == "grip")
            && !name.is_empty()
            && name.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '_' || character == '-'
            });
        if !valid {
            return Err(format!("invalid requirePixels part: {part}"));
        }
        parts.push(part.to_string());
    }
    if parts.is_empty() {
        return Err("requirePixels is empty".to_string());
    }
    Ok(parts)
}

fn pixel_fragment(value: &str) -> Result<String, String> {
    let parts = parse_pixels(value)?;
    let quoted: Vec<String> = parts.iter().map(|part| format!("'{part}'")).collect();
    Ok(format!(" -RequirePixels {}", quoted.join(",")))
}

fn write_header(log: &mut File, args: &[String], cwd: &Path) {
    let _ = writeln!(log, "> {} (cwd: {})", args.join(" "), cwd.display());
    let _ = log.flush();
}

fn run_step(args: &[String], cwd: &Path, budget: Duration, log: &mut File) -> Result<Step, String> {
    if budget.is_zero() {
        let _ = writeln!(
            log,
            "error: the timeout of the command expired before {} started",
            args[0]
        );
        return Ok(Step {
            exit_code: None,
            timed_out: true,
        });
    }
    let stdout = log
        .try_clone()
        .map_err(|e| format!("cannot duplicate the log: {e}"))?;
    let stderr = log
        .try_clone()
        .map_err(|e| format!("cannot duplicate the log: {e}"))?;
    let mut child = match Command::new(&args[0])
        .args(&args[1..])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            let _ = writeln!(log, "error: cannot start {}: {error}", args[0]);
            return Ok(Step {
                exit_code: None,
                timed_out: false,
            });
        }
    };

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(Step {
                    exit_code: status.code(),
                    timed_out: false,
                });
            }
            Ok(None) => {}
            Err(error) => {
                kill_tree(child.id());
                let _ = child.wait();
                let _ = writeln!(log, "error: cannot wait for {}: {error}", args[0]);
                return Ok(Step {
                    exit_code: None,
                    timed_out: false,
                });
            }
        }
        if started.elapsed() >= budget {
            kill_tree(child.id());
            let exit_code = child.wait().ok().and_then(|status| status.code());
            return Ok(Step {
                exit_code,
                timed_out: true,
            });
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn kill_tree(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

struct Lock {
    path: PathBuf,
}

impl Lock {
    fn acquire(path: &Path) -> Result<Lock, String> {
        for _ in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    writeln!(file, "{}", std::process::id())
                        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                    return Ok(Lock {
                        path: path.to_path_buf(),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let pid = std::fs::read_to_string(path)
                        .ok()
                        .and_then(|text| text.trim().parse::<u32>().ok());
                    match pid {
                        Some(pid) if process_alive(pid) => {
                            return Err(format!(
                                "{} is held by the live process {pid}",
                                path.display()
                            ));
                        }
                        _ => {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                }
                Err(error) => {
                    return Err(format!("cannot create {}: {error}", path.display()));
                }
            }
        }
        Err(format!("cannot take {}", path.display()))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn process_alive(pid: u32) -> bool {
    // `tasklist` exits with 0 even when no task matches the filter, so the
    // listing itself decides whether the process exists.
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .filter_map(|line| line.split(',').nth(1))
        .any(|field| field.trim().trim_matches('"') == pid.to_string())
}
