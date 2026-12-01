use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config::Config;

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const DEFAULT_TIMEOUT_SECONDS: u64 = 1800;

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
    pub game_dir: &'a Path,
    pub run_dir: &'a Path,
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

        let started = Instant::now();
        let mut ok = true;
        let mut timed_out = false;
        let mut exit_code = None;
        for step in &definition.run {
            let args = argv(step, host, &cwd, self.root, self.game_dir);
            write_header(&mut log, &args, &cwd);
            let outcome = run_step(&args, &cwd, timeout, &mut log)?;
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
}

fn argv(
    step: &[String],
    host: Option<&str>,
    cwd: &Path,
    root: &Path,
    game_dir: &Path,
) -> Vec<String> {
    let mut args: Vec<String> = step
        .iter()
        .map(|arg| substitute(arg, root, game_dir))
        .collect();
    if host == Some("wsl") {
        let mut wsl = vec![
            "wsl.exe".to_string(),
            "--cd".to_string(),
            cwd.display().to_string(),
        ];
        wsl.append(&mut args);
        args = wsl;
    }
    args
}

fn substitute(arg: &str, root: &Path, game_dir: &Path) -> String {
    arg.replace("{root}", &root.display().to_string())
        .replace("{gameDir}", &game_dir.display().to_string())
}

fn write_header(log: &mut File, args: &[String], cwd: &Path) {
    let _ = writeln!(log, "> {} (cwd: {})", args.join(" "), cwd.display());
    let _ = log.flush();
}

fn run_step(
    args: &[String],
    cwd: &Path,
    timeout: Duration,
    log: &mut File,
) -> Result<Step, String> {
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
        if started.elapsed() >= timeout {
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
