mod cli_session;
mod files;
mod render;

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cli_session::CliSession;
use serde_json::json;
use studio_engine::{CommandOutput, Result, Session};

const USAGE: &str = "\
Usage:
  scriptsaber-studio open FILE
  scriptsaber-studio restore STATE [--source FILE]
  scriptsaber-studio examples
  scriptsaber-studio example NAME
";

const COMMANDS: &str = "\
replace FILE                       Replace the current buffer with a UTF-8 file and reset the cursor
replace-text BASE_REVISION JSON_ARRAY
                                   Replace UTF-8 byte ranges together. Use {start,end,text} objects
cursor L C                         Move to a 1-based line and Unicode scalar column
show                               Write the current buffer to stdout
status                             Write the document status and revisions as JSON
check                              Validate the current buffer and list surviving mesh names as JSON
diagnostics                        List diagnostics for the current edit as JSON
complete [BYTE_OFFSET]             List completions and argument hints at an offset or the cursor
steps                              List geometry stops and their source positions as JSON
step [N]                           Advance one stop or select stop N (0 before the first call)
controls                           List control points at the displayed stop as JSON
begin-drag BASE DISPLAY STOP STEP ROLE
                                   Begin an edit at the displayed revision and stop
preview-drag ID SEQUENCE X_MM Y_MM  Update the drag. Use - to keep an axis at its drag-start position
commit-edit ID SEQUENCE            Commit the latest preview as one edit
cancel-edit ID                     Discard the active edit
undo BASE                          Undo one edit at the current revision
redo BASE                          Redo one edit at the current revision
camera [get|reset]                 Read or reset the orthographic camera
camera set YAW PITCH ROLL DISTANCE_M [TARGET_X_M TARGET_Y_M TARGET_Z_M]
                                   Set camera angles in degrees and distance in meters
pose SIDE [get|reset]              Read or reset one pose (SIDE is left or right)
pose SIDE set VISIBLE X_M Y_M Z_M RX_DEG RY_DEG RZ_DEG
                                   Set visibility (true/false), position, and rotation
speed SIDE [get|reset|MPS]         Read or set one hand's saber.speed in meters per second
frame [get|on|off|reset]           Read or set on frame evaluation
scene                              Write the structured scene as JSON
examples                           List built-in example names as JSON
example NAME                       Open a built-in example as a new document
ai-context                         Write the current source, diagnostics, and restore state for AI
paste-source [BASE_REVISION] JSON_STRING
                                   Paste plain or Markdown-fenced source as one undoable edit
paste-commands JSON_STRING         Apply a multiline logical command batch until the first error
render FILE                        Write the displayed geometry to a new PNG file
save                               Overwrite the source file with the current buffer
dump [FILE]                        Write the session as TOML to FILE or stdout
help                               List commands
quit                               End the session
";

enum Invocation {
    Help,
    Open(PathBuf),
    Examples,
    Example(String),
    Restore {
        state: PathBuf,
        source: Option<PathBuf>,
    },
}

fn parse_args() -> std::result::Result<Invocation, String> {
    let mut args = std::env::args_os().skip(1);
    let restore = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("-h" | "--help") => return Ok(Invocation::Help),
        Some("open") => false,
        Some("restore") => true,
        Some("examples") => {
            return match args.next() {
                None => Ok(Invocation::Examples),
                Some(arg) if arg == "-h" || arg == "--help" => Ok(Invocation::Help),
                _ => Err("examples does not accept arguments".into()),
            };
        }
        Some("example") => {
            let name = args.next().ok_or("an example name is required")?;
            if name == "-h" || name == "--help" {
                return Ok(Invocation::Help);
            }
            if args.next().is_some() {
                return Err("expected a single example name".into());
            }
            return Ok(Invocation::Example(
                name.into_string()
                    .map_err(|_| "expected a Unicode example name")?,
            ));
        }
        _ => return Err("expected open, restore, examples, or example".into()),
    };
    let mut file = None;
    let mut source = None;
    let mut options = true;
    while let Some(arg) = args.next() {
        if options {
            match arg.to_str() {
                Some("-h" | "--help") => return Ok(Invocation::Help),
                Some("--") => {
                    options = false;
                    continue;
                }
                Some("--source") if restore => {
                    let value = args
                        .next()
                        .filter(|value| value == "-" || !value.as_encoded_bytes().starts_with(b"-"))
                        .ok_or("--source requires a file path")?;
                    source = Some(PathBuf::from(value));
                    continue;
                }
                Some(option) if restore && option.starts_with("--source=") => {
                    source = Some(PathBuf::from(&option["--source=".len()..]));
                    continue;
                }
                Some(option) if option.starts_with('-') && option != "-" => {
                    return Err(format!("unknown option: {option}"));
                }
                _ => {}
            }
        }
        if file.replace(arg).is_some() {
            return Err("expected a single input file".into());
        }
    }
    if source.as_deref().is_some_and(|path| path == Path::new("")) {
        return Err("--source requires a file path".into());
    }
    let file = PathBuf::from(file.ok_or("an input file is required")?);
    if restore {
        Ok(Invocation::Restore {
            state: file,
            source,
        })
    } else {
        Ok(Invocation::Open(file))
    }
}

fn run_command(
    session: &mut CliSession,
    command: &str,
    arg: &str,
    out: &mut impl Write,
) -> Result<bool> {
    match command {
        "save" | "help" | "quit" if !arg.is_empty() => {
            return Err(format!("unexpected argument for {command}").into());
        }
        "replace" => {
            if arg.is_empty() {
                return Err("replace requires a UTF-8 file path".into());
            }
            session.replace(Path::new(arg))?;
        }
        "render" => {
            if arg.is_empty() {
                return Err("render requires a PNG file path".into());
            }
            writeln!(out, "{}", session.render(Path::new(arg))?)?;
        }
        "save" => session.save()?,
        "dump" if !arg.is_empty() => session.dump(Path::new(arg))?,
        "help" => out.write_all(COMMANDS.as_bytes())?,
        "quit" => return Ok(false),
        _ => {
            let document = session.engine.document_id();
            let handled = session.engine.execute(command, arg, |response| {
                match response {
                    CommandOutput::Text(text) => out.write_all(text.as_bytes())?,
                    CommandOutput::Steps(steps) => writeln!(out, "{steps}")?,
                    CommandOutput::Json(mut value) => {
                        if command == "status" {
                            value["source"] =
                                json!(session.source.as_deref().map(Path::to_string_lossy));
                        }
                        writeln!(out, "{value}")?;
                    }
                }
                if command == "step" {
                    out.flush()?;
                }
                Ok(())
            });
            if session.engine.document_id() != document {
                session.detach_files();
            }
            if !handled? {
                let message = if arg.is_empty() {
                    format!("unknown command: {command}")
                } else {
                    format!("unexpected argument for {command}")
                };
                return Err(message.into());
            }
            if command == "step" {
                return Ok(true);
            }
        }
    }
    out.flush()?;
    Ok(true)
}

fn run(invocation: Invocation) -> Result<()> {
    let mut session = match invocation {
        Invocation::Help => {
            let mut out = io::stdout().lock();
            write!(
                out,
                "{USAGE}\nCommands are read one per line from stdin.\n{COMMANDS}"
            )?;
            out.flush()?;
            return Ok(());
        }
        Invocation::Examples => {
            let mut out = io::stdout().lock();
            writeln!(out, "{}", Session::examples_json())?;
            out.flush()?;
            return Ok(());
        }
        Invocation::Example(name) => CliSession::example(&name)?,
        Invocation::Open(path) => CliSession::open(&path)?,
        Invocation::Restore { state, source } => CliSession::restore(&state, source.as_deref())?,
    };
    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    let mut input = stdin.lock();
    let mut out = io::stdout().lock();
    if interactive {
        eprintln!("Opened {}. Type help for commands.", session.engine.name());
    }
    let mut line = String::new();
    loop {
        if interactive {
            eprint!("studio> ");
            io::stderr().flush()?;
        }
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let line = line.trim_end_matches(['\r', '\n']).trim_start();
        if line.is_empty() {
            continue;
        }
        let (command, arg) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match run_command(&mut session, command, arg.trim_start(), &mut out) {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            Err(error) if interactive => eprintln!("studio: {error}"),
            Err(error) => return Err(error),
        }
    }
}

fn main() -> ExitCode {
    let invocation = match parse_args() {
        Ok(invocation) => invocation,
        Err(error) => {
            eprintln!("{USAGE}\nstudio: {error}");
            return ExitCode::from(2);
        }
    };
    match run(invocation) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("studio: {error}");
            ExitCode::FAILURE
        }
    }
}
