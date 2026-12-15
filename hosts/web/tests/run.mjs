import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile, mkdir, rename, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { delimiter, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import * as abi from "../src/abi.generated.js";
import { checkStartupEscape, installProbe, measureScreenshot, measureSphereSrgb } from "./probe.mjs";
import { checkImports, checkStudio, fixtureName } from "./studio.mjs";
import { checkCatalogLimits, checkSaveConflicts } from "./save.mjs";
import { checkDownloads, checkStaticDownloads, checkHistory } from "./downloads.mjs";
import { measureOptics, measurePcOptics, checkTrails } from "./surface-reference.mjs";
import { spheres, sphereView } from "./desktop-surfaces.mjs";

const prefix = "/preview/scriptsaber/";
const site = new URL("../../../target/web/dist/", import.meta.url);
const runId = randomUUID();
const output = new URL(`../../../target/web/runs/${runId}/`, import.meta.url);
const result = { runId, outcome: "failed", tests: {}, screenshots: [], errors: [], status: null };
let stage = "startup";
const types = { html: "text/html", css: "text/css", js: "text/javascript", json: "application/json", wasm: "application/wasm" };
const server = createServer(async (req, res) => {
  const path = new URL(req.url, "http://127.0.0.1").pathname;
  // Chrome requests the origin icon even on sites hosted under a subdirectory.
  if (path === "/favicon.ico") {
    res.writeHead(204).end();
    return;
  }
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

let browser, page, guidePage;
try {
  await mkdir(output, { recursive: true });
  const wasm = await readFile(new URL("scriptsaber.wasm", site));
  const paths = [resolve(fileURLToPath(site), "../../.."), homedir(), process.env.CARGO_HOME].filter(Boolean);
  const module = new WebAssembly.Module(wasm);
  check("standalone-wasm", { bytes: wasm.length, imports: WebAssembly.Module.imports(module).length },
    WebAssembly.Module.imports(module).length === 0
    && paths.every(path => path.length < 2 || !wasm.includes(Buffer.from(path + "/"))));
  const exports = new WebAssembly.Instance(module).exports;
  const functions = Object.keys(exports).filter(name => typeof exports[name] === "function");
  const unexpected = functions.filter(name => !Object.hasOwn(abi.FUNCTIONS, name));
  const mismatched = Object.keys(abi.FUNCTIONS).filter(name => exports[name]?.length !== abi.FUNCTIONS[name].length);
  check("wasm-abi", { functions: functions.length, unexpected, mismatched }, !unexpected.length && !mismatched.length);

  await new Promise((resolve, reject) => server.once("error", reject).listen(0, "127.0.0.1", resolve));
  const origin = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 },
    deviceScaleFactor: 1.25, acceptDownloads: true, locale: "ja-JP" });
  await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin });
  page = await context.newPage();
  await page.addInitScript(installProbe, { ...abi });
  page.on("pageerror", error => result.errors.push(error.message));
  page.on("console", msg => { if (msg.type() === "error") result.errors.push(msg.text()); });
  page.on("response", response => {
    if (!response.ok()) result.errors.push(`HTTP ${response.status()} ${response.url()}`);
  });
  const downloads = [];
  page.on("download", file => downloads.push(file.suggestedFilename()));

  const state = () => page.evaluate(() => scriptSaberTest.read());
  const wait = (test, arg) => page.waitForFunction(test, arg, { timeout: 6000 });
  const ready = () => wait(() => scriptSaberTest.calls.preview_material > 0);
  const fullscreen = page.locator('[data-action="fullscreen"]');
  const canvas = page.locator("canvas");
  const waitForFullscreen = async () => {
    await wait(({ width, height }) => {
      const canvas = document.querySelector("canvas");
      const box = canvas.getBoundingClientRect();
      return box.x === 0 && box.y === 0 && box.width === width && box.height === height
        && canvas.width === width * devicePixelRatio && canvas.height === height * devicePixelRatio;
    }, page.viewportSize());
    return canvas.boundingBox();
  };
  const reload = async () => {
    await page.reload();
    await ready();
    await fullscreen.click();
    await waitForFullscreen();
  };
  const screenshot = async (name, fullPage = false) => {
    // A release can update the runtime state before the next WebGL frame.
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    const path = fileURLToPath(new URL(name, output));
    const png = fullPage ? await page.screenshot({ path, fullPage }) : await canvas.screenshot({ path });
    result.screenshots.push(name);
    return png;
  };

  const targets = JSON.parse(await readFile(new URL("../../../tools/TestHarness/fixtures/workspace-targets.json", import.meta.url)));
  const pages = ["sabers", "adjustments", "events", "source", "ai"];
  const previewWidth = () => (page.viewportSize().width - 36) * 0.48;
  const workArea = () => {
    const { width } = page.viewportSize();
    // Workspace padding and gap, then panel (10 px) and folder body (6 px) padding.
    const left = 40 + previewWidth();
    return { left, right: width - 28 };
  };
  const cell = (weights, index, left, width) => {
    const unit = (width - 4 * (weights.length - 1)) / weights.reduce((a, b) => a + b);
    return left + weights.slice(0, index).reduce((sum, weight) => sum + weight * unit + 4, 0)
      + weights[index] * unit / 2;
  };
  const tab = async name => {
    const { left, right } = workArea();
    await page.mouse.click(left - 2 + targets.tabs[name] * (right - left + 4), 36);
    await wait(name => scriptSaberTest.read().viewer.page === name, name);
  };
  const fileMenu = () => page.mouse.click(64, 30);
  const language = async lang => {
    const isFullscreen = await page.evaluate(() => document.querySelector(".studio-frame").classList.contains("is-fullscreen"));
    if (isFullscreen) {
      await fullscreen.click();
      await wait(() => !document.querySelector(".studio-frame").classList.contains("is-fullscreen"));
    }
    const current = await page.evaluate(() => document.documentElement.lang);
    if (current !== lang) {
      await page.locator('[data-action="language"]').click();
      await wait(lang => document.documentElement.lang === lang
        && scriptSaberTest.read().viewer.settings.language === lang, lang);
      await waitForStorage("", value => value && JSON.parse(value).language === lang);
      await wait(() => scriptSaberTest.read().viewer.status === "Settings saved"
        || scriptSaberTest.read().viewer.status === "設定を保存しました");
    }
    if (isFullscreen) {
      await fullscreen.click();
      await waitForFullscreen();
    }
  };
  const drop = (name, bytes, target = page) => target.evaluate(({ name, bytes }) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([Uint8Array.from(bytes)], name));
    document.querySelector("canvas").dispatchEvent(new DragEvent("drop", {
      dataTransfer: transfer, bubbles: true, cancelable: true,
    }));
  }, { name, bytes: [...bytes] });
  const selected = name => wait(name => {
    const { viewer } = scriptSaberTest.read();
    return viewer.settings.selected === name && viewer.contentId;
  }, name);

  // Read committed data independently of the in-memory viewer.
  const stored = (key, seed) => page.evaluate(({ key, seed, prefix }) => new Promise((resolve, reject) => {
    const request = indexedDB.open(`ScriptSaber ${prefix}`, 1);
    request.onerror = () => reject(request.error);
    request.onsuccess = () => {
      const db = request.result;
      const tx = db.transaction("files", seed ? "readwrite" : "readonly");
      const store = tx.objectStore("files");
      let row;
      try {
        row = seed ? store.put(new TextEncoder().encode(JSON.stringify(seed)), key) : store.get(key);
      } catch (error) {
        db.close();
        reject(error);
        return;
      }
      tx.oncomplete = () => {
        db.close();
        resolve(seed ? null : row.result === undefined ? null : new TextDecoder("utf-8", { ignoreBOM: true }).decode(row.result));
      };
      tx.onabort = () => { db.close(); reject(tx.error); };
    };
  }), { key, seed, prefix });

  const waitForStorage = async (key, condition) => {
    for (let attempt = 0; attempt < 60; attempt++) {
      if (condition(await stored(key))) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    throw new Error(`Unexpected browser storage for ${key}`);
  };

  stage = "distribution-landing-frame";
  await checkStartupEscape(page, origin + prefix, check);
  await ready();
  const framed = await canvas.boundingBox();
  const headerVisible = await page.getByRole("heading", { name: "ScriptSaber", exact: true }).isVisible();
  const links = page.locator(".site-header a.download-link");
  const downloadsVisible = await links.count() === 2
    && await links.nth(0).isVisible() && await links.nth(1).isVisible();
  const releaseLinks = await links.evaluateAll(links => links.map(link => [link.getAttribute("href"), link.href]));
  const inlineModLinks = await page.locator("#inline-mod-downloads a.download-link").evaluateAll(
    items => items.map(link => ({ href: link.href, hasDownload: link.hasAttribute("download") })),
  );
  const inlineDesktopLinks = await page.locator("#inline-desktop-downloads a.download-link").evaluateAll(
    items => items.map(link => ({ href: link.href, hasDownload: link.hasAttribute("download") })),
  );
  const landingState = () => page.evaluate(() => ({
    language: document.documentElement.lang,
    studioLanguage: scriptSaberTest.read().viewer.settings.language,
    timeOrigin: performance.timeOrigin,
    wasmLoads: performance.getEntriesByType("resource").filter(entry => entry.name.endsWith("/scriptsaber.wasm")).length,
  }));
  await checkDownloads(page, check, "inline", "ja");
  const japanese = await landingState();
  const japaneseChrome = await page.getByRole("heading", { name: "ダウンロードと導入", exact: true }).isVisible()
    && await page.locator(".site-header").getByRole("link", { name: "導入・使い方", exact: true }).isVisible()
    && await page.getByRole("button", { name: "全画面", exact: true }).isVisible();
  await screenshot("landing-page-ja.png", true);
  await page.getByRole("button", { name: "英語に切り替え", exact: true }).click();
  await wait(() => scriptSaberTest.read().viewer.settings.language === "en");
  await checkDownloads(page, check, "inline", "en");
  const english = await landingState();
  const englishChrome = await page.getByRole("heading", { name: "Download & Setup", exact: true }).isVisible()
    && await page.locator(".site-header").getByRole("link", { name: "Install & Guide", exact: true }).isVisible()
    && await page.getByRole("link", { name: "PC Mod (1.40.8)", exact: true }).isVisible()
    && await page.getByRole("button", { name: "Fullscreen", exact: true }).isVisible();
  await screenshot("landing-page-en.png", true);

  await page.mouse.move(5, 100);
  await page.mouse.wheel(0, 160);
  await wait(() => window.scrollY > 0);
  await page.evaluate(() => window.scrollTo(0, 0));
  await fullscreen.click();
  const full1280 = await waitForFullscreen();
  const exitVisible = await page.getByRole("button", { name: "Exit fullscreen", exact: true }).isVisible();
  await page.setViewportSize({ width: 960, height: 600 });
  const full960 = await waitForFullscreen();
  await fullscreen.click();
  assert.ok(await page.getByRole("button", { name: "Fullscreen", exact: true }).isVisible());
  await fullscreen.click();
  await waitForFullscreen();
  const escapes = () => page.evaluate(() => scriptSaberTest.escapes);
  const beforeExit = await escapes();
  await page.keyboard.press("Escape");
  assert.equal(await escapes(), beforeExit);
  await page.setViewportSize({ width: 1280, height: 720 });
  const restoredFrame = await canvas.boundingBox();
  await page.keyboard.press("Escape");
  assert.equal(await escapes(), beforeExit + 1);
  const expectedModUrl = "https://github.com/lio784916-dev/ScriptSaber/releases/download/v0.2.0/ScriptSaber-0.2.0-BeatSaber-1.40.8-win-x64.zip";
  const expectedDesktopUrl = "https://github.com/lio784916-dev/ScriptSaber/releases/download/v0.2.0/ScriptSaber-0.2.0-Desktop-win-x64.zip";
  check("distribution-landing-frame", {
    headerVisible, downloadsVisible, releaseLinks, inlineModLinks, inlineDesktopLinks,
    japanese, english, japaneseChrome, englishChrome,
    framed, full1280, full960, exitVisible, restoredFrame,
  }, headerVisible && downloadsVisible
    && releaseLinks[0]?.[1] === expectedModUrl
    && releaseLinks[1]?.[0] === "./guide.html"
    && inlineModLinks[0]?.href === expectedModUrl && inlineModLinks[0]?.hasDownload
    && inlineDesktopLinks[0]?.href === expectedDesktopUrl && inlineDesktopLinks[0]?.hasDownload
    && japanese.language === "ja" && japanese.studioLanguage === "ja"
    && english.language === "en" && english.studioLanguage === "en" && japaneseChrome && englishChrome
    && english.timeOrigin === japanese.timeOrigin && english.wasmLoads === 1 && japanese.wasmLoads === 1
    && framed?.y >= 40 && framed.y < 160 && framed.width >= 960 && framed.height >= 500
    && framed.width < 1280 && framed.y + framed.height <= 720 && exitVisible
    && restoredFrame?.y === framed.y && restoredFrame.width === framed.width && restoredFrame.height === framed.height);

  stage = "layout";
  await fullscreen.click();
  await waitForFullscreen();
  const initial = await state();
  const builtinCount = initial.catalog.length;
  const defaultBuiltinId = initial.catalog[0]?.id;
  check("viewer-sdf-webgl2", { atlas: initial.bufferSizes, catalog: builtinCount, meshes: initial.scene.meshes },
    builtinCount >= 1 && initial.catalog.every(source => source.builtin)
    && initial.viewer.source === null && initial.scene.meshes >= 2
    && initial.bufferSizes.includes(1024 * 1024));
  for (const lang of ["en", "ja"]) {
    if (lang === "ja") await language(lang);
    for (const [width, height] of [[1280, 720], [960, 600]]) {
      await page.setViewportSize({ width, height });
      await waitForFullscreen();
      await wait(width => scriptSaberTest.read().clip[2] > width * 0.45
        && scriptSaberTest.read().clip[2] < width * 0.49, width);
      const label = `${width}x${height}-${lang}`;
      const clips = {};
      let baseline;
      for (const name of pages) {
        await tab(name);
        const shot = await screenshot(`${label}-${name}.png`);
        if (name === "sabers") baseline = shot;
        clips[name] = (await state()).clip;
      }
      await tab("sabers");
      await fileMenu();
      const menu = await screenshot(`${label}-file.png`);
      const menuPixels = await measureScreenshot(page, menu, [12, 53, 214, 176], baseline);
      await page.mouse.click(240, 28);
      const backing = await page.locator("canvas").evaluate(c => [c.width, c.height]);
      check(`layout-${label}`, { clips, backing, menuChanged: menuPixels.changed },
        Object.values(clips).every(([left, top, right, bottom]) =>
          left >= 0 && right < width / 2 && right - left > width * 0.4 && bottom - top > 240)
        && clips.source[1] > clips.sabers[1] && menuPixels.changed > 2000
        && backing[0] === width * 1.25 && backing[1] === height * 1.25);
    }
  }

  const { chatReply, captureChatPreview } = await checkStudio({
    page, context, output, result, downloads, builtinCount, defaultBuiltinId,
    check, wait, state, waitForFullscreen, reload, previewWidth, workArea, cell, tab,
    fileMenu, language, selected, stored, waitForStorage, setStage: value => { stage = value; },
  });

  stage = "viewer-motion";
  await tab("sabers");
  const still = await state();
  const stillPng = await screenshot("viewer-still.png");
  const [left, top, right, bottom] = still.clip;
  await page.mouse.move(left + (right - left) * 0.27, (top + bottom) / 2);
  await page.mouse.down();
  await page.mouse.move(left + (right - left) * 0.48, (top + bottom) / 2, { steps: 5 });
  await page.mouse.up();
  const turned = await measureScreenshot(page, await screenshot("viewer-rotated.png"), still.clip, stillPng);
  check("drag-rotates-with-fixed-framing", turned, turned.changed > 100
    && JSON.stringify((await state()).framing) === JSON.stringify(still.framing));
  const swingY = page.viewportSize().height - 36;
  const swingButton = name => page.mouse.click(22 + targets.swing[name] * (previewWidth() - 20), swingY);
  const x = (left + right) / 2;
  await page.mouse.move(x, top + (bottom - top) * 0.25);
  await page.mouse.down();
  await page.mouse.move(x, top + (bottom - top) * 0.5, { steps: 5 });
  await page.mouse.up();
  await wait(() => scriptSaberTest.read().framing.eyeM[2] > 0);
  const pitched = await state();
  await page.mouse.wheel(0, -120);
  const distance = ({ framing: { eyeM, targetM } }) => Math.hypot(...eyeM.map((value, axis) => value - targetM[axis]));
  await wait(previous => scriptSaberTest.read().framing.eyeM[2] !== previous, pitched.framing.eyeM[2]);
  const zoomed = await state();
  check("preview-pitch-and-wheel-zoom", { eyeZ: zoomed.framing.eyeM[2], distance: distance(zoomed) },
    Math.abs(distance(pitched) - distance(still)) < 1e-5 && distance(zoomed) < distance(pitched)
    && zoomed.framing.fov === still.framing.fov && zoomed.gridCount === still.gridCount
    && zoomed.gridCount > 0 && zoomed.draws.grid > 0 && !zoomed.draws.invalid);
  await swingButton("hand");
  await wait(() => scriptSaberTest.read().hand === 1);
  const rightHand = await state();
  await swingButton("reset");
  await wait(() => scriptSaberTest.read().framing.eyeM[2] === scriptSaberTest.read().framing.targetM[2]);
  const resetCamera = await state();
  check("reset-view-keeps-the-selected-hand", resetCamera.framing,
    resetCamera.hand === 1 && resetCamera.scene.meshes * 2 === still.scene.meshes && resetCamera.gridCount < still.gridCount
      && resetCamera.gridCount === rightHand.gridCount);
  await swingButton("hand");
  await wait(() => scriptSaberTest.read().hand === 2);
  await swingButton("hand");
  await wait(framing => JSON.stringify(scriptSaberTest.read().framing) === JSON.stringify(framing), still.framing);
  await page.evaluate(() => { scriptSaberTest.draws = {}; });
  await swingButton("play");
  await wait(() => scriptSaberTest.read().draws.alpha > 0 && scriptSaberTest.read().draws.additive > 0);
  const swing = await state();
  await screenshot("viewer-swing.png");
  check("webgl2-draws-both-trail-blends", swing.draws, swing.draws.surface > 0
    && swing.draws.alpha > 0 && swing.draws.alpha === swing.draws.bloomOnly
    && swing.draws.additive > 0 && !swing.draws.invalid);
  await swingButton("faster");
  await waitForStorage("", value => value && JSON.parse(value).swing_bpm === 30);
  await swingButton("play");
  await wait(() => scriptSaberTest.read().viewer.swingPlayback === null);
  await reload();
  await selected(fixtureName);
  const restoredSwing = (await state()).viewer;
  await swingButton("play");
  await wait(() => scriptSaberTest.read().viewer.swingPlayback?.bpm === 30);
  check("swing-tempo-survives-reload", restoredSwing.settings,
    restoredSwing.swingPlayback === null && restoredSwing.settings.swing_bpm === 30);
  await swingButton("slower");
  await wait(() => scriptSaberTest.read().viewer.swingPlayback?.bpm === 15);
  await swingButton("slower");
  await wait(() => scriptSaberTest.read().viewer.swingPlayback === null);

  stage = "single-trail-blends";
  for (const blend of ["alpha", "additive"]) {
    const name = `trail-${blend}.scriptsaber`;
    await drop(name, Buffer.from(`blade { let body = box(52mm, 32mm, 700mm) }
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 700mm, blend = ${blend}) }`));
    await selected(name);
    await page.evaluate(() => { scriptSaberTest.draws = {}; });
    await swingButton("play");
    await wait(() => scriptSaberTest.draws.alpha || scriptSaberTest.draws.additive);
    const { draws } = await state();
    check(`webgl2-trail-${blend}-only`, draws, !draws.invalid && draws.surface > 0
      && (blend === "alpha" ? draws.alpha > 0 && draws.alpha === draws.bloomOnly && !draws.additive
        : draws.additive > 0 && !draws.alpha && !draws.bloomOnly));
    await swingButton("play");
    await wait(() => scriptSaberTest.read().viewer.swingPlayback === null);
  }

  stage = "surface-textures-and-halo";
  const surface = (material, color = "#808080") => `let finish = material().color(${color})${material}
blade {
  let body = box(135mm, 110mm, 700mm).move(z = 350mm).material(finish)
}
grip {}
trail {}
`;
  const textureScreenshot = async (name, material) => {
    await drop(`${name}.scriptsaber`, Buffer.from(surface(material)));
    await selected(`${name}.scriptsaber`);
    return screenshot(`${name}.png`);
  };
  const bands = ".texture(texture.stripes(along = v, repeat = 8, colors = (#FFFFFF, #303030)))";
  const lit = ".roughness(0.42)";
  const noise = lit + ".texture(texture.noise(scale = 15mm, seed = 7).range(0.3, 1.0))";
  const normals = noise + ".normalMap(texture.noise(scale = 9mm, seed = 4294967295).toNormal(height = 3mm))";
  const plain = await textureScreenshot("surface-plain", ".unlit()");
  const strip = await textureScreenshot("surface-stripes", ".unlit()" + bands);
  const smooth = await textureScreenshot("surface-lighting", lit);
  const grain = await textureScreenshot("surface-noise", noise);
  const bumped = await textureScreenshot("surface-normals", normals);
  const glow = await textureScreenshot("surface-bloom", normals + ".bloom(1.0)");
  await page.evaluate(() => { scriptSaberTest.hideSurface = true; });
  const background = await textureScreenshot("surface-background", normals);
  await page.evaluate(() => { scriptSaberTest.hideSurface = false; });
  const textureClip = (await state()).clip;
  const stripes = await measureScreenshot(page, strip, textureClip, plain);
  const noisePixels = await measureScreenshot(page, grain, textureClip, smooth);
  const normalPixels = await measureScreenshot(page, bumped, textureClip, grain);
  const bloomPixels = await measureScreenshot(page, glow, textureClip, bumped, background);
  const silhouette = await measureScreenshot(page, bumped, textureClip, background);
  check("surface-stripes-noise-and-bloom-halo", { stripes, noisePixels, normalPixels, bloomPixels, silhouette },
    stripes.changed > 1000 && noisePixels.changed > 1000 && normalPixels.changed > 1000
    && silhouette.changed > 1000 && bloomPixels.brighter > 500 && bloomPixels.halo > 100);

  stage = "rgba8-output";
  await page.evaluate(() => sessionStorage.setItem("forceRgba8", "1"));
  await reload();
  const packedName = "surface-rgba8.scriptsaber";
  await drop(packedName, Buffer.from(surface(".unlit()", "#804020")));
  await selected(packedName);
  const final = await measureScreenshot(page, await screenshot("surface-rgba8.png"), (await state()).clip);
  const rgba8 = await page.evaluate(() => scriptSaberTest.rgba8);
  check("rgba8-final-srgb", { rgba8, final }, rgba8 && final.fixed > 1000);
  await reload();

  stage = "surface-reference";
  await checkTrails(page, check);
  const optics = await measureOptics(page);
  const pc = [];
  for (const filename of (process.env.SCRIPTSABER_PC_SURFACE_RESULTS ?? "").split(delimiter).filter(Boolean)) {
    pc.push(await measurePcOptics(page, JSON.parse(await readFile(filename, "utf8"))));
  }
  check("surface-brdf-and-bloom-linear-reference", { ...optics, pc }, optics.cases.length === 20
    && optics.maxError <= 0.003 && optics.cases.every(sample => sample.sceneAlpha === 1)
    && pc.every(comparison => comparison.passed));
  const desktopSurfaces = process.env.SCRIPTSABER_DESKTOP_SURFACES;
  if (desktopSurfaces) {
    stage = "desktop-surface-comparison";
    await tab("ai");
    const cases = [];
    for (const { name, source } of spheres) {
      const filename = `${name}.png`;
      assert.equal(await readFile(resolve(desktopSurfaces, "fixtures", `${name}.scriptsaber`), "utf8"), source);
      const write = await chatReply("write", source);
      assert.ok(write.ok && write.diagnostics.length === 0, JSON.stringify(write.diagnostics));
      const { png } = await captureChatPreview(sphereView);
      await writeFile(new URL(filename, output), png);
      result.screenshots.push(filename);
      const desktop = await readFile(resolve(desktopSurfaces, "spheres", filename));
      cases.push({ name, ...await measureSphereSrgb(page, desktop, png) });
    }
    check("desktop-surface-mean-srgb", cases,
      cases.length === spheres.length && cases.every(sample => sample.count > 40_000 && sample.delta.every(channel => channel <= 2 / 255)));
  }
  stage = "import-collisions";
  await checkImports({ page, context, drop, check, selected, stored, waitForStorage, reload, state, wait });
  stage = "save-conflicts";
  await checkSaveConflicts({ page, context, drop, check, selected, stored, waitForStorage, reload, state, wait,
    downloads, tab, workArea, cell });
  stage = "catalog-limits";
  await checkCatalogLimits(browser, origin + prefix, check);
  stage = "distribution-guide-page";
  const guideContext = await browser.newContext({
    viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.25, locale: "ja-JP",
  });
  guidePage = await guideContext.newPage();
  guidePage.on("pageerror", error => result.errors.push(`guide: ${error.message}`));
  guidePage.on("console", msg => { if (msg.type() === "error") result.errors.push(`guide: ${msg.text()}`); });
  guidePage.on("response", response => {
    if (!response.ok()) result.errors.push(`guide HTTP ${response.status()} ${response.url()}`);
  });
  await guidePage.goto(origin + prefix + "guide.html");
  await guidePage.locator("#guide-mod-downloads a.download-link").first().waitFor({ state: "visible", timeout: 6000 });
  await checkDownloads(guidePage, check, "guide", "ja");
  await checkHistory(guidePage, check);
  const guideJaVisible = await guidePage.getByRole("heading", { name: "PC Mod のインストール", exact: true }).isVisible()
    && await guidePage.getByRole("heading", { name: "使い方", exact: true }).isVisible()
    && await guidePage.getByText("ZIP をドロップ", { exact: true }).isVisible();
  await guidePage.screenshot({ path: fileURLToPath(new URL("guide-page-ja.png", output)), fullPage: true });
  result.screenshots.push("guide-page-ja.png");
  await guidePage.getByRole("button", { name: "英語に切り替え", exact: true }).click();
  await checkDownloads(guidePage, check, "guide", "en");
  await checkStaticDownloads(browser, origin + prefix, check);
  const guideEnVisible = await guidePage.getByRole("heading", { name: "Install PC Mod", exact: true }).isVisible()
    && await guidePage.getByRole("heading", { name: "How to Use", exact: true }).isVisible()
    && await guidePage.getByText("Drop the ZIP", { exact: true }).isVisible();
  await guidePage.screenshot({ path: fileURLToPath(new URL("guide-page-en.png", output)), fullPage: true });
  result.screenshots.push("guide-page-en.png");
  check("distribution-guide-page", {
    guideJaVisible, guideEnVisible,
  }, guideJaVisible && guideEnVisible && !result.errors.some(error => error.startsWith("guide")));

  await guideContext.close();
  stage = "browser-and-webgl-errors";
  const glError = await page.locator("canvas").evaluate(canvas => canvas.getContext("webgl2").getError());
  check("no-browser-or-webgl-errors", { glError, errors: result.errors }, glError === 0 && !result.errors.length);
  result.outcome = "passed";
} catch (error) {
  result.error = error.stack;
  result.stage = stage;
  const failed = stage === "distribution-guide-page" ? guidePage : page;
  if (failed) {
    result.failureUrl = failed.url();
    result.status = await failed.evaluate(() => document.querySelector('[role="status"]')?.textContent).catch(() => null);
    result.failureState = await failed.evaluate(() => window.scriptSaberTest?.read()).catch(() => null);
    try {
      await failed.screenshot({ path: fileURLToPath(new URL("failure.png", output)), fullPage: failed === guidePage });
      result.screenshots.push("failure.png");
    } catch (captureError) {
      result.captureError = captureError.message;
    }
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
