use scriptsaber_abi::{MAX_CAPTURE_DIMENSION, MIN_CAPTURE_DIMENSION};
use scriptsaber_authoring::{Result, Swing};
use scriptsaber_model::{FrameEvent, FrameHand};
use scriptsaber_ui::painter::Rect;

use scriptsaber_preview::{Focus, HandSelection, PreviewCamera};
use scriptsaber_views::{DisplayMode, Language};

const REFERENCE: &str = include_str!("dsl-reference.txt");
const COMMANDS: &str = "\
get [--fields <csv>] — Read workspace state. Fields: {fields}. Request steps explicitly for the displayed operation list. Check stepSource for displayedRevision, currentRevision and stale before using line numbers. When evaluation halts, get reports no final meshes and bounds returns an error. meshes lists the name and vertex count of each live right-hand mesh. Merged meshes also list leaf {name, vertices} entries in sources.
diagnostics — Read only the file, dirty state, and diagnostics.
new [name] — Open a 1 m starter with an optional .scriptsaber filename. Retains the draft of a catalog work. A replaced unsaved new workspace is reported separately.
save [name] — Save to the workspace file or save as the supplied .scriptsaber filename.
write — Replace the complete .scriptsaber source as a single undoable edit. Check diagnostics and the optional overwroteUnsavedDraft warning.
complete <line> <col> — Get completion candidates and a signature hint at a 1-based line and Unicode character column.
step <N|last|part.name> — Select geometry stop N (0 is the start), the final stop, or the last operation with the exact target name. The operation sets the preview mode: 3D for parts and trails, a section when drawing a path, and a dedicated view when defining a standalone material or texture.
bounds [all|blade|grip|part.name] — Get the final right-hand mesh bounds in millimeters and vertices for each matching part. Merged parts include the same sources breakdown as get. totalVertices and maxVertices describe the whole hand. vertexBudgetWarning is true at 16,000 vertices or more, for both bounds and get.
rotate <deg> — Set the preview's axial angle in finite degrees.
swing <stop|play [bpm]> [advance <seconds>] — Stop or start at the requested tempo (default: the app's tempo, minimum: 15 BPM). Optionally advance the preview clock by nonnegative seconds.
event <note-cut|wrong-direction|wrong-hand|bomb-cut|full-combo> [left|right] — Fire an event at the current preview time. Cut events default to right; full-combo takes no hand.
combo <N> — Set the trial combo (unsigned 32-bit integer) at the current preview time.
capture [focus <all|blade|grip|part.name|z=<len>|z=<min>..<max>>] [zoom <0.25..16>] [hand <both|right|left>] [pitch <-90..90>] [view <front|side|top|bottom|iso>] [angle <deg>] [mode <3d|section|texture|material>] [step <N|last|part.name>] [swing <bpm> <seconds>] [highlight] [isolate] [size <N|WxH>]
    Defaults to completed 3D with the current hand selection, an upright stopped pose, and regular materials. With step alone, the operation sets the mode. A named step defaults to the last geometry operation, or the last operation if it has no geometry steps. Use step <part.name> mode material to select its latest material step. With mode alone, section selects the latest path-drawing step, while texture and material select the latest step with that data. To inspect a lathe outline, specify its step and mode section.
    Explicit focus defaults to 3D and fits the selected hand (right when both are selected) while showing its surrounding parts. Use capture focus grip.ring zoom 0.8 to frame the ring with more of its surroundings. Zoom sets the camera distance relative to the fit; values below 1 move it farther away. Use focus z=-250mm for a slab extending 60mm either side, or focus z=-280mm..-180mm for explicit limits in saber coordinates. Lengths use mm, cm, or m and allow negative values and zero. An empty slab returns an error.
    Use isolate in 3D to draw only the focused meshes, or the step's target mesh if focus is all. Use size 1024 for a 1024px square or size 1280x720 for a rectangle. Each dimension is {min}..={max} pixels, independent of the window.
    Presets set (angle, pitch): front (0, 0), side (90, 0), top (0, 89), bottom (0, -89), iso (35, 30). Explicit angle and pitch override the preset. The live camera clamps pitch to ±89°. The step, mode, framing, and swing stay visible after capture. Swing starts upright and advances by the given seconds.
write, step, rotate, swing, event, combo, capture, new, and save show the result in Studio, opening the AI tab from other tabs. get, diagnostics, bounds, and complete leave the current tab and preview in place.";

pub fn chat_guide(language: Language) -> String {
    let intro = language.text(
        "You control ScriptSaber by returning one scriptsaber-ai fenced command block per reply. The user pastes it into ScriptSaber's AI tab, runs it, and pastes the auto-copied result back to you. Start with get when editing the open saber. For write, put the full .scriptsaber source on the lines after write. Use capture when you need to inspect the 3D, XY or RZ section, texture, or material preview.",
        "返信ごとに scriptsaber-ai のコードブロックを 1 つ返し、ScriptSaber を操作します。ユーザーが AI タブに貼り付けて実行し、自動コピーされた結果を返します。開いているセイバーを編集する場合は get から始めます。write の次の行から .scriptsaber の全文を記述します。3D・XY または RZ の断面・テクスチャ・材質のプレビューを確認するには capture を使います。",
    );
    guide(intro)
}

pub fn agent_guide(host: &Host) -> String {
    let live = host.live_prefix();
    let exe = host.exe();
    let pipe_arg = host.pipe_arg();
    guide(&format!(
        "Inspect and edit the running ScriptSaber app with {live} <command>.\n\
         Read the current source with {live} get. Omit --pipe for the default pipe (desktop).\n\
         Send the complete source with {live} write --stdin or {live} write --file <path>.\n\
         Check diagnostics alone with {live} diagnostics.\n\
         Save a PNG with {live} capture [options] --out <path.png>.\n\
         PowerShell UTF-8 JSON example: [Console]::OutputEncoding = [Text.UTF8Encoding]::new(); $res = (& \"{exe}\" live{pipe_arg} ai get --fields 'file,dirty,diagnostics') | ConvertFrom-Json\n\
         If connecting to the running window fails due to sandbox/AppContainer pipe isolation, do NOT start a separate ScriptSaber window (it will not have the user's open draft); ask the user for permission to run the command outside the sandbox.\n\
         After editing, check that diagnostics is empty. Inspect capture PNGs from multiple angles or steps before finishing."
    ))
}

fn guide(intro: &str) -> String {
    let fields = GetField::ALL
        .iter()
        .map(|field| field.name())
        .collect::<Vec<_>>()
        .join(",");
    let commands = COMMANDS
        .replace("{fields}", &fields)
        .replace("{min}", &MIN_CAPTURE_DIMENSION.to_string())
        .replace("{max}", &MAX_CAPTURE_DIMENSION.to_string());
    format!("{intro}\n\nAI commands\n{commands}\n\nScriptSaber v1 DSL reference\n{REFERENCE}")
}

#[derive(Default)]
pub struct Host {
    exe: String,
    pipe: String,
}

impl Host {
    pub fn new(exe: String, pipe: String) -> Result<Self> {
        let host = Self { exe, pipe };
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

    fn pipe_arg(&self) -> String {
        if self.pipe.is_empty() {
            String::new()
        } else {
            format!(" --pipe {}", self.pipe)
        }
    }

    fn live_prefix(&self) -> String {
        format!(r#""{}" live{} ai"#, self.exe(), self.pipe_arg())
    }

    pub fn prompt(&self, request: &str) -> String {
        let mut prompt = format!(
            "Inspect and edit the running ScriptSaber app via live AI commands.\n\
             First run \"{}\" ai-guide{} for the DSL specification and exact CLI commands.\n\
             Use {} <command> to work with the open saber.\n\
             Verify that diagnostics is empty before finishing.\n\
             Capture and visually inspect PNGs of the preview at relevant angles or steps.",
            self.exe(),
            self.pipe_arg(),
            self.live_prefix(),
        );
        if !request.trim().is_empty() {
            prompt.push_str("\nRequest: ");
            prompt.push_str(request.trim());
        }
        prompt
    }
}

pub enum Stop<'a> {
    Index(usize),
    Last,
    Target(&'a str),
}

fn named_focus(text: &str) -> Focus {
    match text {
        "all" => Focus::All,
        "blade" => Focus::Blade,
        "grip" => Focus::Grip,
        name => Focus::Part(name.to_owned()),
    }
}

fn parse_focus(text: &str) -> Result<Focus> {
    let Some(z) = text.strip_prefix("z=") else {
        return Ok(named_focus(text));
    };
    let [min, max] = if let Some((min, max)) = z.split_once("..") {
        [parse_length(min)?, parse_length(max)?]
    } else {
        let center = parse_length(z)?;
        [center - 0.06, center + 0.06]
    };
    if min > max {
        return Err("focus Z range requires min <= max".into());
    }
    Ok(Focus::Z {
        name: text.to_owned(),
        range: [min, max],
    })
}

macro_rules! get_fields {
    ($($field:ident => $key:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum GetField { $($field),+ }

        impl GetField {
            const ALL: &[Self] = &[$(Self::$field),+];

            pub(super) fn name(self) -> &'static str {
                match self { $(Self::$field => $key),+ }
            }

            fn parse(name: &str) -> Result<Self> {
                Self::ALL.iter().copied().find(|field| field.name() == name)
                    .ok_or_else(|| format!("Unknown get field: {name:?}").into())
            }
        }
    };
}

get_fields! {
    File => "file",
    Dirty => "dirty",
    Diagnostics => "diagnostics",
    Stop => "stop",
    StepCount => "stepCount",
    StepSource => "stepSource",
    DisplayMode => "displayMode",
    AngleDeg => "angleDeg",
    PitchDeg => "pitchDeg",
    Focus => "focus",
    Zoom => "zoom",
    Hand => "hand",
    Swing => "swing",
    PreviewTime => "previewTime",
    Combo => "combo",
    Source => "source",
    Meshes => "meshes",
    TotalVertices => "totalVertices",
    MaxVertices => "maxVertices",
    VertexBudgetWarning => "vertexBudgetWarning",
    Steps => "steps",
}

#[derive(Default)]
pub struct Capture<'a> {
    pub(super) angle: Option<f32>,
    pub(super) pitch: Option<f32>,
    pub(super) zoom: Option<f32>,
    pub(super) hand: Option<HandSelection>,
    pub(super) focus: Option<Focus>,
    pub(super) mode: Option<DisplayMode>,
    pub(super) stop: Option<Stop<'a>>,
    pub(super) swing: Option<(Swing, f64)>,
    pub(super) highlight: bool,
    pub(super) isolate: bool,
    pub(super) size: Option<[u32; 2]>,
}

pub enum Command<'a> {
    Get(Vec<GetField>),
    Diagnostics,
    Bounds(Focus),
    New(Option<&'a str>),
    Save(Option<&'a str>),
    Write(&'a str),
    Complete(i64, i64),
    Step(Stop<'a>),
    Rotate(f32),
    Swing {
        playing: bool,
        bpm: Option<f64>,
        seconds: f64,
    },
    Event(FrameEvent, Option<FrameHand>),
    Combo(u32),
    Capture(Capture<'a>),
}

impl Command<'_> {
    pub fn changes_preview(&self) -> bool {
        !matches!(
            self,
            Self::Get(_) | Self::Diagnostics | Self::Bounds(_) | Self::Complete(..)
        )
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Get(_) => "get",
            Self::Diagnostics => "diagnostics",
            Self::Bounds(_) => "bounds",
            Self::New(_) => "new",
            Self::Save(_) => "save",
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

pub enum Origin<'a> {
    Chat,
    Agent(&'a str),
}

pub fn parse<'a>(input: &'a str, origin: Origin<'a>) -> Result<Command<'a>> {
    let (line, payload) = match origin {
        Origin::Chat => {
            let block = command_block(input)?;
            let (line, rest) = split_line(block);
            (line.trim_matches(' '), rest)
        }
        Origin::Agent(source) => (input.trim_matches(' '), Some(source)),
    };
    if line.trim() == "write" {
        let source = payload.ok_or("Put the full source on the lines after write")?;
        return Ok(Command::Write(match origin {
            Origin::Chat => source_block(source)?,
            Origin::Agent(_) => source,
        }));
    }
    if payload.is_some_and(|text| !text.trim().is_empty()) {
        return Err("Only write takes a multiline source payload".into());
    }
    let line = line.trim_start();
    let (verb, arguments) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let arguments = arguments.trim_matches(' ');
    let filename = (!arguments.is_empty()).then_some(arguments);
    match verb {
        "new" => return Ok(Command::New(filename)),
        "save" => return Ok(Command::Save(filename)),
        _ => {}
    }
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    Ok(match fields.as_slice() {
        ["get"] => Command::Get(
            GetField::ALL
                .iter()
                .copied()
                .filter(|f| *f != GetField::Steps)
                .collect(),
        ),
        ["get", "--fields" | "fields", _, ..] => {
            let (_, csv) = arguments
                .trim_start()
                .split_once(char::is_whitespace)
                .unwrap();
            Command::Get(
                csv.split(',')
                    .map(str::trim)
                    .map(GetField::parse)
                    .collect::<Result<_>>()?,
            )
        }
        ["diagnostics"] => Command::Diagnostics,
        ["bounds"] => Command::Bounds(Focus::All),
        ["bounds", target] => Command::Bounds(named_focus(target)),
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

fn parse_stop(text: &str) -> Result<Stop<'_>> {
    if text == "last" {
        Ok(Stop::Last)
    } else if text.starts_with(['-', '+']) || text.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(Stop::Index(text.parse().map_err(
            |_| "step requires a nonnegative integer, last, or a target name",
        )?))
    } else {
        Ok(Stop::Target(text))
    }
}

fn parse_angle(text: &str) -> Result<f32> {
    text.parse::<f32>()
        .ok()
        .filter(|angle| angle.is_finite())
        .ok_or_else(|| "angle must be a finite number of degrees".into())
}

fn parse_length(text: &str) -> Result<f32> {
    let (number, scale) = if let Some(number) = text.strip_suffix("mm") {
        (number, 0.001)
    } else if let Some(number) = text.strip_suffix("cm") {
        (number, 0.01)
    } else if let Some(number) = text.strip_suffix('m') {
        (number, 1.0)
    } else {
        (text, 0.0)
    };
    number
        .parse::<f64>()
        .ok()
        .filter(|&value| scale != 0.0 || value == 0.0)
        .map(|value| (value * scale) as f32)
        .filter(|value| value.is_finite())
        .ok_or_else(|| "focus z requires a finite length in mm, cm, or m (or 0)".into())
}

pub fn parse_capture_size(text: &str) -> Result<[u32; 2]> {
    let (width, height) = text.split_once(['x', 'X']).unwrap_or((text, text));
    let parse = |value: &str| {
        value
            .parse::<u32>()
            .ok()
            .filter(|number| (MIN_CAPTURE_DIMENSION..=MAX_CAPTURE_DIMENSION).contains(number))
            .ok_or_else(|| format!("capture size requires N or WxH with each dimension in {MIN_CAPTURE_DIMENSION}..={MAX_CAPTURE_DIMENSION} pixels"))
    };
    Ok([parse(width)?, parse(height)?])
}

pub fn capture_rect([width, height]: [u32; 2]) -> Rect {
    Rect::new(0.0, 0.0, width as f32, height as f32)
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
        .filter(|bpm| scriptsaber_authoring::valid_tempo(*bpm))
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

fn parse_capture<'a>(mut fields: &[&'a str]) -> Result<Capture<'a>> {
    let mut capture = Capture::default();
    let mut preset = None;
    while !fields.is_empty() {
        fields = match fields {
            ["angle", angle, rest @ ..] if capture.angle.is_none() => {
                capture.angle = Some(parse_angle(angle)?);
                rest
            }
            ["pitch", pitch, rest @ ..] if capture.pitch.is_none() => {
                capture.pitch = Some(
                    pitch
                        .parse()
                        .ok()
                        .filter(|value| (-90.0..=90.0).contains(value))
                        .ok_or("pitch must be between -90 and 90 degrees")?,
                );
                rest
            }
            ["zoom", zoom, rest @ ..] if capture.zoom.is_none() => {
                capture.zoom = Some(
                    zoom.parse()
                        .ok()
                        .filter(|value| (0.25..=16.0).contains(value))
                        .ok_or("zoom must be between 0.25 and 16")?,
                );
                rest
            }
            ["hand", hand, rest @ ..] if capture.hand.is_none() => {
                capture.hand = Some(match *hand {
                    "both" => HandSelection::Both,
                    "right" => HandSelection::Right,
                    "left" => HandSelection::Left,
                    _ => return Err("hand must be both, right, or left".into()),
                });
                rest
            }
            ["focus", focus, rest @ ..] if capture.focus.is_none() => {
                capture.focus = Some(parse_focus(focus)?);
                rest
            }
            ["size", size, rest @ ..] if capture.size.is_none() => {
                capture.size = Some(parse_capture_size(size)?);
                rest
            }
            ["isolate", rest @ ..] if !capture.isolate => {
                capture.isolate = true;
                rest
            }
            ["view", view, rest @ ..] if preset.is_none() => {
                preset = Some(match *view {
                    "front" => (0.0, 0.0),
                    "side" => (90.0, 0.0),
                    "top" => (0.0, PreviewCamera::MAX_PITCH),
                    "bottom" => (0.0, -PreviewCamera::MAX_PITCH),
                    "iso" => (35.0, 30.0),
                    _ => return Err("view must be front, side, top, bottom, or iso".into()),
                });
                rest
            }
            ["mode", mode, rest @ ..] if capture.mode.is_none() => {
                capture.mode = Some(match *mode {
                    "3d" => DisplayMode::Preview,
                    "section" => DisplayMode::Section,
                    "texture" => DisplayMode::Texture,
                    "material" => DisplayMode::Material,
                    _ => return Err("mode must be 3d, section, texture, or material".into()),
                });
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
            ["highlight", rest @ ..] if !capture.highlight => {
                capture.highlight = true;
                rest
            }
            _ => {
                return Err(
                    "Unknown, incomplete, or repeated capture option. See the AI guide.".into(),
                );
            }
        };
    }
    if let Some((angle, pitch)) = preset {
        capture.angle.get_or_insert(angle);
        capture.pitch.get_or_insert(pitch);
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
                | "diagnostics"
                | "bounds"
                | "new"
                | "save"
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

pub fn ai_filename(name: &str) -> Result<String> {
    let mut filename = name.to_owned();
    if !filename
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("scriptsaber"))
    {
        filename.push_str(".scriptsaber");
    }
    if filename.contains("..") || !super::source_filename(&filename) {
        return Err("Expected a safe single .scriptsaber filename".into());
    }
    Ok(filename)
}

#[derive(Default)]
pub struct Activity {
    history: std::collections::VecDeque<String>,
    sequence: u64,
}

impl Activity {
    pub fn detail(capture: bool, reply: &serde_json::Value) -> String {
        if capture {
            "preview".to_owned()
        } else if let Some(diagnostics) = reply["diagnostics"].as_array() {
            format!("{} diagnostics", diagnostics.len())
        } else {
            "ok".to_owned()
        }
    }

    pub fn record(&mut self, name: &str, detail: &str) -> String {
        self.sequence += 1;
        if self.history.len() == 20 {
            self.history.pop_front();
        }
        self.history
            .push_back(format!("#{} {name} -> {detail}", self.sequence));
        self.history.make_contiguous().join("\n")
    }

    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn history_for_test(&self) -> &std::collections::VecDeque<String> {
        &self.history
    }
}
