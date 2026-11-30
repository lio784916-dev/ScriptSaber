#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod session;
#[cfg(windows)]
mod windows_host;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows_host::main()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("ScriptSaber Studio desktop requires Windows.");
    std::process::ExitCode::FAILURE
}
