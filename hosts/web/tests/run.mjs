import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile, mkdir, rename, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { delimiter, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { installProbe, measureScreenshot } from "./probe.mjs";
import { measureOptics, measurePcOptics } from "./surface-reference.mjs";

const prefix = "/preview/scriptsaber/";
const site = new URL("../../../target/web/dist/", import.meta.url);
const runId = randomUUID();
const output = new URL(`../../../target/web/runs/${runId}/`, import.meta.url);
const result = { runId, outcome: "failed", tests: {}, screenshots: [], errors: [], status: null };
let stage = "startup";
const fixtureName = "日本語の剣.scriptsaber";
const fixture = [
  '\uFEFFmeta { "title": "日本語の剣" }',
  'blade {',
  '    let body = box(68mm, 46mm, 700mm).move(z = 350mm).color(#804020)',
  '        .onFrame { self.color(mix(#804020, #C08040, (saber.speed / (9m / 1s)).clamp(0, 1))) }',
  '}',
  'grip { let handle = box(52mm, 46mm, 140mm).move(z = -70mm).color(#402010) }',
  'trail {',
  '    let ribbon = plane(bottom = 0mm, top = 700mm, duration = 260ms, color = #20FF20, opacity = 0.8, blend = alpha)',
  '    let tip = line(z = 690mm, width = 34mm, duration = 260ms, color = #2040FF, opacity = 0.8, blend = additive)',
  '}',
  '',
].join("\r\n");

const types = { html: "text/html", css: "text/css", js: "text/javascript", wasm: "application/wasm" };
const server = createServer(async (req, res) => {
  const path = new URL(req.url, "http://127.0.0.1").pathname;
  const relative = path === prefix ? "index.html" : path.slice(prefix.length);
  if (!path.startsWith(prefix) || !/^(?:src\/)?[a-zA-Z0-9._-]+$/.test(relative)) {
    res.writeHead(404).end();
    return;
  }
  try {
    const bytes = await readFile(new URL(relative, site));
    res.writeHead(200, { "Content-Type": types[relative.split(".").at(-1)] ?? "application/octet-stream" }).end(bytes);
  } catch {
    res.writeHead(404).end();
  }
});

const check = (name, observed, pass) => {
  result.tests[name] = { passed: Boolean(pass), observed };
  assert.ok(pass, `Gate failed: ${name}\n${JSON.stringify(observed, null, 2)}`);
};

let browser, page;
try {
  await mkdir(output, { recursive: true });
  const wasm = await readFile(new URL("scriptsaber.wasm", site));
  const paths = [resolve(fileURLToPath(site), "../../.."), homedir(), process.env.CARGO_HOME].filter(Boolean);
  const module = new WebAssembly.Module(wasm);
  check("standalone-wasm", { bytes: wasm.length, imports: WebAssembly.Module.imports(module).length },
    WebAssembly.Module.imports(module).length === 0
    && paths.every(path => path.length < 2 || !wasm.includes(Buffer.from(path + "/"))));

  await new Promise((resolve, reject) => server.once("error", reject).listen(0, "127.0.0.1", resolve));
  const origin = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
  const context = await browser.newContext({ viewport: { width: 1280, height: 820 },
    deviceScaleFactor: 1.25, acceptDownloads: true });
  await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin });
  page = await context.newPage();
  await page.addInitScript(installProbe);
  page.on("pageerror", error => result.errors.push(error.message));
  page.on("console", msg => { if (msg.type() === "error") result.errors.push(msg.text()); });
  page.on("response", response => {
    if (!response.ok()) result.errors.push(`HTTP ${response.status()} ${response.url()}`);
  });
  await page.goto(origin + prefix);
  const state = () => page.evaluate(() => scriptSaberTest.read());
  const wait = (test, arg) => page.waitForFunction(test, arg, { timeout: 6000 });
  const selectAll = () => page.keyboard.press("Control+a");
  const studio = () => page.mouse.click(652, 781);
  const viewerSave = () => page.mouse.click(1140, 781);
  const viewerTabs = { sabers: 89, adjustments: 262, events: 435 };
  const viewerTab = async name => {
    await page.mouse.click(viewerTabs[name], 84);
    await wait(name => scriptSaberTest.read().viewer.page === name, name);
  };
  const saveStudio = () => page.mouse.click(1215, 27);
  const ready = () => wait(() => scriptSaberTest.calls.preview_material > 0);
  const screenshot = async name => {
    const png = await page.locator("canvas").screenshot({ path: fileURLToPath(new URL(name, output)) });
    result.screenshots.push(name);
    return png;
  };
  const drop = (name, bytes) => page.evaluate(({ name, bytes }) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([Uint8Array.from(bytes)], name));
    document.querySelector("canvas").dispatchEvent(new DragEvent("dragover", { dataTransfer: transfer, bubbles: true, cancelable: true }));
    document.querySelector("canvas").dispatchEvent(new DragEvent("drop", { dataTransfer: transfer, bubbles: true, cancelable: true }));
  }, { name, bytes: [...bytes] });

  stage = "viewer";
  await ready();
  const initial = await state();
  const initialPng = await screenshot("viewer.png");
  const initialPixels = await measureScreenshot(page, initialPng, initial.clip);
  const glyphs = await measureScreenshot(page, initialPng, [16, 12, 241, 46]);
  const backing = await page.locator("canvas").evaluate(c => [c.width, c.height]);
  check("viewer-sdf-webgl2-dpi", { initialPixels, glyphs, backing, atlas: initial.bufferSizes, catalog: initial.catalog.length },
    initial.catalog.length === 6 && initial.viewer.studio === null && initialPixels.painted > 500
    && glyphs.white > 15 && initial.bufferSizes.includes(1024 * 1024)
    && backing[0] === 1600 && backing[1] === 1025);

  stage = "file-picker";
  // Keep interception active while the canceled picker is reopened.
  let pickerCount = 0;
  const countPicker = () => { pickerCount++; };
  page.on("filechooser", countPicker);
  const openPicker = async () => {
    const chooser = page.waitForEvent("filechooser", { timeout: 5000 });
    await page.mouse.click(1120, 26);
    return chooser;
  };
  await openPicker();
  await page.locator('input[type="file"]').dispatchEvent("cancel");
  await wait(() => scriptSaberTest.read().viewer.status === "Canceled");
  const upload = await openPicker();
  await upload.setFiles({ name: fixtureName, mimeType: "application/octet-stream", buffer: Buffer.from(fixture) });
  page.off("filechooser", countPicker);
  await wait(name => {
    const state = scriptSaberTest.read().viewer;
    return state.settings.parts[0] === name && state.partContentIds[0];
  }, fixtureName);
  const fixed = await state();
  const fixedPng = await screenshot("viewer-fixed.png");
  const fixedPixels = await measureScreenshot(page, fixedPng, fixed.clip);
  check("picker-cancel-file-and-material-color", { ...fixedPixels, pickerCount },
    pickerCount === 2 && fixedPixels.fixed > 500);

  stage = "viewer-motion";
  const [left, top, right, bottom] = fixed.clip;
  const x = fraction => left + fraction * (right - left);
  const centerY = (top + bottom) / 2;
  const rotate = async (from, to) => {
    await page.mouse.move(x(from), centerY);
    await page.mouse.down();
    await page.mouse.move(x(to), centerY, { steps: 5 });
    await page.mouse.up();
  };
  assert.equal(fixed.viewer.settings.scale, undefined);
  assert.equal(fixed.viewer.settings.visible, undefined);
  assert.ok(fixed.framing[0] < 0);
  assert.deepEqual(fixed.framing.slice(1, 6), [0, 0, 0, 0, 1]);
  const awaitMesh = before => wait(count => scriptSaberTest.calls.preview_mesh > count,
    before.calls.preview_mesh);
  await rotate(0.25, 0.5);
  await awaitMesh(fixed);
  const rotated = await state();
  const turned = await measureScreenshot(page, await screenshot("viewer-rotated.png"), fixed.clip, fixedPng);
  check("viewer-drag-rotates-with-fixed-framing", turned, turned.changed > 100
    && rotated.framing.every((value, index) => value === fixed.framing[index]));
  await rotate(0.5, 0.25);
  await awaitMesh(rotated);
  await viewerTab("adjustments");
  const viewerTempo = async (x, bpm) => {
    await page.mouse.click(x, 126);
    await wait(bpm => (scriptSaberTest.read().viewer.swingPlayback?.bpm ?? null) === bpm, bpm);
  };
  assert.equal(fixed.viewer.swingPlayback, null);
  assert.equal(fixed.speed, 0);
  assert.equal(fixed.scene[4], 0);
  for (const bpm of [15, 30, 60, 120]) await viewerTempo(235, bpm);
  await wait(() => {
    const { speed, draws } = scriptSaberTest.read();
    return speed > 2 && draws.alpha > 0 && draws.additive > 0;
  });
  const motion = await screenshot("viewer-motion.png");
  const motionPixels = await measureScreenshot(page, motion, fixed.clip, fixedPng);
  const drawn = await state();
  check("viewer-frame-paint-and-mixed-trails", { pixels: motionPixels, draws: drawn.draws,
    trailCalls: drawn.calls.preview_trail, speed: drawn.speed },
    motionPixels.changed > 700 && motionPixels.green > 40 && motionPixels.blue > 10
    && motionPixels.warm > 100 && drawn.calls.preview_trail > 0
    && !drawn.calls.trail_geometry && !drawn.calls.evaluate_frame
    && !drawn.draws.invalid);
  for (const bpm of [60, 30, 15, null]) await viewerTempo(90, bpm);
  const stopped = await state();
  check("viewer-slows-to-a-stop", { playback: stopped.viewer.swingPlayback, speed: stopped.speed,
    trails: stopped.scene[4] }, stopped.viewer.swingPlayback === null && stopped.speed === 0 && stopped.scene[4] === 0);

  stage = "viewer-save";
  await viewerTab("events");
  await page.mouse.click(92, 130);
  await wait(() => scriptSaberTest.read().viewer.settings.events[0] === false);
  await viewerSave();
  await wait(() => scriptSaberTest.read().viewer.status === "Settings saved");
  await page.mouse.click(92, 130);
  await wait(() => scriptSaberTest.read().viewer.settings.events[0] === true);
  await viewerSave();
  await wait(() => scriptSaberTest.read().viewer.status === "Settings saved");
  await viewerTab("sabers");

  stage = "studio-input";
  await studio();
  await wait(() => scriptSaberTest.read().viewer.studio?.source);
  const original = await state();
  assert.equal(original.viewer.studio.source, fixture);
  assert.equal(original.viewer.studio.swingPlayback, null);
  await page.mouse.click(88, 154);
  await page.keyboard.press("Home");
  const cdp = await context.newCDPSession(page);
  await cdp.send("Input.imeSetComposition", { text: "// にほん", selectionStart: 6, selectionEnd: 6 });
  await wait(() => scriptSaberTest.text.some(event => event.kind === 6 && event.size > 0));
  check("ime-preedit-is-not-committed", (await state()).text, (await state()).viewer.studio.source === fixture);
  await cdp.send("Input.insertText", { text: "// 日本語\n" });
  await wait(() => scriptSaberTest.read().viewer.studio.source.includes("// 日本語\n"));
  const ime = (await state()).viewer.studio.source;
  check("ime-commit-once", { characters: ime.length, commits: ime.match(/\/\/ 日本語/g)?.length },
    ime.startsWith("\uFEFF// 日本語\n") && (ime.match(/\/\/ 日本語/g)?.length === 1));

  const cliptext = "// clipboard 世界\n// 🟦\n";
  await page.evaluate(value => navigator.clipboard.writeText(value), cliptext);
  await page.keyboard.press("Control+v");
  await wait(value => scriptSaberTest.read().viewer.studio.source.includes(value), cliptext);
  const edited = (await state()).viewer.studio.source;
  await page.keyboard.press("Control+z");
  await wait(value => scriptSaberTest.read().viewer.studio.source === value, ime);
  await page.keyboard.press("Control+Shift+z");
  await wait(value => scriptSaberTest.read().viewer.studio.source === value, edited);
  await selectAll();
  await page.keyboard.press("Control+c");
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  check("multiline-paste-copy-undo-redo", { chars: copied.length, hasSupplementary: copied.includes("🟦") },
    copied.replaceAll("\r\n", "\n") === edited.replace(/^\uFEFF/, "").replaceAll("\r\n", "\n"));
  await page.keyboard.press("Control+x");
  await wait(() => scriptSaberTest.read().viewer.studio.source === "\uFEFF");
  await page.keyboard.press("Control+z");
  await wait(value => scriptSaberTest.read().viewer.studio.source === value, edited);
  // Caret and selection are owned by the shared editor.
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Home");
  await page.keyboard.press("Shift+End");
  const selection = await state();
  await page.mouse.move(230, 370);
  await page.mouse.wheel(0, 430);
  await screenshot("studio-edit.png");
  check("navigation-and-scroll", { inputs: selection.calls.push_input, diagnostics: selection.viewer.studio.diagnostics },
    selection.calls.push_input > original.calls.push_input + 10 && selection.viewer.studio.diagnostics === 0);

  stage = "studio-preview";
  const rest = await screenshot("studio-rest.png");
  const restingTime = (await state()).viewer.studio.previewTime;
  const studioTempo = async (x, bpm) => {
    await page.mouse.click(x, 584);
    await wait(bpm => (scriptSaberTest.read().viewer.studio.swingPlayback?.bpm ?? null) === bpm, bpm);
  };
  for (const bpm of [15, 30, 60, 120]) await studioTempo(1120, bpm);
  await wait(restingTime => {
    const { viewer, calls } = scriptSaberTest.read();
    return viewer.studio.previewTime - restingTime > 0.1
      && viewer.studio.previewTrails > 0 && calls.preview_trail > 0;
  }, restingTime);
  const swingPng = await screenshot("studio-swing.png");
  const swing = await state();
  const swingPixels = await measureScreenshot(page, swingPng, swing.clip, rest);
  check("studio-preview-material-trail-and-redraw", { scene: swing.scene, pixels: swingPixels,
    previewTime: swing.viewer.studio.previewTime, calls: {
      mesh: swing.calls.preview_mesh, material: swing.calls.preview_material, trail: swing.calls.preview_trail,
    } }, swing.scene[0] >= 2 && swing.scene[4] > 0 && swingPixels.changed > 700
      && swingPixels.green > 50 && swingPixels.blue > 15 && swing.calls.preview_trail > 0);
  for (const bpm of [60, 30, 15, null]) await studioTempo(800, bpm);
  const stoppedClock = await page.evaluate(async () => {
    const before = scriptSaberTest.read().viewer.studio.previewTime;
    // Simulate a long render frame while the swing is stopped.
    const deadline = performance.now() + 350;
    while (performance.now() < deadline) {}
    await new Promise(resolve => requestAnimationFrame(resolve));
    const after = scriptSaberTest.read().viewer.studio;
    return { playback: after.swingPlayback, elapsed: after.previewTime - before, trails: after.previewTrails };
  });
  check("studio-clock-runs-through-a-long-stopped-frame", stoppedClock,
    stoppedClock.playback === null && stoppedClock.elapsed >= 0.35 && stoppedClock.trails === 0);
  // Switching to the XY section replaces the GPU preview with an ABI UI-mesh panel.
  await page.mouse.click(1044, 105);
  await wait(() => scriptSaberTest.read().viewer.studio.displayMode === "section");
  const section = await state();
  await screenshot("studio-section.png");
  check("studio-section-mask", { visible: Boolean(section.scene[1]), mode: section.viewer.studio.displayMode },
    !section.scene[1] && section.viewer.studio.displayMode === "section");

  stage = "save-and-reload";
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (...args) {
      IDBObjectStore.prototype.put = put;
      throw new DOMException("Storage blocked during this test", "QuotaExceededError");
    };
  });
  await saveStudio();
  await wait(() => scriptSaberTest.read().viewer.studio?.status.includes("Storage blocked"));
  const kept = await state();
  const downloaded = page.waitForEvent("download", { timeout: 6000 });
  await saveStudio();
  const file = await downloaded;
  const exported = await readFile(await file.path());
  await file.saveAs(fileURLToPath(new URL("downloaded.scriptsaber", output)));
  await wait(() => scriptSaberTest.read().viewer.studio === null);
  check("save-failure-retry-and-download-bytes", { name: file.suggestedFilename(), bytes: exported.length,
    bom: exported.subarray(0, 3).toString("hex"), failure: kept.viewer.studio.status },
    kept.viewer.studio.source === edited && file.suggestedFilename() === fixtureName
    && exported.equals(Buffer.from(edited)));
  await page.reload();
  await ready();
  await wait(name => {
    const { settings, partContentIds } = scriptSaberTest.read().viewer;
    return settings.parts[0] === name && Boolean(partContentIds[0]);
  }, fixtureName);
  await studio();
  await wait(value => scriptSaberTest.read().viewer.studio?.source === value, edited);

  stage = "studio-wrapped-completion";
  const replaceStudioSource = async source => {
    await page.evaluate(value => navigator.clipboard.writeText(value), source);
    await selectAll();
    await page.keyboard.press("Control+v");
    await wait(value => scriptSaberTest.read().viewer.studio.source === `\uFEFF${value}`, source);
  };
  const segments = Array.from({ length: 7 }, (_, index) => `.lineTo(${index + 1}mm, ${index + 1}mm)`).join("");
  const call = `    let shape = path2(0mm, 0mm)${segments}.`;
  const suffix = "czzz\n}\ngrip {} trail {}";
  const incomplete = `// 日本語\nblade {\n${call}${suffix}`;
  await replaceStudioSource(incomplete);
  for (const _ of suffix) await page.keyboard.press("ArrowLeft");
  await wait(() => scriptSaberTest.read().viewer.studio.candidates === 3);
  await page.keyboard.press("Home");
  const wrappedCaret = (await state()).viewer.studio.session.cursor;
  check("home-stays-on-the-wrapped-row", wrappedCaret, wrappedCaret.line === 3 && wrappedCaret.column > 1);
  for (let column = wrappedCaret.column; column <= call.length; column++) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Escape");
  await wait(() => scriptSaberTest.read().viewer.studio.candidates === 0);
  await page.keyboard.press("Control+Space");
  await page.keyboard.press("Enter");
  await wait(() => scriptSaberTest.read().viewer.studio.source.includes(".close\n"));
  const completed = (await state()).viewer.studio.source;
  check("automatic-completion-replaces-the-whole-token", completed,
    completed === `\uFEFF${incomplete.replace("czzz", "close")}`);

  stage = "studio-step-follow";
  const gap = "    // 断面の前\n".repeat(20);
  const stepped = `blade {\n${gap}    let shape = path2(\n        0mm, 0mm\n    ).lineTo(10mm, 0mm).lineTo(0mm, 10mm).close()\n    let body = shape.extrude(700mm).move(z = 30mm)\n    delete body\n    let visible = box(1mm, 1mm, 10mm)\n}\ngrip {} trail {}\n`;
  await replaceStudioSource(stepped);
  await page.mouse.click(759, 171); // First
  await wait(() => scriptSaberTest.read().viewer.studio.stop === 0);
  await page.mouse.click(1045, 171); // Next
  await wait(() => scriptSaberTest.read().viewer.studio.displayMode === "section");
  const sectionStep = (await state()).viewer.studio;
  await page.mouse.click(90, 556); // Center of the revealed row, above the shortcut strip.
  const followed = (await state()).viewer.studio.session.cursor;
  await page.mouse.click(1188, 171); // Last
  await wait(() => {
    const studio = scriptSaberTest.read().viewer.studio;
    return studio.stop === studio.steps && studio.displayMode === "preview";
  });
  const finalStep = (await state()).viewer.studio;
  check("steps-switch-preview-and-reveal-the-operation", { followed, first: sectionStep.stop, last: finalStep.stop },
    sectionStep.stop === 1 && sectionStep.sectionPoints === 1 && followed.line === 22
    && finalStep.stop === 8 && finalStep.session.cursor.line === followed.line);
  await page.mouse.click(1014, 26);

  stage = "drop-composition";
  const colored = Buffer.from(fixture.replaceAll("#804020", "#208030").replace("日本語の剣", "別の剣"));
  await drop("別の剣.scriptsaber", colored);
  await wait(() => scriptSaberTest.read().viewer.settings.parts[0] === "別の剣.scriptsaber");
  await page.mouse.click(198, 126); // Select blade only.
  await page.mouse.click(104, 239); // First built-in script.
  await wait(() => scriptSaberTest.read().viewer.settings.parts[0] === "builtin/compact-prism-core");
  const composed = await state();
  await screenshot("viewer-composed.png");
  check("drop-composed-parts-and-metadata", { parts: composed.viewer.settings.parts, titles: composed.catalog.map(e => e.title) },
    composed.viewer.settings.parts.slice(1).every(id => id === "別の剣.scriptsaber")
    && composed.catalog.some(entry => entry.id === fixtureName && entry.title === "日本語の剣"));
  await drop("oversize.scriptsaber", Buffer.alloc(65_537));
  await page.locator('[role="status"]').filter({ hasText: "64 KiB" }).waitFor({ state: "visible" });
  check("oversize-drop-leaves-catalog-intact", (await state()).catalog.length, (await state()).catalog.length === 8);

  stage = "surface-textures-and-halo";
  const surface = material => `let finish = material().color(#808080)${material}
blade {
  let body = box(135mm, 110mm, 700mm).move(z = 350mm).material(finish)
}
grip {}
trail {}
`;
  const textureScreenshot = async (name, material) => {
    await drop(`${name}.scriptsaber`, Buffer.from(surface(material)));
    await wait(id => {
      const { settings, partContentIds } = scriptSaberTest.read().viewer;
      return settings.parts[0] === id && Boolean(partContentIds[0]);
    }, `${name}.scriptsaber`);
    return screenshot(`${name}.png`);
  };
  const bands = ".texture(texture.stripes(along = v, repeat = 8, colors = (#FFFFFF, #303030)))";
  const lit = ".roughness(0.42)";
  const noise = lit + ".texture(texture.noise(scale = 15mm, seed = 7).range(0.3, 1.0))";
  const normals = noise + ".normalMap(texture.noise(scale = 9mm, seed = 4294967295).toNormal(height = 3mm))";
  const plain = await textureScreenshot("surface-plain", "");
  const strip = await textureScreenshot("surface-stripes", bands);
  const smooth = await textureScreenshot("surface-lighting", lit);
  const grain = await textureScreenshot("surface-noise", noise);
  const bumped = await textureScreenshot("surface-normals", normals);
  const glow = await textureScreenshot("surface-bloom", normals + ".bloom(1.0)");
  const textureClip = (await state()).clip;
  const stripes = await measureScreenshot(page, strip, textureClip, plain);
  const noisePixels = await measureScreenshot(page, grain, textureClip, smooth);
  const normalPixels = await measureScreenshot(page, bumped, textureClip, grain);
  const bloomPixels = await measureScreenshot(page, glow, textureClip, bumped);
  check("surface-stripes-noise-and-bloom-halo", { stripes, noisePixels, normalPixels, bloomPixels },
    stripes.changed > 1000 && noisePixels.changed > 1000 && normalPixels.changed > 1000
    && bloomPixels.brighter > 500 && bloomPixels.halo > 100);

  stage = "view-resize";
  await page.setViewportSize({ width: 390, height: 844 });
  await wait(() => scriptSaberTest.read().clip[2] < 390);
  const portrait = await state();
  await screenshot("viewer-portrait.png");
  check("portrait-redraw-after-viewport-change", { clip: portrait.clip },
    portrait.clip[0] === 20 && portrait.clip[2] === 370
    && (portrait.clip[2] - portrait.clip[0]) * (portrait.clip[3] - portrait.clip[1]) >= 400 * 200);

  stage = "surface-reference";
  const optics = await measureOptics(page);
  const pc = [];
  for (const filename of (process.env.SCRIPTSABER_PC_SURFACE_RESULTS ?? "").split(delimiter).filter(Boolean)) {
    pc.push(await measurePcOptics(page, JSON.parse(await readFile(filename, "utf8"))));
  }
  check("surface-brdf-and-bloom-linear-reference", { ...optics, pc }, optics.cases.length === 20
    && optics.maxError <= 0.003 && optics.cases.every(sample => sample.sceneAlpha === 1)
    && pc.every(comparison => comparison.passed));
  const glError = await page.locator("canvas").evaluate(canvas => canvas.getContext("webgl2").getError());
  check("no-browser-or-webgl-errors", { glError, errors: result.errors }, glError === 0 && !result.errors.length);
  result.outcome = "passed";
} catch (error) {
  result.error = error.stack;
  result.stage = stage;
  if (page) {
    result.status = await page.locator('[role="status"]').textContent().catch(() => null);
    result.failureState = await page.evaluate(() => scriptSaberTest.read()).catch(() => null);
    await page.screenshot({ path: fileURLToPath(new URL("failure.png", output)) }).catch(() => {});
    result.screenshots.push("failure.png");
  }
  process.exitCode = 1;
} finally {
  await browser?.close();
  server.close();
  await writeFile(new URL("result.tmp", output), JSON.stringify(result, null, 2));
  await rename(new URL("result.tmp", output), new URL("result.json", output));
  console.log(`${result.outcome} ${fileURLToPath(new URL("result.json", output))}`);
  if (result.error) console.error(result.error);
}
