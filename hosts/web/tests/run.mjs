import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile, mkdir, rename, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { delimiter, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { installProbe, measureScreenshot, measureSphereSrgb } from "./probe.mjs";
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
  '        .onFrame {',
  '            let warm = mix(#804020, #C08040, (saber.speed / (9m / 1s)).clamp(0, 1))',
  '            self.color(if events.noteCut.elapsed < 1s { #EA2288 } else { warm })',
  '        }',
  '    let outline = path2(0mm, 0mm).lineTo(4mm, 0mm).lineTo(0mm, 4mm).close()',
  '}',
  'grip { let handle = box(52mm, 46mm, 140mm).move(z = -70mm).color(#402010) }',
  'trail {',
  '    let ribbon = plane(bottom = 0mm, top = 700mm, duration = 260ms, color = #20FF20, opacity = 0.8, blend = alpha)',
  '    let tip = line(z = 690mm, width = 34mm, duration = 260ms, color = #2040FF, opacity = 0.8, blend = additive)',
  '}',
  '',
].join("\r\n");

const types = { html: "text/html", css: "text/css", js: "text/javascript", json: "application/json", wasm: "application/wasm" };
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
  const exports = WebAssembly.Module.exports(module).map(entry => entry.name);
  check("multi-pane-wasm-abi", { exports: exports.length },
    exports.includes("scriptsaber_register_adjusted_source_v1")
    && exports.includes("scriptsaber_set_preview_player_colors_v1"));
  check("standalone-wasm", { bytes: wasm.length, imports: WebAssembly.Module.imports(module).length },
    WebAssembly.Module.imports(module).length === 0
    && paths.every(path => path.length < 2 || !wasm.includes(Buffer.from(path + "/"))));

  await new Promise((resolve, reject) => server.once("error", reject).listen(0, "127.0.0.1", resolve));
  const origin = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 },
    deviceScaleFactor: 1.25, acceptDownloads: true, locale: "ja-JP" });
  await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin });
  page = await context.newPage();
  await page.addInitScript(installProbe);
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

  // Logical CSS pixels from crates/app/src/ui/views/ and crates/app/src/ui/engine.rs, independent of DPR.
  const pages = ["sabers", "adjustments", "events", "source", "ai"];
  const previewWidth = () => (page.viewportSize().width - 36) * 0.48;
  const workArea = () => {
    const { width } = page.viewportSize();
    // Workspace padding and gap, then panel (10 px) and folder body (6 px) padding.
    const left = 40 + previewWidth();
    return { left, right: width - 28 };
  };
  const bodyTop = 60; // 12 px workspace + 6 px panel + 36 px strip + 6 px body
  const rowCenter = (top, height, index) => top + index * height + (height - 4) / 2;
  const cell = (weights, index, left, width) => {
    const unit = (width - 4 * (weights.length - 1)) / weights.reduce((a, b) => a + b);
    return left + weights.slice(0, index).reduce((sum, weight) => sum + weight * unit + 4, 0)
      + weights[index] * unit / 2;
  };
  const tab = async name => {
    const { left, right } = workArea();
    await page.mouse.click(cell([1, 1.38, 1, 1, 0.65], pages.indexOf(name), left - 2, right - left + 4), 36);
    await wait(name => scriptSaberTest.read().viewer.page === name, name);
  };
  const sourceButton = index => {
    const { left, right } = workArea();
    // Filename, Save and Revert share the width left of the fixed-width New button.
    const x = cell([2.5, 1, 1], index, left, right - left - 78 - 4);
    return page.mouse.click(x, bodyTop + 17);
  };
  const workClick = (fraction, y) => {
    const { left, right } = workArea();
    return page.mouse.click(left + fraction * (right - left), y);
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
  const drop = (name, bytes) => page.evaluate(({ name, bytes }) => {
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
      const row = seed ? store.put(new TextEncoder().encode(JSON.stringify(seed)), key) : store.get(key);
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
  await page.goto(origin + prefix);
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
  const japanese = await landingState();
  const japaneseChrome = await page.getByRole("heading", { name: "ダウンロードと導入", exact: true }).isVisible()
    && await page.locator(".site-header").getByRole("link", { name: "導入・使い方", exact: true }).isVisible()
    && await page.getByRole("button", { name: "全画面", exact: true }).isVisible();
  await screenshot("landing-page-ja.png", true);
  await page.getByRole("button", { name: "英語に切り替え", exact: true }).click();
  await wait(() => scriptSaberTest.read().viewer.settings.language === "en");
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
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 1280, height: 720 });
  const restoredFrame = await canvas.boundingBox();
  const expectedModUrl = "https://github.com/lio784916-dev/ScriptSaber/releases/download/v0.1.0/ScriptSaber-0.1.0-BeatSaber-1.40.8-win-x64.zip";
  const expectedDesktopUrl = "https://github.com/lio784916-dev/ScriptSaber/releases/download/v0.1.0/ScriptSaber-0.1.0-Desktop-win-x64.zip";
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
  check("viewer-sdf-webgl2", { atlas: initial.bufferSizes, catalog: builtinCount, meshes: initial.scene[0] },
    builtinCount >= 1 && initial.catalog.every(source => source.builtin)
    && initial.viewer.source === null && initial.scene[0] >= 2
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

  stage = "file-menu";
  await page.setViewportSize({ width: 1280, height: 720 });
  await waitForFullscreen();
  await language("en");
  const openPicker = async () => {
    await fileMenu();
    const chooser = page.waitForEvent("filechooser", { timeout: 5000 });
    await page.mouse.click(117, 78);
    return chooser;
  };
  const keepChooserIntercept = () => {};
  page.on("filechooser", keepChooserIntercept);
  try {
    await openPicker();
    await page.locator('input[type="file"]').dispatchEvent("cancel");
    await wait(() => scriptSaberTest.read().viewer.status === "Canceled");
    const picker = await openPicker();
    await picker.setFiles({ name: fixtureName, mimeType: "application/octet-stream", buffer: Buffer.from(fixture) });
  } finally {
    page.off("filechooser", keepChooserIntercept);
  }
  await selected(fixtureName);
  await waitForStorage("", value => value && JSON.parse(value).selected === fixtureName);
  const importedFixture = await state();
  const original = importedFixture.viewer.contentId;
  const databaseState = JSON.parse(await stored(""));
  check("import-and-automatic-selection-save", databaseState, databaseState.selected === fixtureName
    && databaseState.version === 1 && databaseState.language === "en" && await stored(fixtureName) === fixture
    && importedFixture.catalog.length === builtinCount + 1);

  stage = "events";
  await stored("", { ...databaseState, enabled: false });
  await reload();
  await selected(fixtureName);
  await tab("events");
  const eventY = rowCenter(bodyTop, 42, 0);
  await workClick(0.3, eventY);
  await wait(() => scriptSaberTest.read().viewer.status === "Settings saved");
  const settings = JSON.parse(await stored(""));
  check("automatic-event-settings-keep-enabled", settings, !settings.events[0] && settings.enabled === false
    && settings.swing_bpm === 15
    && Object.keys(settings).sort().join(",") === "enabled,events,language,selected,swing_bpm,version");
  await page.mouse.click(workArea().right - 7 - 104 / 2, eventY);
  // The fixture has one blade and one grip per hand. The trial targets the right hand.
  await wait(() => scriptSaberTest.previewColor(2) === 0xff8822ea);
  const trial = await page.evaluate(() => [scriptSaberTest.previewColor(0), scriptSaberTest.previewColor(2)]);
  await wait(() => scriptSaberTest.previewColor(2) === 0xff204080);
  check("event-trial-paints-and-expires", { left: trial[0], right: trial[1] },
    trial[0] === 0xff204080 && trial[1] === 0xff8822ea);

  stage = "adjusted-persistence";
  await tab("adjustments");
  const { left: workLeft, right: workRight } = workArea();
  // Slider track is inset by the fitted row's shear, 1.5 px panel inset and 10 px track padding.
  const trackInset = (42 - 4) * 0.12 / 2 + 1.5 + 10;
  const trackLeft = workLeft + 34 + 4 + trackInset; // Reset button and row gap.
  const trackRight = workRight - 7 - trackInset;
  const thicknessTop = bodyTop + 32 + 6 + 42;
  await page.mouse.click(trackLeft + 0.85 * (trackRight - trackLeft), thicknessTop + 42 - 4 - 1.5 - 9);
  await wait(() => scriptSaberTest.read().viewer.adjusted);
  const adjustedKey = `adjusted/${original}.scriptsaber`;
  // The action acknowledgment is asynchronous with respect to the canvas click.
  await waitForStorage(adjustedKey, value => /thickness\s*=/u.test(value ?? ""));
  const derived = await stored(adjustedKey);
  const derivedId = (await state()).viewer.contentId;
  check("adjusted-autosave-no-download", { key: adjustedKey, length: derived.length, downloads },
    derived.includes(original) && derivedId !== original && await stored(fixtureName) === fixture && downloads.length === 0);
  await reload();
  await selected(fixtureName);
  const restored = await state();
  check("reload-settings-and-adjustment", { contentId: restored.viewer.contentId, settings: restored.viewer.settings },
    restored.viewer.adjusted && restored.viewer.contentId === derivedId
    && restored.calls.register_adjusted_source === 1 && restored.catalog.length === builtinCount + 1
    && !restored.viewer.settings.enabled && !restored.viewer.settings.events[0]);
  await tab("adjustments");
  await workClick(0.5, bodyTop + 32 / 2);
  await wait(original => {
    const v = scriptSaberTest.read().viewer;
    return !v.adjusted && v.contentId === original && v.settings.events.every(Boolean);
  }, original);
  await waitForStorage(adjustedKey, value => value === null);
  await reload();
  await selected(fixtureName);
  const reset = (await state()).viewer;
  check("reset-deletes-derivative-and-restores-author-source", { contentId: reset.contentId, settings: reset.settings },
    !reset.adjusted && reset.contentId === original && reset.settings.events.every(Boolean)
    && !reset.settings.enabled && await stored(fixtureName) === fixture && downloads.length === 0);

  stage = "source";
  await tab("source");
  await wait(() => scriptSaberTest.read().viewer.source?.diagnostics === 0);
  // Toolbar, gap, editor panel padding, history buttons, gap, then the first 32 px display row.
  const clickEditor = () => workClick(0.35, bodyTop + 34 + 4 + 6 + 34 + 4 + 16);
  const edit = async suffix => {
    await clickEditor();
    await page.keyboard.press("End");
    await page.keyboard.insertText(suffix);
    await wait(text => scriptSaberTest.read().viewer.source?.source.includes(text), suffix);
  };
  const suffix = " // 日本語 🟦";
  await edit(suffix);
  let edited = (await state()).viewer.source;
  await tab("events");
  await tab("source");
  const draft = (await state()).viewer.source;
  check("source-draft-survives-tab-switch", { dirty: draft.dirty, diagnostics: draft.diagnostics },
    draft.dirty && draft.source === edited.source && await stored(fixtureName) === fixture);
  await tab("sabers");
  await workClick(0.3, rowCenter(bodyTop, 59, 0));
  await selected(defaultBuiltinId);
  const importedRow = rowCenter(bodyTop, 59, builtinCount);
  let catalogScroll = (await state()).viewer.scroll;
  const { height } = page.viewportSize();
  if (importedRow - catalogScroll >= height - 30) {
    const { left, right } = workArea();
    await page.mouse.move(left + 0.3 * (right - left), height - 54);
    await page.mouse.wheel(0, importedRow);
    await wait(previous => scriptSaberTest.read().viewer.scroll > previous, catalogScroll);
    catalogScroll = (await state()).viewer.scroll;
  }
  await workClick(0.3, importedRow - catalogScroll);
  await selected(fixtureName);
  await tab("source");
  check("source-draft-survives-work-switch", { dirty: (await state()).viewer.source?.dirty },
    (await state()).viewer.source?.source === edited.source);
  await sourceButton(2);
  await wait(() => !scriptSaberTest.read().viewer.source?.dirty);
  check("source-revert-restores-original", { bytes: (await state()).viewer.source.source.length },
    (await state()).viewer.source.source === fixture && downloads.length === 0);

  await clickEditor();
  await page.keyboard.press("End");
  const cdp = await context.newCDPSession(page);
  await cdp.send("Input.imeSetComposition", { text: "// にほん", selectionStart: 6, selectionEnd: 6 });
  await wait(() => scriptSaberTest.text.some(event => event.kind === 6 && event.size > 0));
  check("ime-preedit-leaves-source-intact", (await state()).text, (await state()).viewer.source.source === fixture);
  await cdp.send("Input.insertText", { text: suffix });
  await wait(text => scriptSaberTest.read().viewer.source?.source.includes(text), suffix);
  edited = (await state()).viewer.source;
  check("ime-commits-once", { dirty: edited.dirty, diagnostics: edited.diagnostics },
    edited.dirty && edited.diagnostics === 0 && edited.source.split(suffix).length === 2);

  // Force the first explicit Save to fail. Its draft and download must survive a retry.
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (...args) {
      IDBObjectStore.prototype.put = put;
      throw new DOMException("Storage blocked during this test", "QuotaExceededError");
    };
  });
  await sourceButton(1);
  await wait(() => scriptSaberTest.read().viewer.source?.status.includes("Storage blocked"));
  assert.equal((await state()).viewer.source.source, edited.source);
  assert.equal(downloads.length, 0);
  const downloaded = page.waitForEvent("download", { timeout: 6000 });
  await sourceButton(1);
  const file = await downloaded;
  const exported = await readFile(await file.path());
  await file.saveAs(fileURLToPath(new URL("downloaded.scriptsaber", output)));
  await wait(() => scriptSaberTest.read().viewer.source?.dirty === false);
  check("explicit-save-downloads-identical-source", { filename: file.suggestedFilename(), bytes: exported.length },
    file.suggestedFilename() === fixtureName && exported.equals(Buffer.from(edited.source))
    && await stored(fixtureName) === edited.source && downloads.length === 1);
  await reload();
  await selected(fixtureName);
  await tab("source");
  await wait(source => scriptSaberTest.read().viewer.source?.source === source, edited.source);
  const stepButton = index => page.mouse.click(cell([1, 1, 1, 1], index, 28, previewWidth() - 32), 100);
  await stepButton(0);
  await wait(() => scriptSaberTest.read().viewer.source?.stop === 0);
  for (let stop = 1; stop <= (await state()).viewer.source.steps; stop++) {
    await stepButton(2);
    await wait(n => scriptSaberTest.read().viewer.source?.stop === n, stop);
    if ((await state()).viewer.source.displayMode === "section") break;
  }
  await wait(() => scriptSaberTest.read().viewer.source?.displayMode === "section");
  check("source-section-hides-3d", (await state()).scene, !(await state()).scene[1]);
  const section = await state();
  const clickMode = x => page.mouse.click(section.clip[0] + x, section.clip[1] - 12);
  await clickMode(42);
  await wait(() => scriptSaberTest.read().viewer.source?.displayMode === "preview");
  const manual3D = await state();
  await clickMode(126);
  await wait(() => scriptSaberTest.read().viewer.source?.displayMode === "section");
  await clickMode(265);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(resolve)));
  const afterDisabled = await state();
  await clickMode(42);
  await wait(() => scriptSaberTest.read().viewer.source?.displayMode === "preview");
  await stepButton(2);
  const nextStop = section.viewer.source.stop + 1;
  await wait(n => scriptSaberTest.read().viewer.source?.stop === n, nextStop);
  const afterStep = await state();
  check("source-display-mode-clicks", { stop: section.viewer.source.stop, nextStop },
    manual3D.scene[1] && manual3D.viewer.source.stop === section.viewer.source.stop
    && afterDisabled.viewer.source.displayMode === "section"
    && afterStep.viewer.source.displayMode === "section" && !afterStep.scene[1]);

  stage = "chat-ai";
  await tab("ai");
  const clipboardText = () => page.evaluate(() => navigator.clipboard.readText());
  const copyGuideY = bodyTop + 4 + 18 + 4 + 16;
  await workClick(0.5, copyGuideY);
  await wait(async () => (await navigator.clipboard.readText()).includes("ScriptSaber v1 DSL reference"));
  const guide = await clipboardText();
  check("chat-ai-guide", { bytes: Buffer.byteLength(guide) },
    guide.includes("scriptsaber-ai fenced command block") && guide.includes("capture [focus"));

  const runChat = async (command, source) => {
    const fenced = ["```scriptsaber-ai", command, ...(source === undefined ? [] : [source]), "```"].join("\n");
    await page.evaluate(text => navigator.clipboard.writeText(text), fenced);
    const { left, right } = workArea();
    // Below the 92 px guide group, two equal-height groups fill the remaining tab body.
    const groupHeight = (page.viewportSize().height - 24 - bodyTop - 92 - 12) / 2;
    const pasteY = bodyTop + 92 + 6 + groupHeight - 4 - 17;
    await page.mouse.click(cell([1.9, 1, 1], 0, left + 6, right - left - 12), pasteY);
    return fenced;
  };
  const chatReply = async (command, source) => {
    const fenced = await runChat(command, source);
    await wait(async input => {
      const text = await navigator.clipboard.readText();
      return text && text !== input;
    }, fenced);
    const reply = JSON.parse(await clipboardText());
    assert.ok(!reply.error, reply.error);
    return reply;
  };
  const captureChatPreview = async options => {
    const previousId = await page.evaluate(() => scriptSaberTest.previewCapture?.id ?? null);
    await runChat(`capture ${options}`);
    await wait(previous => {
      const capture = scriptSaberTest.previewCapture;
      return capture?.id !== previous && capture?.completion;
    }, previousId);
    const { rect, completion } = await page.evaluate(() => scriptSaberTest.previewCapture);
    assert.equal(completion.result, 0, JSON.stringify(completion));
    const png = Buffer.from(await page.evaluate(async () => {
      const items = await navigator.clipboard.read();
      const png = await items.find(item => item.types.includes("image/png"))?.getType("image/png");
      if (!png) throw new Error("No image/png on the clipboard");
      return [...new Uint8Array(await png.arrayBuffer())];
    }));
    return { rect, completion, png };
  };
  const read = await chatReply("get");
  const fields = await chatReply("get --fields source,diagnostics");
  const steps = (await chatReply("get fields steps")).steps;
  const diagnostics = await chatReply("diagnostics");
  check("chat-ai-get", { file: read.file, stop: read.stop, stepCount: read.stepCount },
    read.file === fixtureName && read.source === edited.source && !("steps" in read)
    && read.stepCount === steps.length && fields.source === read.source
    && Object.keys(fields).sort().join(",") === "diagnostics,source"
    && diagnostics.file === fixtureName && diagnostics.diagnostics.length === 0
    && Object.keys(diagnostics).sort().join(",") === "diagnostics,dirty,file");
  const draftSource = edited.source + "\r\n// Chat AI clipboard round trip\r\n" + ("// long source line\r\n".repeat(40));
  const write = await chatReply("write", draftSource);
  const aiDraft = (await state()).viewer.source;
  check("chat-ai-write", { bytes: Buffer.byteLength(aiDraft.source), diagnostics: write.diagnostics },
    write.ok && write.diagnostics.length === 0 && aiDraft.dirty
    && aiDraft.source.trimEnd() === draftSource.trimEnd());

  const bounds = await chatReply("bounds blade");
  assert.ok(bounds.parts.length && bounds.maxMm[2] > 0);
  const target = bounds.parts[0].name;
  const named = await chatReply(`step ${target}`);
  assert.equal(named.operation.target, target);
  const { rect, completion, png } = await captureChatPreview(`view top focus ${target} zoom 1.5 mode 3d`);
  const dims = { width: png.readUInt32BE(16), height: png.readUInt32BE(20) };
  const dpr = 1.25;
  const expected = {
    width: Math.ceil(rect[2] * dpr) - Math.floor(rect[0] * dpr),
    height: Math.ceil(rect[3] * dpr) - Math.floor(rect[1] * dpr),
  };
  check("chat-ai-preview-clipboard", { rect, dims, completion, expected },
    png.subarray(0, 8).toString("hex") === "89504e470d0a1a0a"
    && dims.width === expected.width && dims.height === expected.height
    && completion.size.width === dims.width && completion.size.height === dims.height
    && dims.width < page.viewportSize().width * dpr && dims.height < page.viewportSize().height * dpr);
  await writeFile(new URL("chat-ai-preview.png", output), png);
  result.screenshots.push("chat-ai-preview.png");

  stage = "session-toml";
  await fileMenu();
  await page.mouse.click(117, 158);
  await wait(async () => (await navigator.clipboard.readText()).startsWith('format = "scriptsaber-studio-state"'));
  const session = await clipboardText();
  const exportedStop = (await state()).viewer.source.stop;
  await chatReply("step 0");
  assert.equal((await state()).viewer.source.stop, 0);
  await page.evaluate(text => navigator.clipboard.writeText(text), session);
  await fileMenu();
  await page.mouse.click(117, 198);
  await wait(() => scriptSaberTest.read().viewer.status === "Session imported");
  const imported = (await state()).viewer;
  check("file-menu-session-toml-round-trip", { bytes: Buffer.byteLength(session), stop: imported.source.stop },
    session.length > 512 && imported.page === "source" && imported.source.dirty
    && imported.source.source === aiDraft.source && imported.source.stop === exportedStop && exportedStop > 0);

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
  const swingButton = index => page.mouse.click(cell([0.85, 0.95, 0.85, 0.85, 0.85, 1.5], index, 22, previewWidth() - 20), swingY);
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
  await swingButton(4);
  await wait(() => scriptSaberTest.read().hand === 1);
  const rightHand = await state();
  await swingButton(5);
  await wait(() => scriptSaberTest.read().framing.eyeM[2] === scriptSaberTest.read().framing.targetM[2]);
  const resetCamera = await state();
  check("reset-view-keeps-the-selected-hand", resetCamera.framing,
    resetCamera.hand === 1 && resetCamera.scene[0] * 2 === still.scene[0] && resetCamera.gridCount < still.gridCount
      && resetCamera.gridCount === rightHand.gridCount);
  await swingButton(4);
  await wait(() => scriptSaberTest.read().hand === 2);
  await swingButton(4);
  await wait(framing => JSON.stringify(scriptSaberTest.read().framing) === JSON.stringify(framing), still.framing);
  await swingButton(1);
  await wait(() => scriptSaberTest.read().draws.alpha > 0 && scriptSaberTest.read().draws.additive > 0);
  const swing = await state();
  await screenshot("viewer-swing.png");
  check("webgl2-draws-both-trail-blends", swing.draws, swing.draws.surface > 0
    && swing.draws.alpha > 0 && swing.draws.additive > 0 && !swing.draws.invalid);
  await swingButton(2);
  await waitForStorage("", value => value && JSON.parse(value).swing_bpm === 30);
  await swingButton(1);
  await wait(() => scriptSaberTest.read().viewer.swingPlayback === null);
  await reload();
  await selected(fixtureName);
  const restoredSwing = (await state()).viewer;
  await swingButton(1);
  await wait(() => scriptSaberTest.read().viewer.swingPlayback?.bpm === 30);
  check("swing-tempo-survives-reload", restoredSwing.settings,
    restoredSwing.swingPlayback === null && restoredSwing.settings.swing_bpm === 30);
  await swingButton(0);
  await wait(() => scriptSaberTest.read().viewer.swingPlayback?.bpm === 15);
  await swingButton(0);
  await wait(() => scriptSaberTest.read().viewer.swingPlayback === null);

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
  const textureClip = (await state()).clip;
  const stripes = await measureScreenshot(page, strip, textureClip, plain);
  const noisePixels = await measureScreenshot(page, grain, textureClip, smooth);
  const normalPixels = await measureScreenshot(page, bumped, textureClip, grain);
  const bloomPixels = await measureScreenshot(page, glow, textureClip, bumped);
  check("surface-stripes-noise-and-bloom-halo", { stripes, noisePixels, normalPixels, bloomPixels },
    stripes.changed > 1000 && noisePixels.changed > 1000 && normalPixels.changed > 1000
    && bloomPixels.brighter > 500 && bloomPixels.halo > 100);

  stage = "surface-reference";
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
    for (const metallic of [0, 1]) {
      for (const roughness of ["0.2", "0.5", "0.8"]) {
        const name = `metal-${metallic}-rough-${roughness}`;
        const filename = `${name}.png`;
        const source = await readFile(resolve(desktopSurfaces, "fixtures", `${name}.scriptsaber`), "utf8");
        const write = await chatReply("write", source);
        assert.ok(write.ok && write.diagnostics.length === 0, JSON.stringify(write.diagnostics));
        const { png } = await captureChatPreview("view front size 512 mode 3d focus blade.ball isolate");
        await writeFile(new URL(filename, output), png);
        result.screenshots.push(filename);
        const desktop = await readFile(resolve(desktopSurfaces, "spheres", filename));
        cases.push({ name, ...await measureSphereSrgb(page, desktop, png) });
      }
    }
    check("desktop-surface-mean-srgb", cases,
      cases.every(sample => sample.count > 40_000 && sample.delta.every(channel => channel <= 2 / 255)));
  }
  stage = "distribution-guide-page";
  const guideContext = await browser.newContext({
    viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.25, locale: "ja-JP",
  });
  const guidePage = await guideContext.newPage();
  guidePage.on("pageerror", error => result.errors.push(`guide: ${error.message}`));
  guidePage.on("console", msg => { if (msg.type() === "error") result.errors.push(`guide: ${msg.text()}`); });
  guidePage.on("response", response => {
    if (!response.ok()) result.errors.push(`guide HTTP ${response.status()} ${response.url()}`);
  });
  await guidePage.goto(origin + prefix + "guide.html");
  await guidePage.locator("#guide-mod-downloads a.download-link").first().waitFor({ state: "visible", timeout: 6000 });
  const modDirectLinks = await guidePage.locator("#guide-mod-downloads a.download-link").evaluateAll(
    items => items.map(link => ({ href: link.href, text: link.textContent, hasDownload: link.hasAttribute("download") })),
  );
  const desktopDirectLinks = await guidePage.locator("#guide-desktop-downloads a.download-link").evaluateAll(
    items => items.map(link => ({ href: link.href, text: link.textContent, hasDownload: link.hasAttribute("download") })),
  );
  const guideJaVisible = await guidePage.getByRole("heading", { name: "PC Mod のインストール", exact: true }).isVisible()
    && await guidePage.getByRole("heading", { name: "使い方", exact: true }).isVisible()
    && await guidePage.getByText("ZIP をドロップ", { exact: true }).isVisible();
  await guidePage.screenshot({ path: fileURLToPath(new URL("guide-page-ja.png", output)), fullPage: true });
  result.screenshots.push("guide-page-ja.png");
  await guidePage.getByRole("button", { name: "英語に切り替え", exact: true }).click();
  const guideEnVisible = await guidePage.getByRole("heading", { name: "Install PC Mod", exact: true }).isVisible()
    && await guidePage.getByRole("heading", { name: "How to Use", exact: true }).isVisible()
    && await guidePage.getByText("Drop the ZIP", { exact: true }).isVisible();
  await guidePage.screenshot({ path: fileURLToPath(new URL("guide-page-en.png", output)), fullPage: true });
  result.screenshots.push("guide-page-en.png");
  await guideContext.close();
  check("distribution-guide-page", {
    modDirectLinks, desktopDirectLinks, guideJaVisible, guideEnVisible,
  }, guideJaVisible && guideEnVisible
    && modDirectLinks.length >= 1
    && modDirectLinks[0].href === expectedModUrl && modDirectLinks[0].hasDownload
    && desktopDirectLinks.length === 1
    && desktopDirectLinks[0].href === expectedDesktopUrl && desktopDirectLinks[0].hasDownload);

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
