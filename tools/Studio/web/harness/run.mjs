import { randomUUID } from "node:crypto";
import { mkdir, readFile, readdir, rename, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { baselineGates, measureBaseline } from "./baseline.mjs";
import { installBrowserProbe, readBrowserProbe } from "./browser-probe.mjs";
import { serveDist } from "./static-server.mjs";

const dist = fileURLToPath(new URL("../dist/", import.meta.url));
const runs = fileURLToPath(new URL("../../../../target/web-harness/runs/", import.meta.url));
const viewport = { width: 1440, height: 900 };
const startupTimeout = 30_000;
const runTimeout = 60_000;
const closeTimeout = 5_000;
const pngNames = ["full-page.png", "preview-canvas.png"];
const requiredGates = {
  startup: "Serve dist and navigate to it using Chromium within 30 seconds",
  ...baselineGates,
  "webgl2-errors": "gl.getError() returns 0 and no WebGL2 errors were observed",
  screenshots: "A 1440 × 900 full-page PNG and a non-empty preview canvas PNG",
  "page-errors": "0 uncaught page errors or crashes",
  "console-errors": "0 console.error messages",
  "external-network": "0 external network requests",
  "failed-network": "0 failed local requests or HTTP responses",
  cleanup: "Close the temporary Chromium instance and HTTP server",
};

class DeadlineError extends Error {}

async function before(deadline, action) {
  const remaining = deadline - Date.now();
  if (remaining <= 0) throw new DeadlineError("Deadline expired");
  let timer;
  try {
    const timeout = new Promise((_, reject) => {
      timer = setTimeout(() => reject(new DeadlineError("Deadline expired")), remaining);
    });
    return await Promise.race([action(remaining), timeout]);
  } finally {
    clearTimeout(timer);
  }
}

function describe(error) {
  return error instanceof Error ? error.stack ?? error.message : String(error);
}

async function monitor(context, site, log) {
  const external = new Set();
  const failed = [];
  const wasmResponses = [];
  const pageErrors = [];
  const consoleErrors = [];
  const local = url => new URL(url).origin === site.origin;

  function externalRequest(url) {
    if (!external.has(url)) log("network.external", url);
    external.add(url);
  }

  context.on("request", request => {
    const url = new URL(request.url());
    if ((url.protocol === "http:" || url.protocol === "https:") && !local(url)) externalRequest(url.href);
  });
  await context.route("**/*", route => {
    const url = route.request().url();
    if (local(url)) return route.continue();
    externalRequest(url);
    return route.abort("blockedbyclient");
  });
  await context.routeWebSocket("**/*", socket => {
    const url = new URL(socket.url());
    const httpOrigin = `${url.protocol === "wss:" ? "https:" : "http:"}//${url.host}`;
    if (httpOrigin !== site.origin) {
      externalRequest(url.href);
    } else {
      const failure = { url: url.href, error: "The static Studio server does not accept WebSockets" };
      failed.push(failure);
      log("network.failed", failure);
    }
    return socket.close();
  });
  context.on("requestfailed", request => {
    if (local(request.url())) {
      const failure = { url: request.url(), error: request.failure()?.errorText ?? "Unknown error" };
      failed.push(failure);
      log("network.failed", failure);
    }
  });
  context.on("response", response => {
    const url = new URL(response.url());
    const entry = { url: url.href, status: response.status() };
    log("network.response", entry);
    if (response.status() >= 400) failed.push(entry);
    if (response.ok() && local(url) && url.pathname.endsWith(".wasm")) wasmResponses.push(entry);
  });
  context.on("console", message => {
    const entry = { type: message.type(), text: message.text(), location: message.location() };
    log("console", entry);
    if (message.type() === "error") consoleErrors.push(entry);
  });
  context.on("weberror", event => {
    const message = describe(event.error());
    pageErrors.push(message);
    log("pageerror", message);
  });
  context.on("page", page => page.on("crash", () => {
    pageErrors.push("Chromium page crashed");
    log("page.crash", page.url());
  }));

  return { external, failed, wasmResponses, pageErrors, consoleErrors };
}

function pngDimensions(image) {
  if (image.length < 24 || !image.subarray(0, 8).equals(Buffer.from("89504e470d0a1a0a", "hex"))) {
    throw new Error("Playwright did not produce a PNG image");
  }
  return { width: image.readUInt32BE(16), height: image.readUInt32BE(20) };
}

async function publish(dir, run, logs, captures) {
  const artifacts = ["result.json", "harness.log", ...Object.keys(captures)].sort();
  if (run.passed && pngNames.some(name => !artifacts.includes(name))) {
    throw new Error("Missing required passing-run screenshot");
  }

  for (const [name, capture] of Object.entries(captures)) {
    await writeFile(join(dir, name), capture);
  }
  await writeFile(join(dir, "harness.log"), logs.map(log => JSON.stringify(log)).join("\n") + "\n");
  await writeFile(join(dir, "result.json"), JSON.stringify({ ...run, artifacts }, null, 2) + "\n");
  const done = { runId: run.runId, passed: run.passed, artifacts };
  const marker = join(dir, "done.json");
  const temporaryMarker = join(dir, ".done.json.tmp");
  await writeFile(temporaryMarker, JSON.stringify(done, null, 2) + "\n");
  await rename(temporaryMarker, marker);

  const published = JSON.parse(await readFile(marker, "utf8"));
  const result = JSON.parse(await readFile(join(dir, "result.json"), "utf8"));
  const files = (await readdir(dir)).filter(name => name !== "done.json").sort();
  if (published.runId !== run.runId || published.passed !== run.passed || result.runId !== run.runId ||
      result.passed !== run.passed || JSON.stringify(published.artifacts) !== JSON.stringify(files) ||
      JSON.stringify(result.artifacts) !== JSON.stringify(files) ||
      JSON.stringify(artifacts) !== JSON.stringify(files)) {
    throw new Error("Published run ID, pass status or artifact list does not match this run");
  }
  for (const name of artifacts) {
    const artifact = await stat(join(dir, name));
    if (!artifact.isFile() || artifact.size === 0) throw new Error(`Missing or empty artifact: ${name}`);
  }
  return done;
}

async function run() {
  const runId = randomUUID();
  const dir = join(runs, runId);
  await mkdir(runs, { recursive: true });
  await mkdir(dir);

  const started = Date.now();
  const controller = new AbortController();
  const captures = {};
  const logs = [];
  const gates = new Map();
  const failures = [];
  const log = (channel, detail) => logs.push({ elapsedMs: Date.now() - started, channel, detail });
  const gate = (name, actual, passed) => gates.set(name, {
    name, expected: requiredGates[name], actual, passed: passed === true,
  });
  let phase = "setup";
  function enter(nextPhase) {
    phase = nextPhase;
    log("phase", nextPhase);
  }
  function failure(error) {
    const detail = { phase, timeout: error instanceof DeadlineError || error?.name === "TimeoutError", error: describe(error) };
    failures.push(detail);
    log("harness.error", detail);
    return detail;
  }

  const startupDeadline = started + startupTimeout;
  let http;
  let browserServer;
  let traffic;
  let page;
  try {
    await before(startupDeadline, async () => {
      enter("serve-dist");
      http = await serveDist(dist, controller.signal, log);
      log("server.listening", http.url.href);

      enter("launch-chromium");
      const { chromium } = await import("playwright");
      if (controller.signal.aborted) return;
      const launched = await chromium.launchServer({
        host: "127.0.0.1",
        headless: true,
        timeout: Math.max(1, startupDeadline - Date.now()),
        args: [
          "--use-gl=angle",
          "--use-angle=swiftshader",
          "--enable-unsafe-swiftshader",
          "--disable-background-networking",
          "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
        ],
      });
      if (controller.signal.aborted) {
        await launched.kill();
        return;
      }
      browserServer = launched;
      const browser = await before(startupDeadline, timeout => chromium.connect(browserServer.wsEndpoint(), { timeout }));
      log("browser", { version: browser.version(), pid: browserServer.process().pid });

      enter("configure-browser");
      const context = await browser.newContext({ viewport, deviceScaleFactor: 1, serviceWorkers: "block" });
      traffic = await monitor(context, http.url, log);
      await context.addInitScript(installBrowserProbe);
      page = await context.newPage();

      enter("navigate");
      const response = await before(startupDeadline, timeout => page.goto(http.url.href, {
        waitUntil: "load", timeout,
      }));
      if (!response?.ok()) throw new Error(`Studio navigation returned HTTP ${response?.status() ?? "no response"}`);
      gate("startup", { url: http.url.href, status: response.status(), elapsedMs: Date.now() - started }, true);
    });

    const runDeadline = Date.now() + runTimeout;
    await before(runDeadline, async () => {
      enter("wait-for-studio");
      await before(runDeadline, timeout => page.locator(
        '[data-testid="studio-app"][data-ready="true"], [data-testid="studio-app"][data-ready="error"]',
      ).waitFor({ timeout }));
      await page.evaluate(() => document.fonts.ready.then(() => true));

      enter("measure-baseline");
      await measureBaseline(page, traffic.wasmResponses, gate);

      enter("capture-screenshots");
      captures["full-page.png"] = await before(runDeadline, timeout => page.screenshot({ animations: "disabled", timeout }));
      captures["preview-canvas.png"] = await before(runDeadline, timeout => page.getByTestId("preview-canvas")
        .screenshot({ animations: "disabled", timeout }));
      const fullPage = pngDimensions(captures["full-page.png"]);
      const previewCanvas = pngDimensions(captures["preview-canvas.png"]);
      gate("screenshots", { fullPage, previewCanvas }, fullPage.width === viewport.width &&
        fullPage.height === viewport.height && previewCanvas.width > 0 && previewCanvas.height > 0);

      enter("check-webgl2-errors");
      const gl = (await readBrowserProbe(page))?.gl;
      gate("webgl2-errors", gl ? { lastError: gl.error, observedErrors: gl.errors } : null,
        gl?.error === 0 && gl.errors.length === 0);
    });
  } catch (error) {
    controller.abort();
    const detail = failure(error);
    if (!gates.has("startup")) gate("startup", detail, false);
  }

  const cleanupFailures = [];
  if (browserServer) {
    enter("close-chromium");
    try {
      await before(Date.now() + closeTimeout, () => browserServer.close());
    } catch (error) {
      cleanupFailures.push(failure(error));
      enter("kill-chromium");
      try {
        await before(Date.now() + closeTimeout, () => browserServer.kill());
      } catch (killError) {
        cleanupFailures.push(failure(killError));
        browserServer.process().kill("SIGKILL");
      }
    }
  }
  if (http) {
    enter("close-server");
    try {
      await before(Date.now() + closeTimeout, () => http.close());
    } catch (error) {
      cleanupFailures.push(failure(error));
    }
  }
  controller.abort();
  gate("cleanup", cleanupFailures, cleanupFailures.length === 0);

  if (traffic) {
    gate("page-errors", traffic.pageErrors, traffic.pageErrors.length === 0);
    gate("console-errors", traffic.consoleErrors, traffic.consoleErrors.length === 0);
    gate("external-network", [...traffic.external], traffic.external.size === 0);
    gate("failed-network", traffic.failed, traffic.failed.length === 0);
  }
  for (const name of Object.keys(requiredGates)) {
    if (!gates.has(name)) gate(name, null, false);
  }

  const checks = [...gates.values()];
  const passed = failures.length === 0 && checks.every(check => check.passed);
  const result = {
    runId, passed, durationMs: Date.now() - started, url: http?.url.href ?? null,
    viewport: { ...viewport, deviceScaleFactor: 1 }, gates: checks, failures,
  };
  // Publishing the marker cannot be canceled, so finish it before deciding the exit status.
  const done = await publish(dir, result, logs, captures);
  console.log(JSON.stringify({
    ...done, directory: dir, durationMs: result.durationMs,
    gateCount: checks.length, failedGates: checks.filter(check => !check.passed).map(check => check.name),
  }));
  return passed ? 0 : 1;
}

try {
  process.exitCode = await run();
} catch (error) {
  console.error(describe(error));
  process.exitCode = 1;
}
