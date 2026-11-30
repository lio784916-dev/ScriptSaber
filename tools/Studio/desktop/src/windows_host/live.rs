use std::io;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use scriptsaber_studio::live::{LiveServer, Request, Response};
use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer};
use windows::core::Error;

use crate::session::{NativeSession, changes_session};

use super::{WAKE, webview};

pub(super) const TIMER: usize = 2;
const PHASE_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) struct Live {
    window: HWND,
    requests: Receiver<Request>,
    _server: LiveServer,
    ready: bool,
    token: u32,
    pending: Option<Pending>,
}

struct Pending {
    request: Request,
    deadline: Instant,
    response: Option<Response>,
}

impl Live {
    pub(super) fn start(window: HWND, name: &str) -> io::Result<Self> {
        let (send, requests) = mpsc::channel();
        // The worker only sends a request and posts a wake-up. The window
        // thread owns the native session and all WebView calls.
        let handle = window.0 as usize;
        let server = LiveServer::start(name, move |request| {
            send.send(request)
                .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "Studio closed"))?;
            let window = HWND(handle as *mut _);
            unsafe { PostMessageW(Some(window), WAKE, WPARAM(0), LPARAM(0)) }
                .map_err(io::Error::other)
        })?;
        Ok(Self {
            window,
            requests,
            _server: server,
            ready: false,
            token: 0,
            pending: None,
        })
    }

    pub(super) fn next(&self) -> Option<Request> {
        self.requests.try_recv().ok()
    }

    pub(super) fn dispatch(
        &mut self,
        request: Request,
        session: &mut NativeSession,
        core: Option<&ICoreWebView2>,
    ) {
        if !request.is_pending() {
            return;
        }
        let Some(core) = core.filter(|_| self.ready) else {
            request.respond(Response::Error("Studio is still starting".into()));
            return;
        };
        if !changes_session(&request.command) {
            let response = session.live_query(&request.command);
            request.respond(response);
            return;
        }
        if self.pending.is_some() {
            request.respond(Response::Error(
                "Studio is applying another live command".into(),
            ));
            return;
        }
        self.token = self.token.checked_add(1).unwrap_or(1);
        if unsafe { SetTimer(Some(self.window), TIMER, 250, None) } == 0 {
            request.respond(Response::Error(Error::from_thread().to_string()));
            return;
        }
        self.pending = Some(Pending {
            request,
            deadline: Instant::now() + PHASE_TIMEOUT,
            response: None,
        });
        if let Err(error) = self.notify(core, "livePrepare") {
            self.finish(core, Response::Error(error.to_string()));
        }
    }

    pub(super) fn message(
        &mut self,
        message: &Value,
        session: &mut NativeSession,
        core: &ICoreWebView2,
    ) -> bool {
        let Some(method) = message["method"].as_str() else {
            return false;
        };
        if method == "liveReady" {
            self.ready = true;
            return true;
        }
        if !matches!(method, "livePrepared" | "liveApplied") {
            return false;
        }
        self.check_timeout(Some(core));
        if message["token"].as_u64() != Some(u64::from(self.token)) {
            return true;
        }
        let Some(pending) = &mut self.pending else {
            return true;
        };
        match (method, &mut pending.response) {
            ("livePrepared", None) => {
                if message["ready"] != true || !pending.request.is_pending() {
                    self.finish(
                        core,
                        Response::Error(
                            "Studio is busy with an edit. Try again when it finishes.".into(),
                        ),
                    );
                    return true;
                }
                let (response, update) = session.live_change(&pending.request.command, self.token);
                let Some(update) = update else {
                    self.finish(core, response);
                    return true;
                };
                pending.deadline = Instant::now() + PHASE_TIMEOUT;
                pending.response = Some(response);
                if let Err(error) = webview::reply(core, &update.to_string()) {
                    self.finish_after_change(
                        core,
                        format!("Studio could not send its UI update: {error}"),
                    );
                }
            }
            ("liveApplied", Some(_)) => {
                if message["ok"] == true {
                    let pending = self.take_pending();
                    pending
                        .request
                        .respond(pending.response.expect("command applied"));
                } else {
                    self.finish_after_change(core, "Studio could not refresh the UI".into());
                }
            }
            _ => {}
        }
        true
    }

    pub(super) fn blocks_web_request(&self, message: &Value) -> bool {
        let applying = self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.response.is_some());
        applying
            && !(message["method"] == "execute"
                && message["params"]["command"]
                    .as_str()
                    .is_some_and(|command| !changes_session(command)))
    }

    pub(super) fn check_timeout(&mut self, core: Option<&ICoreWebView2>) {
        let (Some(pending), Some(core)) = (&self.pending, core) else {
            return;
        };
        let expired = Instant::now() >= pending.deadline;
        if pending.response.is_some() {
            if expired {
                self.finish_after_change(
                    core,
                    "Timed out waiting for Studio to refresh the UI".into(),
                );
            }
        } else if expired || !pending.request.is_pending() {
            self.finish(
                core,
                Response::Error("Timed out waiting for Studio to pause editing".into()),
            );
        }
    }

    fn notify(&self, core: &ICoreWebView2, event: &str) -> windows::core::Result<()> {
        webview::reply(
            core,
            &json!({"event": event, "token": self.token}).to_string(),
        )
    }

    fn take_pending(&mut self) -> Pending {
        unsafe {
            let _ = KillTimer(Some(self.window), TIMER);
        }
        self.pending.take().expect("live command is pending")
    }

    fn finish(&mut self, core: &ICoreWebView2, response: Response) {
        let _ = self.notify(core, "liveRelease");
        self.take_pending().request.respond(response);
    }

    fn finish_after_change(&mut self, core: &ICoreWebView2, ui_error: String) {
        let _ = self.notify(core, "liveRelease");
        let pending = self.take_pending();
        let response = match pending.response {
            Some(Response::Error(error)) => Response::Error(format!("{error}. {ui_error}")),
            _ => Response::Error(format!("Command applied. {ui_error}")),
        };
        pending.request.respond(response);
    }
}
