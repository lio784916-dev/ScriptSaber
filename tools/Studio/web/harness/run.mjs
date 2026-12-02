import { randomUUID } from "node:crypto";
import { mkdir, readFile, readdir, rename, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { sectionDragGates, sectionDragScreenshots, runSectionDragScenarios } from "./section-drag-scenarios.mjs";
import { steppingGates, steppingScreenshots, runSteppingScenarios } from "./stepping-scenarios.mjs";
import { sharingGates, sharingScreenshots, runSharingScenarios, runMobileSharingScenario } from "./sharing-scenarios.mjs";
import { baselineGates, measureBaseline, measurePreviewFraming, measureWebGlStatus } from "./baseline.mjs";
import { bloomGates, bloomScreenshots, runBloomScenarios } from "./bloom-scenarios.mjs";
import { installBrowserProbe, readBrowserProbe } from "./browser-probe.mjs";
import { editorGates, editorScreenshots, runEditContextScenario, runEditorScenarios } from "./editor-scenarios.mjs";
import {
  previewGates, previewScreenshots, runInitialSpeedScenario, runMobileDrawerScenario, runPreviewControlsScenarios,
} from "./preview-controls-scenarios.mjs";
import { previewExportArtifact, previewExportGates, runPreviewExportScenarios } from "./preview-export-scenarios.mjs";
import { serveDist } from "./static-server.mjs";
import { runSurfaceScenarios, surfaceGates, surfaceScreenshots } from "./surface-scenarios.mjs";
import { runSwingScenario, swingGates, swingScreenshots } from "./swing-scenarios.mjs";

const dist = fileURLToPath(new URL("../dist/", import.meta.url));
const runs = fileURLToPath(new URL("../../../../target/web-harness/runs/", import.meta.url));
const viewport = { width: 1440, height: 900 };
const startupTimeout = 30_000;
const runTimeout = 60_000;
const closeTimeout = 5_000;
const screenshotTargets = {
  "full-page.png": null,
  "preview-canvas.png": "preview-canvas",
  ...editorScreenshots,
  ...surfaceScreenshots,
  ...bloomScreenshots,
  ...previewScreenshots,
  ...steppingScreenshots,
  ...sectionDragScreenshots,
  ...sharingScreenshots,
  ...swingScreenshots,
};
const requiredImages = [...Object.keys(screenshotTargets), previewExportArtifact];
const requiredGates = {
  startup: "Serve dist and navigate to it using Chromium within 30 seconds",
  ...baselineGates,
  ...editorGates,
  ...surfaceGates,
  ...bloomGates,
  ...previewGates,
  ...steppingGates,
  ...sectionDragGates,
  ...sharingGates,
  ...previewExportGates,
  ...swingGates,
  "webgl2-errors": "gl.getError() returns 0 and no WebGL2 errors were observed",
  screenshots: "All required screenshots and the original downloaded preview PNG",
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
    throw new Error("An image artifact does not have a PNG header");
  }
  return { width: image.readUInt32BE(16), height: image.readUInt32BE(20) };
}

async function publish(dir, run, logs, captures) {
  const artifacts = ["result.json", "harness.log", ...Object.keys(captures)].sort();
  if (run.passed && requiredImages.some(name => !artifacts.includes(name))) {
    throw new Error("Missing required passing-run PNG");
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
  const traffic = [];
  let http;
  let browserServer;
  let browser;
  let page;
  async function newPage(options = {}) {
    const context = await browser.newContext({ viewport, deviceScaleFactor: 1, serviceWorkers: "block", ...options });
    context.setDefaultTimeout(5_000);
    const observed = await monitor(context, http.url, log);
    traffic.push(observed);
    await context.addInitScript(installBrowserProbe);
    return context.newPage();
  }

  async function waitForStudio(target, deadline) {
    await before(deadline, timeout => target.locator(
      '[data-testid="studio-app"][data-ready="true"], [data-testid="studio-app"][data-ready="error"]',
    ).waitFor({ timeout }));
    await target.evaluate(() => document.fonts.ready.then(() => true));
  }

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
      browser = await before(startupDeadline, timeout => chromium.connect(browserServer.wsEndpoint(), { timeout }));
      log("browser", { version: browser.version(), pid: browserServer.process().pid });

      enter("configure-browser");
      page = await newPage();

      enter("navigate");
      const response = await before(startupDeadline, timeout => page.goto(http.url.href, {
        waitUntil: "load", timeout,
      }));
      if (!response?.ok()) throw new Error(`Studio navigation returned HTTP ${response?.status() ?? "no response"}`);
      gate("startup", { url: http.url.href, status: response.status(), elapsedMs: Date.now() - started }, true);
    });

    const runDeadline = Date.now() + runTimeout;
    async function capture(name, screenshotPage = page) {
      const target = screenshotTargets[name] === null ? screenshotPage : screenshotPage.getByTestId(screenshotTargets[name]);
      captures[name] = await before(runDeadline, timeout => target.screenshot({ animations: "disabled", timeout }));
    }

    await before(runDeadline, async () => {
      enter("wait-for-studio");
      await waitForStudio(page, runDeadline);

      enter("measure-baseline");
      await measureBaseline(page, traffic[0].wasmResponses, gate);

      enter("capture-baseline");
      await capture("full-page.png");
      await capture("preview-canvas.png");
      const speedUploads = await runInitialSpeedScenario(page, enter, gate, capture);

      enter("preview-framing");
      await measurePreviewFraming(page, gate);
      await runEditorScenarios(page, enter, gate, capture);
      await runSurfaceScenarios(page, enter, gate, capture);
      await runBloomScenarios(page, enter, gate, capture);
      await runPreviewControlsScenarios(page, enter, gate, capture, speedUploads);
      await runSwingScenario(page, enter, gate, capture);

      enter("stepping-start");
      const stepping = await newPage();
      await before(runDeadline, timeout => stepping.goto(http.url.href, { waitUntil: "load", timeout }));
      await waitForStudio(stepping, runDeadline);
      const captureStepping = name => capture(name, stepping);
      await runSteppingScenarios(stepping, enter, gate, captureStepping);
      await runSectionDragScenarios(stepping, enter, gate, captureStepping);

      enter("sharing-start");
      const sharing = await newPage();
      await before(runDeadline, timeout => sharing.goto(http.url.href, { waitUntil: "load", timeout }));
      await waitForStudio(sharing, runDeadline);
      await runPreviewExportScenarios(sharing, enter, gate, bytes => { captures[previewExportArtifact] = bytes; });
      await runSharingScenarios(sharing, enter, gate, name => capture(name, sharing));

      enter("edit-context-surrogates");
      // CodeMirror activates the browser EditContext on the Android Chromium profile.
      const android = await newPage({
        isMobile: true,
        userAgent: `Mozilla/5.0 (Linux; Android 13; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${browser.version()} Mobile Safari/537.36`,
      });
      await before(runDeadline, timeout => android.goto(http.url.href, { waitUntil: "load", timeout }));
      await waitForStudio(android, runDeadline);
      await runEditContextScenario(android, gate, name => capture(name, android));
      await runMobileDrawerScenario(android, enter, gate, name => capture(name, android));
      await runMobileSharingScenario(android, enter, gate, name => capture(name, android));

      enter("check-webgl2-errors");
      const gl = (await readBrowserProbe(page))?.gl;
      const steppingGl = (await readBrowserProbe(stepping))?.gl;
      const sharingGl = (await readBrowserProbe(sharing))?.gl;
      const androidGl = (await readBrowserProbe(android))?.gl;
      measureWebGlStatus(gl, gate);
      gate("webgl2-errors", {
        lastError: gl?.error ?? null, observedErrors: gl?.errors ?? null,
        stepping: { lastError: steppingGl?.error ?? null, observedErrors: steppingGl?.errors ?? null },
        sharing: { lastError: sharingGl?.error ?? null, observedErrors: sharingGl?.errors ?? null },
        android: { lastError: androidGl?.error ?? null, observedErrors: androidGl?.errors ?? null },
      }, [gl, steppingGl, sharingGl, androidGl].every(context => context?.error === 0 && context.errors.length === 0));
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

  if (traffic.length > 0) {
    const pageErrors = traffic.flatMap(context => context.pageErrors);
    const consoleErrors = traffic.flatMap(context => context.consoleErrors);
    const external = traffic.flatMap(context => [...context.external]);
    const failed = traffic.flatMap(context => context.failed);
    gate("page-errors", pageErrors, pageErrors.length === 0);
    gate("console-errors", consoleErrors, consoleErrors.length === 0);
    gate("external-network", external, external.length === 0);
    gate("failed-network", failed, failed.length === 0);
  }
  enter("check-screenshots");
  try {
    const dimensions = Object.fromEntries(requiredImages.map(name =>
      [name, captures[name] ? pngDimensions(captures[name]) : null]));
    gate("screenshots", dimensions, Object.entries(dimensions).every(([name, size]) => size &&
      (screenshotTargets[name] === null ? size.width === viewport.width && size.height === viewport.height :
        size.width > 0 && size.height > 0)));
  } catch (error) {
    gate("screenshots", failure(error), false);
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
