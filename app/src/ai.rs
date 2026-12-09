mod interface;

use serde::Deserialize;

use crate::{
    FrameEvent, FrameHand,
    authoring::{Result, Swing},
    settings::Language,
};

pub(crate) use interface::State;

const REFERENCE: &str = include_str!("authoring/session/dsl-reference.txt");
const COMMANDS: &str = "\
get — Read the file name, complete current source, diagnostics, steps, and preview state.
write — Replace the complete .scriptsaber source as a single undoable edit. Inspect the returned diagnostics.
complete <line> <col> — Get completion candidates and a signature hint at a 1-based line and Unicode character column.
step <N|last> — Select geometry stop N (0 is the start) or the final stop. The operation sets the 3D, XY section, texture, or material view.
rotate <deg> — Set the preview's axial angle in finite degrees.
swing <stop|play [bpm]> [advance <seconds>] — Stop or start at the requested tempo (default: the app's tempo, minimum: 15 BPM). Optionally advance the preview clock by nonnegative seconds.
event <note-cut|wrong-direction|wrong-hand|bomb-cut|full-combo> [left|right] — Fire an event at the current preview time. Cut events default to right; full-combo takes no hand.
combo <N> — Set the trial combo (unsigned 32-bit integer) at the current preview time.
capture [angle <deg>] [step <N|last>] [swing <bpm> <seconds>] — Capture the current preview image after applying the supplied options. Swing starts at its upright pose and advances by the given seconds.";

pub(crate) fn chat_guide(language: Language) -> String {
    let intro = language.text(
        "You control ScriptSaber by returning one scriptsaber-ai fenced command block per reply. The user pastes it into ScriptSaber's AI tab, runs it, and pastes the auto-copied result back to you. Start with get when editing the open saber. For write, put the full .scriptsaber source on the lines after write. Use capture when you need to inspect the 3D, XY section, texture, or material preview.",
        "返信ごとに scriptsaber-ai のコードブロックを 1 つ返し、ScriptSaber を操作します。ユーザーが AI タブに貼り付けて実行し、自動コピーされた結果を返します。開いているセイバーを編集する場合は get から始めます。write の次の行から .scriptsaber の全文を記述します。3D・XY 断面・テクスチャ・材質のプレビューを確認するには capture を使います。",
    );
    guide(intro)
}

pub(crate) fn agent_guide(host: &Host) -> String {
    let live = host.live_prefix();
    let exe = host.exe();
    let pipe_arg = if host.pipe.is_empty() {
        String::new()
    } else {
        format!(" --pipe {}", host.pipe)
    };
    guide(&format!(
        "Inspect and edit the running ScriptSaber app with {live} <command>.\n\
         Read the current source with {live} get. Omit --pipe for the default pipe (desktop).\n\
         Send the complete source with {live} write --stdin or {live} write --file <path>.\n\
         Check diagnostics alone with \"{exe}\" live{pipe_arg} studio diagnostics.\n\
         Save a PNG with {live} capture [options] --out <path.png>.\n\
         PowerShell UTF-8 JSON example: [Console]::OutputEncoding = [Text.UTF8Encoding]::new(); $res = (& \"{exe}\" live{pipe_arg} ai get) | ConvertFrom-Json\n\
         If connecting to the running window fails due to sandbox/AppContainer pipe isolation, do NOT start a separate ScriptSaber window (it will not have the user's open draft); ask the user for permission to run the command outside the sandbox.\n\
         After editing, check that diagnostics is empty. Inspect capture PNGs from multiple angles or steps before finishing."
    ))
}

fn guide(intro: &str) -> String {
    format!("{intro}\n\nAI commands\n{COMMANDS}\n\nScriptSaber v1 DSL reference\n{REFERENCE}")
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Host {
    exe: String,
    pipe: String,
}

impl Host {
    pub(crate) fn from_json(source: &str) -> Result<Self> {
        let host: Self = serde_json::from_str(source)?;
        if host.exe.chars().any(|c| c.is_control() || c == '"') {
            return Err("The host executable must be a single path without quotes".into());
        }
        if host.pipe.len() > 48
            || !host
                .pipe
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("The pipe name must contain up to 48 ASCII letters, digits, dots, underscores or hyphens".into());
        }
        Ok(host)
    }

    fn exe(&self) -> &str {
        if self.exe.is_empty() {
            "ScriptSaber.exe"
        } else {
            &self.exe
        }
    }

    fn live_prefix(&self) -> String {
        let exe = self.exe();
        if self.pipe.is_empty() {
            format!(r#""{exe}" live ai"#)
        } else {
            format!(r#""{exe}" live --pipe {} ai"#, self.pipe)
        }
    }

    fn prompt(&self, request: &str) -> String {
        let mut prompt = format!(
            "Inspect and edit the running ScriptSaber app via live AI commands.\n\
             First run \"{}\" ai-guide for the DSL specification and exact CLI commands.\n\
             Use {} <command> to work with the open saber.\n\
             Verify that diagnostics is empty before finishing.\n\
             Capture and visually inspect PNGs of the preview at relevant angles or steps.",
            self.exe(),
            self.live_prefix(),
        );
        if !request.trim().is_empty() {
            prompt.push_str("\nRequest: ");
            prompt.push_str(request.trim());
        }
        prompt
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Stop {
    Index(usize),
    Last,
}

impl Stop {
    pub fn resolve(self, count: usize) -> usize {
        match self {
            Self::Index(index) => index,
            Self::Last => count,
        }
    }
}

#[derive(Default)]
pub(crate) struct Capture {
    pub angle: Option<f32>,
    pub stop: Option<Stop>,
    pub swing: Option<(Swing, f64)>,
}

pub(crate) enum Command<'a> {
    Get,
    Write(&'a str),
    Complete(i64, i64),
    Step(Stop),
    Rotate(f32),
    Swing {
        playing: bool,
        bpm: Option<f64>,
        seconds: f64,
    },
    Event(FrameEvent, Option<FrameHand>),
    Combo(u32),
    Capture(Capture),
}

impl Command<'_> {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Write(_) => "write",
            Self::Complete(..) => "complete",
            Self::Step(_) => "step",
            Self::Rotate(_) => "rotate",
            Self::Swing { .. } => "swing",
            Self::Event(..) => "event",
            Self::Combo(_) => "combo",
            Self::Capture(_) => "capture",
        }
    }
}

pub(crate) enum Origin<'a> {
    Chat,
    Agent(&'a str),
}

pub(crate) fn parse<'a>(input: &'a str, origin: Origin<'a>) -> Result<Command<'a>> {
    let (line, payload) = match origin {
        Origin::Chat => {
            let block = command_block(input)?;
            let (line, rest) = split_line(block);
            (line.trim(), rest)
        }
        Origin::Agent(source) => (input.trim(), Some(source)),
    };
    if line == "write" {
        let source = payload.ok_or("Put the full source on the lines after write")?;
        return Ok(Command::Write(match origin {
            Origin::Chat => source_block(source)?,
            Origin::Agent(_) => source,
        }));
    }
    if payload.is_some_and(|text| !text.trim().is_empty()) {
        return Err("Only write takes a multiline source payload".into());
    }
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    Ok(match fields.as_slice() {
        ["get"] => Command::Get,
        ["complete", line, col] => Command::Complete(
            line.parse()
                .map_err(|_| "complete requires a 1-based line and column")?,
            col.parse()
                .map_err(|_| "complete requires a 1-based line and column")?,
        ),
        ["step", stop] => Command::Step(parse_stop(stop)?),
        ["rotate", degrees] => Command::Rotate(parse_angle(degrees)?),
        ["swing", mode, args @ ..] => parse_swing(mode, args)?,
        ["event", kind, hand @ ..] => {
            let event = match *kind {
                "note-cut" => FrameEvent::NoteCut,
                "wrong-direction" => FrameEvent::WrongDirection,
                "wrong-hand" => FrameEvent::WrongHand,
                "bomb-cut" => FrameEvent::BombCut,
                "full-combo" => FrameEvent::FullCombo,
                _ => return Err("Unknown trial event".into()),
            };
            let hand = match (event, hand) {
                (FrameEvent::FullCombo, []) => None,
                (FrameEvent::FullCombo, _) => return Err("full-combo takes no hand".into()),
                (_, ["left"]) => Some(FrameHand::Left),
                (_, [] | ["right"]) => Some(FrameHand::Right),
                _ => return Err("event hand must be left or right".into()),
            };
            Command::Event(event, hand)
        }
        ["combo", number] => {
            Command::Combo(number.parse().map_err(|_| "combo requires a u32 count")?)
        }
        ["capture", options @ ..] => Command::Capture(parse_capture(options)?),
        _ => {
            return Err(
                "Unknown command or invalid arguments. See the AI guide for command syntax.".into(),
            );
        }
    })
}

fn parse_stop(text: &str) -> Result<Stop> {
    if text == "last" {
        Ok(Stop::Last)
    } else {
        Ok(Stop::Index(text.parse().map_err(
            |_| "step requires a nonnegative integer or last",
        )?))
    }
}

fn parse_angle(text: &str) -> Result<f32> {
    text.parse::<f32>()
        .ok()
        .filter(|angle| angle.is_finite())
        .ok_or_else(|| "angle must be a finite number of degrees".into())
}

fn parse_seconds(text: &str) -> Result<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .ok_or_else(|| "advance requires finite nonnegative seconds".into())
}

fn parse_bpm(text: &str) -> Result<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|bpm| crate::authoring::valid_tempo(*bpm))
        .ok_or_else(|| "swing BPM must be finite and at least 15".into())
}

fn parse_swing(mode: &str, args: &[&str]) -> Result<Command<'static>> {
    let (playing, bpm, advance) = match (mode, args) {
        ("stop", _) => (false, None, args),
        ("play", [] | ["advance", ..]) => (true, None, args),
        ("play", [bpm, rest @ ..]) => (true, Some(parse_bpm(bpm)?), rest),
        _ => return Err("swing requires stop or play [bpm]".into()),
    };
    let seconds = match advance {
        [] => 0.0,
        ["advance", seconds] => parse_seconds(seconds)?,
        _ => return Err("Use advance <seconds> after the swing mode".into()),
    };
    Ok(Command::Swing {
        playing,
        bpm,
        seconds,
    })
}

fn parse_capture(mut fields: &[&str]) -> Result<Capture> {
    let mut capture = Capture::default();
    while !fields.is_empty() {
        fields = match fields {
            ["angle", angle, rest @ ..] if capture.angle.is_none() => {
                capture.angle = Some(parse_angle(angle)?);
                rest
            }
            ["step", stop, rest @ ..] if capture.stop.is_none() => {
                capture.stop = Some(parse_stop(stop)?);
                rest
            }
            ["swing", bpm, seconds, rest @ ..] if capture.swing.is_none() => {
                capture.swing = Some((Swing::upright(parse_bpm(bpm)?), parse_seconds(seconds)?));
                rest
            }
            _ => return Err("Use capture [angle <deg>] [step <N|last>] [swing <bpm> <seconds>], once per option".into()),
        };
    }
    Ok(capture)
}

fn split_line(text: &str) -> (&str, Option<&str>) {
    let Some(end) = text.find(['\r', '\n']) else {
        return (text, None);
    };
    let (line, newline) = text.split_at(end);
    (
        line,
        Some(newline.strip_prefix("\r\n").unwrap_or(&newline[1..])),
    )
}

fn fence(line: &str) -> Option<(usize, &str)> {
    let line = line.trim();
    let ticks = line.bytes().take_while(|&byte| byte == b'\x60').count();
    (ticks >= 3).then(|| (ticks, line[ticks..].trim()))
}

fn command_block(input: &str) -> Result<&str> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input).trim_start();
    if split_line(input).0.trim() == "write" {
        return Ok(input);
    }
    let mut remaining = input;
    let mut fenced = None;
    let mut bare = None;
    let mut multiple_bare = false;
    loop {
        let (line, rest) = split_line(remaining);
        if let Some((ticks, label)) = fence(line) {
            let language = matches!(label, "scriptsaber-ai" | "ai");
            let (body, after) = fenced_body(
                rest.ok_or("Close the Markdown code block before running the command")?,
                ticks,
                language || label.is_empty(),
            )?;
            let body = body.trim_start();
            if (language || label.is_empty() && is_command_line(split_line(body).0))
                && fenced.replace(body).is_some()
            {
                return Err("Paste one AI command at a time".into());
            }
            remaining = after;
        } else if let Some(rest) = rest {
            if is_command_line(line) {
                if line.trim() == "write" && fenced.is_none() && bare.is_none() {
                    return Ok(remaining);
                }
                multiple_bare |= bare.replace(line).is_some();
            }
            remaining = rest;
        } else {
            if is_command_line(line) {
                multiple_bare |= bare.replace(line).is_some();
            }
            break;
        }
    }
    if multiple_bare && fenced.is_none() {
        return Err("Paste one AI command at a time".into());
    }
    Ok(fenced.or(bare).unwrap_or(input))
}

fn is_command_line(line: &str) -> bool {
    matches!(
        line.split_ascii_whitespace().next(),
        Some(
            "get"
                | "write"
                | "complete"
                | "step"
                | "rotate"
                | "swing"
                | "event"
                | "combo"
                | "capture"
        )
    )
}

fn source_block(source: &str) -> Result<&str> {
    let (line, rest) = split_line(source.trim_start());
    if let Some((ticks, "scriptsaber")) = fence(line) {
        return fenced_body(
            rest.ok_or("The scriptsaber code block is empty")?,
            ticks,
            false,
        )
        .map(|(body, _)| body);
    }
    Ok(source)
}

fn fenced_body(mut rest: &str, ticks: usize, nested_source: bool) -> Result<(&str, &str)> {
    let text = rest;
    let mut nested = None;
    loop {
        let (line, next) = split_line(rest);
        match fence(line) {
            Some((length, "")) if nested.is_some_and(|inner| length >= inner) => nested = None,
            Some((length, "")) if nested.is_none() && length >= ticks => {
                return Ok((&text[..text.len() - rest.len()], next.unwrap_or("")));
            }
            Some((length, "scriptsaber")) if nested_source && nested.is_none() => {
                nested = Some(length);
            }
            _ => {}
        }
        rest = next.ok_or("Close the Markdown code block before running the command")?;
    }
}
