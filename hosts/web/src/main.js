import { Runtime } from "./abi.js";
import { connectInput } from "./input.js";
import { BrowserIo } from "./io.js";
import { Renderer } from "./renderer.js";

const canvas = document.querySelector("canvas");
const status = document.querySelector('[role="status"]');
const textarea = document.querySelector("textarea");
const picker = document.querySelector('input[type="file"]');

let statusTimer;
function report(message, timeout = 8000) {
  clearTimeout(statusTimer);
  status.textContent = message;
  status.hidden = !message;
  if (message && timeout) statusTimer = setTimeout(() => { status.hidden = true; }, timeout);
}

async function main() {
  const runtime = await Runtime.open(new URL("../scriptsaber.wasm", import.meta.url));
  const io = new BrowserIo(runtime, picker, report);
  let renderer = new Renderer(canvas);
  let restoreMessage = "";
  try {
    await io.restore();
  } catch (error) {
    restoreMessage = `Unable to restore browser data (${error.message || String(error)})`;
  }

  let width, height, dpi, step;
  let lastStep = performance.now();
  let invalidated = true;
  let request;
  let stopped = false;

  function resize() {
    const bounds = canvas.getBoundingClientRect();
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
  window.addEventListener("pagehide", event => {
    if (!event.persisted) {
      stopped = true;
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
