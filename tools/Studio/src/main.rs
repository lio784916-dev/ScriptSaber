mod editing;
mod files;
mod geometry;
mod render;
mod session;

use std::error::Error;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use scriptsaber_core::{MeshKind, open};
use session::Session;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "\
Usage:
  scriptsaber-studio open FILE
  scriptsaber-studio restore STATE [--source FILE]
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
render FILE                        Write the displayed geometry to a new PNG file
save                               Overwrite the source file with the current buffer
dump [FILE]                        Write the session as TOML to FILE or stdout
help                               List commands
quit                               End the session
";

enum Invocation {
    Help,
    Open(PathBuf),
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
        _ => return Err("expected open or restore".into()),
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
    session: &mut Session,
    command: &str,
    arg: &str,
    out: &mut impl Write,
) -> Result<bool> {
    if !arg.is_empty()
        && !matches!(
            command,
            "replace"
                | "replace-text"
                | "cursor"
                | "complete"
                | "step"
                | "dump"
                | "begin-drag"
                | "preview-drag"
                | "commit-edit"
                | "cancel-edit"
                | "undo"
                | "redo"
                | "render"
        )
    {
        return Err(format!("unexpected argument for {command}").into());
    }
    match command {
        "replace" => {
            if arg.is_empty() {
                return Err("replace requires a UTF-8 file path".into());
            }
            session.replace(Path::new(arg))?;
        }
        "replace-text" => {
            let (base, replacements) = arg
                .split_once(char::is_whitespace)
                .filter(|(_, replacements)| !replacements.trim().is_empty())
                .ok_or("replace-text requires BASE_REVISION JSON_ARRAY")?;
            let base = integer(base, "base revision")?;
            writeln!(
                out,
                "{}",
                session.replace_text(base, replacements.trim_start())?
            )?;
        }
        "cursor" => {
            let position = || -> Option<(i64, i64)> {
                let mut fields = arg.split_whitespace();
                let line = fields.next()?.parse().ok()?;
                let column = fields.next()?.parse().ok()?;
                if fields.next().is_some() {
                    return None;
                }
                Some((line, column))
            };
            let (line, column) = position().ok_or("cursor requires two integers: line column")?;
            session.move_cursor(line, column)?;
        }
        "show" => out.write_all(session.current().as_bytes())?,
        "status" => writeln!(out, "{}", session.status())?,
        "check" => {
            let definition = open(session.current().as_bytes())?;
            let meshes: Vec<_> = definition
                .meshes()
                .iter()
                .map(|mesh| {
                    let block = match mesh.kind() {
                        MeshKind::Blade => "blade",
                        MeshKind::Grip => "grip",
                    };
                    format!("{block}.{}", mesh.name())
                })
                .collect();
            writeln!(out, "{}", serde_json::json!({ "meshes": meshes }))?;
        }
        "diagnostics" => writeln!(out, "{}", session.diagnostics())?,
        "complete" => {
            let offset = if arg.is_empty() {
                None
            } else {
                Some(integer(arg.trim_end(), "byte offset")?)
            };
            writeln!(out, "{}", session.complete(offset)?)?;
        }
        "steps" => session.write_steps(out)?,
        "step" => {
            let requested = if arg.is_empty() {
                None
            } else {
                Some(
                    arg.trim_end()
                        .parse()
                        .map_err(|_| "step requires a nonnegative integer stop number")?,
                )
            };
            session.step(requested, out)?;
            return Ok(true);
        }
        "controls" => writeln!(out, "{}", session.controls()?)?,
        "begin-drag" => {
            let [base, displayed, stop, step, role] =
                arguments(arg, "begin-drag requires BASE DISPLAY STOP STEP ROLE")?;
            let base = integer(base, "base revision")?;
            let displayed = integer(displayed, "displayed revision")?;
            let stop = integer(stop, "stop")?;
            let step = integer(step, "control step")?;
            writeln!(
                out,
                "{}",
                session.begin_drag(base, displayed, stop, step, role)?
            )?;
        }
        "preview-drag" => {
            let [id, sequence, x, y] =
                arguments(arg, "preview-drag requires ID SEQUENCE X_MM Y_MM")?;
            let id = integer(id, "edit ID")?;
            let sequence = integer(sequence, "sequence")?;
            let position = [millimeters(x)?, millimeters(y)?];
            writeln!(out, "{}", session.preview_drag(id, sequence, position)?)?;
        }
        "commit-edit" => {
            let [id, sequence] = arguments(arg, "commit-edit requires ID SEQUENCE")?;
            let id = integer(id, "edit ID")?;
            let sequence = integer(sequence, "sequence")?;
            writeln!(out, "{}", session.commit_edit(id, sequence)?)?;
        }
        "cancel-edit" => {
            let id = integer(arg.trim_end(), "edit ID")?;
            writeln!(out, "{}", session.cancel_edit(id)?)?;
        }
        "undo" => {
            let revision = integer(arg.trim_end(), "base revision")?;
            writeln!(out, "{}", session.undo(revision)?)?;
        }
        "redo" => {
            let revision = integer(arg.trim_end(), "base revision")?;
            writeln!(out, "{}", session.redo(revision)?)?;
        }
        "render" => {
            if arg.is_empty() {
                return Err("render requires a PNG file path".into());
            }
            writeln!(out, "{}", session.render(Path::new(arg))?)?;
        }
        "save" => session.save()?,
        "dump" if arg.is_empty() => out.write_all(session.snapshot()?.as_bytes())?,
        "dump" => session.dump(Path::new(arg))?,
        "help" => out.write_all(COMMANDS.as_bytes())?,
        "quit" => return Ok(false),
        _ => return Err(format!("unknown command: {command}").into()),
    }
    out.flush()?;
    Ok(true)
}

fn arguments<'a, const N: usize>(arg: &'a str, usage: &str) -> Result<[&'a str; N]> {
    arg.split_whitespace()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| usage.into())
}

fn integer<T: std::str::FromStr>(field: &str, name: &str) -> Result<T> {
    field
        .parse()
        .map_err(|_| format!("{name} requires a nonnegative integer").into())
}

fn millimeters(field: &str) -> Result<Option<f64>> {
    if field == "-" {
        return Ok(None);
    }
    Ok(Some(
        field
            .parse()
            .map_err(|_| "expected a position in millimeters or -")?,
    ))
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
        Invocation::Open(path) => Session::open(&path)?,
        Invocation::Restore { state, source } => Session::restore(&state, source.as_deref())?,
    };
    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    let mut input = stdin.lock();
    let mut out = io::stdout().lock();
    if interactive {
        eprintln!("Opened {}. Type help for commands.", session.name());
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
