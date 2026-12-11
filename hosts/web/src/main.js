import { Runtime } from "./abi.js";
import { connectInput } from "./input.js";
import { BrowserIo } from "./io.js";
import { assetUrl, getLatestRelease, loadReleases } from "./releases.js";
import { Renderer } from "./renderer.js";

const canvas = document.querySelector("canvas");
const viewport = document.querySelector(".studio-viewport");
const frame = document.querySelector(".studio-frame");
const status = document.querySelector('[role="status"]');
const textarea = document.querySelector("textarea");
const picker = document.querySelector('input[type="file"]');
const languageButton = document.querySelector('[data-action="language"]');
const fullscreenButton = document.querySelector('[data-action="fullscreen"]');
const [enterFullscreen, exitFullscreen] = fullscreenButton.children;
const pageChrome = document.querySelectorAll(".site-header, .distribution-guide, .site-footer");
const headerModDownload = document.querySelector('[data-role="header-mod-download"]');
const versionBadge = document.querySelector('[data-role="version-badge"]');
const inlineModDownloads = document.getElementById("inline-mod-downloads");
const inlineDesktopDownloads = document.getElementById("inline-desktop-downloads");
const translations = Array.from(document.querySelectorAll("[data-ja]"), element => ({
  element, en: element.textContent, ja: element.dataset.ja,
}));

const LANG_STORAGE_KEY = "scriptsaber.pageLang";
let releaseManifest = null;
let syncRuntimeLanguage = null;
let userSelectedLanguage = false;

function readSavedSessionLanguage() {
  try {
    const saved = sessionStorage.getItem(LANG_STORAGE_KEY);
    if (saved === "ja" || saved === "en") return saved;
  } catch {
    // Ignore storage restrictions.
  }
  return null;
}

const initialSessionLanguage = readSavedSessionLanguage();

function renderInlineDownloads(language) {
  const latest = getLatestRelease(releaseManifest);
  if (!latest) return;
  const isJa = language === "ja";
  if (versionBadge) {
    versionBadge.textContent = latest.status === "preview"
      ? (isJa ? `v${latest.version} 先行公開` : `v${latest.version} Preview`)
      : `v${latest.version}`;
  }
  if (headerModDownload && latest.mods.length > 0) {
    const primaryMod = latest.mods[0];
    headerModDownload.href = assetUrl(releaseManifest.repository, latest.tag, primaryMod.asset);
    headerModDownload.title = primaryMod.asset;
    headerModDownload.textContent = `PC Mod (${primaryMod.gameVersion})`;
  }
  if (inlineModDownloads) {
    inlineModDownloads.replaceChildren();
    for (const mod of latest.mods) {
      const link = document.createElement("a");
      link.className = "download-link primary";
      link.href = assetUrl(releaseManifest.repository, latest.tag, mod.asset);
      link.title = mod.asset;
      link.setAttribute("download", "");
      link.textContent = isJa
        ? `PC Mod をダウンロード (BS ${mod.gameVersion})`
        : `Download PC Mod (BS ${mod.gameVersion})`;
      inlineModDownloads.append(link);
    }
  }
  if (inlineDesktopDownloads && latest.desktop) {
    inlineDesktopDownloads.replaceChildren();
    const link = document.createElement("a");
    link.className = "download-link";
    link.href = assetUrl(releaseManifest.repository, latest.tag, latest.desktop.asset);
    link.title = latest.desktop.asset;
    link.setAttribute("download", "");
    link.textContent = isJa
      ? `Windows アプリ (v${latest.version})`
      : `Windows App (v${latest.version})`;
    inlineDesktopDownloads.append(link);
  }
}

function initialLanguage() {
  return initialSessionLanguage ?? (/^ja(?:-|$)/i.test(navigator.language) ? "ja" : "en");
}

function setLanguage(language, persist = false) {
  document.documentElement.lang = language;
  for (const { element, en, ja } of translations) {
    element.textContent = language === "ja" ? ja : en;
  }
  languageButton.setAttribute("aria-label", language === "ja" ? "英語に切り替え" : "Switch to Japanese");
  if (persist) {
    userSelectedLanguage = true;
    try {
      sessionStorage.setItem(LANG_STORAGE_KEY, language);
    } catch {
      // Ignore storage restrictions.
    }
    syncRuntimeLanguage?.(language, true);
  }
  renderInlineDownloads(language);
}

function setFullscreen(active) {
  frame.classList.toggle("is-fullscreen", active);
  document.documentElement.classList.toggle("studio-fullscreen", active);
  for (const element of pageChrome) element.inert = active;
  enterFullscreen.hidden = active;
  exitFullscreen.hidden = !active;
}

setLanguage(initialLanguage());
loadReleases().then(data => {
  releaseManifest = data;
  renderInlineDownloads(document.documentElement.lang);
}).catch(() => {});
languageButton.addEventListener("click", () => {
  setLanguage(document.documentElement.lang === "ja" ? "en" : "ja", true);
});
fullscreenButton.addEventListener("click", () => {
  setFullscreen(!frame.classList.contains("is-fullscreen"));
});
window.addEventListener("keydown", event => {
  if (event.key === "Escape" && !event.defaultPrevented && !event.isComposing
      && event.keyCode !== 229 && frame.classList.contains("is-fullscreen")) {
    setFullscreen(false);
    fullscreenButton.focus({ preventScroll: true });
  }
});

let statusTimer;
function report(message, timeout = 8000) {
  clearTimeout(statusTimer);
  status.textContent = message;
  status.hidden = !message;
  if (message && timeout) statusTimer = setTimeout(() => { status.hidden = true; }, timeout);
}

async function main() {
  const runtime = await Runtime.open(new URL("../scriptsaber.wasm", import.meta.url));
  const io = new BrowserIo(runtime, picker, report, capturePreview);
  let renderer = new Renderer(canvas);
  let restoreMessage = "";
  let restoredLanguage = null;
  try {
    restoredLanguage = await io.restore();
  } catch (error) {
    restoreMessage = `Unable to restore browser data (${error.message || String(error)})`;
  }

  let width, height, dpi, step;
  let lastStep = performance.now();
  let invalidated = true;
  let request;
  let stopped = false;

  function resize() {
    if (stopped) return;
    const bounds = viewport.getBoundingClientRect();
    const w = Math.max(1, Math.min(16_384, bounds.width));
    const h = Math.max(1, Math.min(16_384, bounds.height));
    const cap = renderer.gl.getParameter(renderer.gl.MAX_RENDERBUFFER_SIZE);
    const ratio = Math.max(0.25, Math.min(8, window.devicePixelRatio, cap / Math.max(w, h)));
    if (w === width && h === height && ratio === dpi) return;
    width = w;
    height = h;
    dpi = ratio;
    canvas.width = Math.max(1, Math.min(cap, Math.round(width * dpi)));
    canvas.height = Math.max(1, Math.min(cap, Math.round(height * dpi)));
    runtime.viewport(width, height, dpi);
    invalidated = true;
  }

  const focus = connectInput(canvas, textarea, runtime, io, advance, report);

  function capturePreview(rect, size) {
    if (!Array.isArray(rect) || rect.length !== 4 || !rect.every(Number.isFinite)) {
      throw new Error("Invalid preview rectangle");
    }
    let sx = 0, sy = 0, sw, sh;
    if (size === undefined) {
      const clamp = (value, min, max) => Math.min(max, Math.max(min, value));
      const [left, top, right, bottom] = rect.map(edge => edge * dpi);
      sx = clamp(Math.floor(left), 0, canvas.width - 1);
      sy = clamp(Math.floor(top), 0, canvas.height - 1);
      sw = clamp(Math.ceil(right), sx + 1, canvas.width) - sx;
      sh = clamp(Math.ceil(bottom), sy + 1, canvas.height) - sy;
    } else {
      if (!Array.isArray(size) || size.length !== 2
          || !size.every(n => Number.isInteger(n) && n >= 256 && n <= 2048)) {
        throw new Error("Invalid capture dimensions");
      }
      [sw, sh] = size;
    }
    const image = document.createElement("canvas");
    image.width = sw;
    image.height = sh;
    const ctx = image.getContext("2d");
    if (!ctx) throw new Error("Unable to allocate a preview image");

    invalidated = true;
    const render = (logicalWidth, logicalHeight) => {
      // WebGL may discard the drawing buffer at the end of this turn.
      renderer.update(runtime, runtime.step(0));
      renderer.draw(logicalWidth, logicalHeight);
      ctx.drawImage(canvas, sx, sy, sw, sh, 0, 0, sw, sh);
    };
    if (size === undefined) {
      render(width, height);
    } else {
      const originalWidth = canvas.width;
      const originalHeight = canvas.height;
      const gl = renderer.gl;
      const viewport = gl.getParameter(gl.VIEWPORT);
      runtime.studioCommand("ai-capture-begin", `${sw}x${sh}`);
      try {
        canvas.width = sw;
        canvas.height = sh;
        if (gl.drawingBufferWidth !== sw || gl.drawingBufferHeight !== sh) {
          throw new Error("Unable to allocate the requested WebGL capture size");
        }
        render(sw, sh);
      } finally {
        canvas.width = originalWidth;
        canvas.height = originalHeight;
        gl.viewport(...viewport);
        runtime.studioCommand("ai-capture-done");
        step = runtime.step(0);
      }
    }
    const blob = new Promise((resolve, reject) => {
      image.toBlob(data => data ? resolve(data) : reject(new Error("Unable to encode the preview PNG")), "image/png");
    });
    return { blob, width: sw, height: sh };
  }

  function advance(clipboard) {
    if (stopped) return;
    resize();
    const now = performance.now();
    const dt = Math.max(0, (now - lastStep) / 1000);
    lastStep = now;
    step = runtime.step(dt);
    focus(step.focused);
    if (step.pending) io.drain(clipboard, () => advance()).catch(error => report(error.message));
  }

  syncRuntimeLanguage = (language, save) => {
    if (stopped) return;
    runtime.studioCommand(save ? `language ${language}` : `language ${language} nosave`);
    advance();
  };
  if (userSelectedLanguage) {
    syncRuntimeLanguage(document.documentElement.lang, true);
  } else if (initialSessionLanguage) {
    syncRuntimeLanguage(initialSessionLanguage, false);
  } else if (restoredLanguage) {
    setLanguage(restoredLanguage, false);
  } else {
    syncRuntimeLanguage(document.documentElement.lang, false);
  }

  function draw() {
    if (stopped) return;
    try {
      advance();
      const changed = renderer.update(runtime, step);
      if (changed || invalidated) renderer.draw(width, height);
      invalidated = false;
      request = requestAnimationFrame(draw);
    } catch (error) {
      stopped = true;
      report(error.message || String(error), 0);
      console.error(error);
    }
  }

  canvas.addEventListener("webglcontextlost", event => {
    event.preventDefault();
    stopped = true;
    cancelAnimationFrame(request);
    report("WebGL context lost. Waiting for the browser to restore it…", 0);
  });
  canvas.addEventListener("webglcontextrestored", () => {
    renderer = new Renderer(canvas);
    stopped = false;
    invalidated = true;
    report("");
    request = requestAnimationFrame(draw);
  });
  const resizeObserver = new ResizeObserver(resize);
  resizeObserver.observe(viewport);
  window.addEventListener("resize", resize);
  window.addEventListener("pagehide", event => {
    if (!event.persisted) {
      stopped = true;
      resizeObserver.disconnect();
      window.removeEventListener("resize", resize);
      cancelAnimationFrame(request);
      runtime.dispose();
    }
  });

  resize();
  report(restoreMessage);
  request = requestAnimationFrame(draw);
}

main().catch(error => {
  report(error.message || String(error), 0);
  console.error(error);
});
