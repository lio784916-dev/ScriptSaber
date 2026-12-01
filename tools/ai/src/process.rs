use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(50);

pub struct Outcome {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
}

pub struct Spec<'a> {
    pub program: &'a str,
    pub args: &'a [String],
    pub cwd: &'a Path,
    pub env: &'a [(String, String)],
    pub stdout: Stdio,
    pub stderr: Stdio,
}

/// Start a process, wait for it within the budget, and kill its tree when the
/// budget runs out.
pub fn execute(spec: Spec<'_>, budget: Duration) -> Result<Outcome, String> {
    let mut command = Command::new(spec.program);
    command
        .args(spec.args)
        .current_dir(spec.cwd)
        .stdin(Stdio::null())
        .stdout(spec.stdout)
        .stderr(spec.stderr);
    for (name, value) in spec.env {
        command.env(name, value);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot start {}: {error}", spec.program))?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(Outcome {
                    exit_code: status.code(),
                    timed_out: false,
                });
            }
            Ok(None) => {}
            Err(error) => {
                kill_tree(child.id());
                let _ = child.wait();
                return Err(format!("cannot wait for {}: {error}", spec.program));
            }
        }
        if started.elapsed() >= budget {
            kill_tree(child.id());
            let exit_code = child.wait().ok().and_then(|status| status.code());
            return Ok(Outcome {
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
