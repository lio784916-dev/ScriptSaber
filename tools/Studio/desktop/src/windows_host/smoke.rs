use super::webview::ORIGIN;
use super::{Event, Queue, wide};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON, COREWEBVIEW2_DOWNLOAD_STATE,
    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED, ICoreWebView2,
    ICoreWebView2DownloadOperation,
};
use webview2_com::{ExecuteScriptCompletedHandler, StateChangedEventHandler};
use windows::Win32::Foundation::{E_FAIL, E_POINTER};
use windows::core::{Error, PCWSTR, Result};

pub(super) const NAVIGATION_PROBE_URL: &str = "https://navigation-check.invalid/";

pub(super) fn observe_preview_download(
    download: &ICoreWebView2DownloadOperation,
    path: &Path,
) -> Result<()> {
    let report = path.with_extension("json");
    let listener = StateChangedEventHandler::create(Box::new(move |operation, _| {
        let operation = operation.ok_or(E_POINTER)?;
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
        let mut received = 0;
        unsafe { operation.State(&mut state)? };
        let (state, interrupt) = match state {
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => ("completed", None),
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => {
                let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                unsafe { operation.InterruptReason(&mut reason)? };
                ("interrupted", Some(reason.0))
            }
            _ => return Ok(()),
        };
        unsafe { operation.BytesReceived(&mut received)? };
        std::fs::write(
            &report,
            json!({"state": state, "receivedBytes": received, "interruptReason": interrupt})
                .to_string(),
        )
        .map_err(|error| Error::new(E_FAIL, error.to_string()))
    }));
    unsafe { download.add_StateChanged(&listener, &mut 0) }
}

const LIVE_JS: &str = include_str!("live-smoke.js");
const SMOKE_JS: &str = r#"(navigationProbeUrl, observeLive, verifyPreviewPng) => {
    const bridge = window.chrome.webview;
    const inspection = () => ({
        ready: document.querySelector(".studio")?.dataset.ready,
        status: document.getElementById("engine-status")?.textContent,
        canvas: document.getElementById("preview-canvas")?.dataset.renderState,
        visibility: document.visibilityState,
    });
    const send = report => bridge.postMessage({studioDesktopSmoke: report});
    let requestId = Number.MAX_SAFE_INTEGER;
    const execute = command => new Promise(resolve => {
        const id = requestId--;
        bridge.addEventListener("message", function onReply(event) {
            if (event.data?.id !== id) return;
            bridge.removeEventListener("message", onReply);
            resolve(event.data);
        });
        bridge.postMessage({id, method: "execute", params: {command}});
    });
    const pause = () => new Promise(resolve => setTimeout(resolve, 150));
    const checkNavigation = async (initial, canvas) => {
        const originalRoot = document.querySelector(".studio");
        const originalUrl = window.location.href;
        const original = (await execute("show")).result.text;
        const end = new TextEncoder().encode(original).length;
        const suffix = "\n// Unsaved navigation smoke test\n";
        const edits = [{start: end, end, text: suffix}];
        const edit = await execute(`replace-text ${initial.revision} ${JSON.stringify(edits)}`);
        const afterEdit = (await execute("status")).result.value;
        window.location.assign(navigationProbeUrl);
        await pause();
        window.location.reload();
        await pause();
        const after = (await execute("status")).result.value;
        const afterText = (await execute("show")).result.text;
        return {
            sameDocument: window.location.href === originalUrl
                && originalRoot === document.querySelector(".studio")
                && canvas === document.getElementById("preview-canvas"),
            sourcePreserved: edit.ok === true && afterText === original + suffix
                && after.name === initial.name && after.revision === afterEdit.revision
                && after.revision > initial.revision,
            dirty: afterEdit.dirty === true && after.dirty === true,
        };
    };
    const checkPreviewPng = async canvas => {
        document.getElementById("open-share").click();
        const dialog = document.getElementById("share-dialog");
        const button = document.getElementById("save-preview-png");
        const ready = () => dialog.open && !button.disabled;
        const deadline = performance.now() + 8000;
        while (!ready() && performance.now() < deadline) await pause();
        if (!ready()) throw new Error("Save PNG was unavailable in the sharing dialog");

        // Observe the original blob while Chromium handles the real download.
        const gl = canvas.getContext("webgl2");
        const calls = { drawElements: 0, bufferData: 0, bufferSubData: 0 };
        const methods = Object.entries(calls).map(([name]) => [name, gl[name]]);
        for (const [name, method] of methods) {
            gl[name] = (...args) => {
                calls[name]++;
                return method.apply(gl, args);
            };
        }
        const createObjectURL = URL.createObjectURL;
        const pending = Promise.withResolvers();
        URL.createObjectURL = blob => {
            const url = createObjectURL.call(URL, blob);
            if (blob.type === "image/png") pending.resolve(blob);
            return url;
        };
        let timeout;
        let blob;
        try {
            timeout = setTimeout(() => pending.reject(new Error("Save PNG did not produce a blob")), 8000);
            button.click();
            blob = await pending.promise;
        } finally {
            clearTimeout(timeout);
            URL.createObjectURL = createObjectURL;
            for (const [name, method] of methods) gl[name] = method;
        }

        const bitmap = await createImageBitmap(blob);
        const width = bitmap.width;
        const height = bitmap.height;
        const image = new OffscreenCanvas(width, height).getContext("2d");
        image.drawImage(bitmap, 0, 0);
        bitmap.close();
        const { data } = image.getImageData(0, 0, width, height);
        let opaque = 0, redPixels = 0, bluePixels = 0, darkPixels = 0;
        for (let i = 0; i < data.length; i += 4) {
            const r = data[i], g = data[i + 1], b = data[i + 2];
            if (data[i + 3] === 255) opaque++;
            if (r > 100 && r > g + 30 && r > b + 30) redPixels++;
            if (b > 100 && b > r + 30 && b > g + 30) bluePixels++;
            if (r < 60 && g < 60 && b < 60) darkPixels++;
        }
        const bytes = new Uint8Array(await blob.arrayBuffer());
        const checksum = bytes.reduce((hash, byte) => Math.imul(hash ^ byte, 0x01000193) >>> 0, 0x811c9dc5);
        return {
            width, height, canvasWidth: canvas.width, canvasHeight: canvas.height,
            opaque, redPixels, bluePixels, darkPixels, bytes: bytes.length, checksum,
            draws: calls.drawElements, uploads: calls.bufferData + calls.bufferSubData,
            notice: document.getElementById("share-notice")?.textContent,
        };
    };
    const collect = async canvas => {
        try {
            const status = await execute("status");
            const navigation = navigationProbeUrl ? await checkNavigation(status.result.value, canvas) : null;
            const previewPng = verifyPreviewPng ? await checkPreviewPng(canvas) : null;
            send({
                status,
                navigation,
                previewPng,
                resources: performance.getEntriesByType("resource").map(entry => entry.name),
                drawn: canvas.dataset.renderState === "drawn",
                glError: canvas.getContext("webgl2")?.getError(),
            });
            if (observeLive) observeLive(bridge);
        } catch (error) {
            send({failure: {...inspection(), error: String(error)}});
        }
    };
    const deadline = performance.now() + 8000;
    const waitForScene = () => {
        const canvas = document.getElementById("preview-canvas");
        if (canvas?.dataset.renderState === "drawn" && canvas.width > 0 && canvas.height > 0) {
            void collect(canvas);
            return;
        }
        const page = inspection();
        if (page.ready === "error" || performance.now() > deadline) {
            send({failure: page});
            return;
        }
        requestAnimationFrame(waitForScene);
    };
    requestAnimationFrame(waitForScene);
    return inspection();
}"#;

#[derive(Clone, Default)]
pub(super) struct Stats {
    pub(super) served: Rc<Cell<u32>>,
    pub(super) blocked_external: Rc<Cell<u32>>,
    pub(super) blocked_navigations: Rc<Cell<u32>>,
    pub(super) blocked_probe_requests: Rc<Cell<u32>>,
    pub(super) wasm: Rc<Cell<u32>>,
}

pub(super) struct Smoke {
    report: PathBuf,
    verify_navigation: bool,
    verify_live: bool,
    verify_preview_png: bool,
    ready: Cell<bool>,
    pub(super) stage: Cell<&'static str>,
    pub(super) runtime: RefCell<String>,
    inspection: RefCell<Value>,
    last_ipc_error: RefCell<Value>,
    replies: Cell<u32>,
    pub(super) stats: Stats,
}

impl Smoke {
    pub(super) fn new(report: PathBuf) -> Self {
        Self {
            report,
            verify_navigation: std::env::var_os("SCRIPTSABER_STUDIO_TEST_BLOCKED_NAVIGATION")
                .as_deref()
                == Some("1".as_ref()),
            verify_live: std::env::var_os("SCRIPTSABER_STUDIO_TEST_LIVE").as_deref()
                == Some("1".as_ref()),
            verify_preview_png: std::env::var_os("SCRIPTSABER_STUDIO_TEST_PREVIEW_PNG").as_deref()
                == Some("1".as_ref()),
            ready: Cell::new(false),
            stage: Cell::new("startup"),
            runtime: RefCell::default(),
            inspection: RefCell::default(),
            last_ipc_error: RefCell::default(),
            replies: Cell::default(),
            stats: Stats::default(),
        }
    }

    pub(super) fn profile(&self) -> PathBuf {
        self.report.with_extension("webview2")
    }

    pub(super) fn preview_png_path(&self) -> Option<PathBuf> {
        self.verify_preview_png
            .then(|| self.report.with_extension("preview.png"))
    }

    pub(super) fn attach(&self, queue: &Queue, core: &ICoreWebView2) -> Result<()> {
        let queue = queue.clone();
        let handler =
            ExecuteScriptCompletedHandler::create(Box::new(
                move |status, inspection| match status {
                    Ok(()) => queue.send(Event::SmokeInspection(inspection)),
                    Err(error) => queue.send(Event::Failure(format!(
                        "Could not inspect Studio page ({error})"
                    ))),
                },
            ));
        let url = json!(self.verify_navigation.then_some(NAVIGATION_PROBE_URL));
        let probe = if self.verify_live { LIVE_JS } else { "null" };
        let script = wide(format!(
            "({SMOKE_JS})({url}, {probe}, {})",
            self.verify_preview_png
        ));
        unsafe { core.ExecuteScript(PCWSTR(script.as_ptr()), &handler) }
    }

    pub(super) fn set_inspection(&self, text: &str) {
        self.inspection
            .replace(serde_json::from_str(text).unwrap_or(Value::Null));
    }

    pub(super) fn observe_reply(&self, response: &str) {
        self.replies.set(self.replies.get() + 1);
        if let Ok(response) = serde_json::from_str::<Value>(response)
            && let Some(error) = response.get("error")
        {
            self.last_ipc_error.replace(error.clone());
        }
    }

    pub(super) fn accept(&self, text: &str) -> studio_engine::Result<bool> {
        let message: Value = serde_json::from_str(text)?;
        if self.verify_live
            && let Some(observation) = message.get("studioDesktopLive")
        {
            let path = self.report.with_extension("live.json");
            std::fs::write(path, serde_json::to_vec(observation)?)?;
            return Ok(true);
        }
        let Some(report) = message.get("studioDesktopSmoke") else {
            return Ok(false);
        };
        if let Some(failure) = report.get("failure") {
            self.inspection.replace(failure.clone());
            return Err("Studio window smoke probe failed".into());
        }
        let resources = report["resources"]
            .as_array()
            .ok_or("Missing Studio resource timings")?;
        let served = self.stats.served.get();
        let ipc = &report["status"];
        let external_entries = resources
            .iter()
            .filter(|entry| {
                !entry.as_str().is_some_and(|url| {
                    url.strip_prefix(ORIGIN)
                        .is_some_and(|path| path.starts_with('/'))
                })
            })
            .count();
        let external_requests = self.stats.blocked_external.get() as usize + external_entries;
        let blocked_probe_requests = self.stats.blocked_probe_requests.get() as usize;
        let expected_external = if self.verify_navigation {
            blocked_probe_requests
        } else {
            0
        };
        let wasm_requests = self.stats.wasm.get()
            + resources
                .iter()
                .filter(|entry| entry.as_str().is_some_and(|url| url.ends_with(".wasm")))
                .count() as u32;
        let navigation = &report["navigation"];
        let blocked_navigations = self.stats.blocked_navigations.get();
        let navigation_preserved = !self.verify_navigation
            || (blocked_navigations == 2
                && navigation["sameDocument"] == true
                && navigation["sourcePreserved"] == true
                && navigation["dirty"] == true);
        if !navigation_preserved
            || report["drawn"] != true
            || report["glError"] != 0
            || ipc["ok"] != true
            || ipc["result"]["kind"] != "json"
            || !ipc["result"]["value"].is_object()
            || external_requests != expected_external
            || wasm_requests != 0
            || served < 3
        {
            return Err(format!("Studio window smoke test failed: {report}").into());
        }

        self.write(&json!({
            "ok": true,
            "stage": "complete",
            "runtime": self.runtime.borrow().as_str(),
            "sceneDrawn": true,
            "glError": 0,
            "ipc": ipc["result"]["value"],
            "servedResources": served,
            "externalRequests": external_requests,
            "blockedProbeRequests": blocked_probe_requests,
            "wasmRequests": wasm_requests,
            "resourceTimings": resources,
            "blockedNavigations": blocked_navigations,
            "navigation": navigation,
            "previewPng": report["previewPng"],
        }))?;
        self.ready.set(true);
        Ok(true)
    }

    pub(super) fn waiting_for_window_test(&self) -> bool {
        (self.verify_live || self.verify_preview_png) && self.ready.get()
    }

    pub(super) fn failure(&self, error: &str) -> studio_engine::Result<()> {
        self.write(&json!({
            "ok": false,
            "stage": self.stage.get(),
            "page": &*self.inspection.borrow(),
            "ipcReplies": self.replies.get(),
            "lastIpcError": &*self.last_ipc_error.borrow(),
            "runtime": self.runtime.borrow().as_str(),
            "servedResources": self.stats.served.get(),
            "externalRequests": self.stats.blocked_external.get(),
            "blockedNavigations": self.stats.blocked_navigations.get(),
            "wasmRequests": self.stats.wasm.get(),
            "error": error,
        }))
    }

    fn write(&self, report: &Value) -> studio_engine::Result<()> {
        std::fs::write(&self.report, serde_json::to_vec_pretty(report)?)?;
        Ok(())
    }
}
