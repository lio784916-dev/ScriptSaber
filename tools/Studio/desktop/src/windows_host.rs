mod dialogs;
mod smoke;
mod webview;

use crate::session::NativeSession;
use dialogs::WindowsPicker;
use smoke::Smoke;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Environment,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, PCWSTR, Result as WinResult, w};

const WAKE: u32 = WM_APP + 1;
const STARTUP_TIMER: usize = 1;
const STARTUP_TIMEOUT_MS: u32 = 30_000;
const WINDOW_CLASS: PCWSTR = w!("ScriptSaberStudio");
const WINDOW_TITLE: PCWSTR = w!("ScriptSaber Studio");
type AppResult<T> = studio_engine::Result<T>;

struct Arguments {
    source: Option<PathBuf>,
    smoke_report: Option<PathBuf>,
}

impl Arguments {
    fn parse(values: impl IntoIterator<Item = OsString>) -> AppResult<Self> {
        let mut source = None;
        let mut smoke_report = None;
        let mut values = values.into_iter();
        while let Some(value) = values.next() {
            if value == "--smoke-test" && smoke_report.is_none() {
                smoke_report = Some(PathBuf::from(
                    values.next().ok_or("--smoke-test requires a report file")?,
                ));
            } else if source.is_none() {
                let path = PathBuf::from(value);
                if !path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("scriptsaber"))
                {
                    return Err("Usage: scriptsaber-studio-desktop [file.scriptsaber]".into());
                }
                source = Some(path);
            } else {
                return Err("Usage: scriptsaber-studio-desktop [file.scriptsaber]".into());
            }
        }
        Ok(Self {
            source,
            smoke_report,
        })
    }
}

pub fn main() -> ExitCode {
    match Arguments::parse(std::env::args_os().skip(1)) {
        Ok(args) => {
            let smoke = args.smoke_report.map(Smoke::new);
            match run(args.source.as_deref(), smoke.as_ref()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    if let Some(smoke) = &smoke {
                        let _ = smoke.failure(&error.to_string());
                    } else {
                        show_error(&error.to_string());
                    }
                    ExitCode::FAILURE
                }
            }
        }
        Err(error) => {
            show_error(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run(source: Option<&Path>, smoke: Option<&Smoke>) -> AppResult<()> {
    let mut session = NativeSession::new(source)?;
    let _apartment = Apartment::new()?;
    let window = Window::create()?;
    let queue = Queue::new(window.0);
    let mut environment = None;
    let mut view: Option<ICoreWebView2> = None;
    let picker = WindowsPicker(window.0);
    let profile = profile_directory(smoke)?;
    std::fs::create_dir_all(&profile)?;
    let profile = wide(profile.as_os_str());

    if unsafe { SetTimer(Some(window.0), STARTUP_TIMER, STARTUP_TIMEOUT_MS, None) } == 0 {
        return Err(Error::from_thread().into());
    }
    if let Some(smoke) = smoke {
        smoke.stage.set("environment");
    }
    webview::start_environment(&queue, PCWSTR(profile.as_ptr()))?;

    let mut message = MSG::default();
    loop {
        match unsafe { GetMessageW(&mut message, None, 0, 0) }.0 {
            -1 => return Err(Error::from_thread().into()),
            0 if smoke.is_some() => {
                return Err("Studio closed before the smoke test completed".into());
            }
            0 => return Ok(()),
            _ => {}
        }
        let host_message = message.hwnd == window.0;
        if host_message && message.message == WM_TIMER && message.wParam.0 == STARTUP_TIMER {
            return Err("Timed out waiting for WebView2 and the first Studio scene".into());
        }
        if !host_message || message.message != WAKE {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }

        while let Some(event) = queue.next() {
            match event {
                Event::Environment(created) => {
                    let created = created?;
                    if let Some(smoke) = smoke {
                        smoke.stage.set("controller");
                        smoke.runtime.replace(webview::browser_version(&created)?);
                    }
                    webview::start_controller(&queue, &created)?;
                    environment = Some(created);
                }
                Event::Controller(created) => {
                    let created = created?;
                    window.attach(&created)?;
                    let env = environment
                        .as_ref()
                        .ok_or("WebView2 environment is unavailable")?;
                    let core = webview::prepare(&queue, env, &created, smoke)?;
                    if let Some(smoke) = smoke {
                        smoke.stage.set("navigation");
                    }
                    window.show();
                    webview::navigate(&core)?;
                    view = Some(core);
                }
                Event::InitialNavigation(succeeded) => {
                    if !succeeded {
                        return Err("The embedded Studio page could not be loaded".into());
                    }
                    if let Some(smoke) = smoke {
                        smoke.stage.set("scene");
                        let core = view.as_ref().ok_or("WebView2 is unavailable")?;
                        smoke.attach(&queue, core)?;
                    } else {
                        unsafe { KillTimer(Some(window.0), STARTUP_TIMER)? };
                    }
                }
                Event::Message { text, dropped } => {
                    let core = view.as_ref().ok_or("WebView2 is unavailable")?;
                    if let Some(smoke) = smoke
                        && smoke.accept(&text)?
                    {
                        return Ok(());
                    }
                    let response = match dropped {
                        Ok(path) => session.handle_message(&text, &picker, path.as_deref()),
                        Err(error) => drop_error(&text, &error),
                    };
                    if let Some(smoke) = smoke {
                        smoke.observe_reply(&response);
                    }
                    webview::reply(core, &response)?;
                }
                Event::SmokeInspection(inspection) => {
                    if let Some(smoke) = smoke {
                        smoke.set_inspection(&inspection);
                    }
                }
                Event::Failure(error) => return Err(error.into()),
            }
        }
    }
}

fn profile_directory(smoke: Option<&Smoke>) -> AppResult<PathBuf> {
    if let Some(smoke) = smoke {
        return Ok(smoke.profile());
    }
    let data = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
    Ok(PathBuf::from(data).join("ScriptSaber/Studio/WebView2"))
}

fn drop_error(message: &str, error: &Error) -> String {
    let id =
        serde_json::from_str::<Value>(message).map_or(Value::Null, |value| value["id"].clone());
    json!({
        "id": id,
        "ok": false,
        "error": {
            "code": "unsupported-file",
            "message": format!("Could not get the dropped file from WebView2: {error}"),
        },
    })
    .to_string()
}

fn show_error(message: &str) {
    let message = wide(message);
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(message.as_ptr()),
            WINDOW_TITLE,
            MB_OK | MB_ICONERROR,
        )
    };
}

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain([0]).collect()
}

struct Apartment;

impl Apartment {
    fn new() -> WinResult<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

thread_local! {
    static CONTROLLER: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
}

struct Window(HWND);

impl Window {
    fn create() -> WinResult<Self> {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
            let module = GetModuleHandleW(None)?;
            let instance = HINSTANCE(module.0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: WINDOW_CLASS,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_thread());
            }

            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                WINDOW_CLASS,
                WINDOW_TITLE,
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1280,
                840,
                None,
                None,
                Some(instance),
                None,
            )
            .map(Self)
        }
    }

    fn attach(&self, controller: &ICoreWebView2Controller) -> WinResult<()> {
        CONTROLLER.with(|current| current.replace(Some(controller.clone())));
        resize(self.0, controller)?;
        unsafe { controller.SetIsVisible(true) }
    }

    fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_SHOW);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(controller) = CONTROLLER.with(|current| current.take()) {
            unsafe {
                let _ = controller.Close();
            }
        }
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn resize(window: HWND, controller: &ICoreWebView2Controller) -> WinResult<()> {
    let mut bounds = RECT::default();
    unsafe {
        GetClientRect(window, &mut bounds)?;
        controller.SetBounds(bounds)
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match message {
        WM_SIZE | WM_MOVE | WM_SETFOCUS => {
            if let Some(controller) = CONTROLLER.with(|current| current.borrow().clone()) {
                let _ = match message {
                    WM_SIZE => resize(window, &controller),
                    WM_MOVE => unsafe { controller.NotifyParentWindowPositionChanged() },
                    _ => unsafe {
                        controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
                    },
                };
            }
        }
        WM_DPICHANGED => {
            // Windows owns the suggested rectangle for the duration of this callback.
            let bounds = unsafe { &*(l_param.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    window,
                    None,
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            return LRESULT(0);
        }
        WM_CLOSE | WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, message, w_param, l_param) }
}

enum Event {
    Environment(WinResult<ICoreWebView2Environment>),
    Controller(WinResult<ICoreWebView2Controller>),
    InitialNavigation(bool),
    Message {
        text: String,
        dropped: WinResult<Option<PathBuf>>,
    },
    SmokeInspection(String),
    Failure(String),
}

#[derive(Clone)]
struct Queue {
    window: HWND,
    events: Rc<RefCell<VecDeque<Event>>>,
}

impl Queue {
    fn new(window: HWND) -> Self {
        Self {
            window,
            events: Rc::default(),
        }
    }

    // A file dialog runs its own message loop. Process bridge requests after
    // the WebView2 callback returns so dialogs cannot reenter session code.
    fn send(&self, event: Event) -> WinResult<()> {
        self.events.borrow_mut().push_back(event);
        unsafe { PostMessageW(Some(self.window), WAKE, WPARAM(0), LPARAM(0)) }
    }

    fn next(&self) -> Option<Event> {
        self.events.borrow_mut().pop_front()
    }
}
