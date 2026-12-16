import { measureChecker } from "./surface-reference.mjs";
import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

async function checkContextLoss(page, cdp, check, source) {
  await cdp.send("Input.imeSetComposition", { text: "未確定", selectionStart: 3, selectionEnd: 3 });
  const observed = await page.evaluate(async () => {
    const canvas = document.querySelector("canvas");
    const textarea = document.querySelector("textarea");
    const loss = canvas.getContext("webgl2").getExtension("WEBGL_lose_context");
    const once = name => new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`Timed out waiting for ${name}`)), 6000);
      canvas.addEventListener(name, () => { clearTimeout(timer); resolve(); }, { once: true });
    });
    const lost = once("webglcontextlost");
    loss.loseContext();
    await lost;
    const calls = scriptSaberTest.calls.push_input;
    for (let i = 0; i < 1100; i++) {
      canvas.dispatchEvent(new PointerEvent("pointermove", { isPrimary: true, clientX: i, clientY: 42 }));
      canvas.dispatchEvent(new WheelEvent("wheel", { deltaY: 20, cancelable: true }));
    }
    textarea.dispatchEvent(new CompositionEvent("compositionend", { data: "未確定" }));
    textarea.dispatchEvent(new InputEvent("beforeinput", { data: "blocked", inputType: "insertText", cancelable: true }));
    const queued = scriptSaberTest.calls.push_input - calls;
    const restored = once("webglcontextrestored");
    setTimeout(() => loss.restoreContext(), 0);
    await restored;
    await new Promise(requestAnimationFrame);
    return { queued, recovered: document.querySelector('[role="status"]').hidden };
  });
  const after = await page.evaluate(() => scriptSaberTest.read().viewer.source);
  check("context-loss-suspends-input", observed,
    observed.queued === 0 && observed.recovered && after.dirty && after.source === source);

  // Keep the deliberately failed renderer separate from the editable workspace.
  const isolated = await page.context().browser().newPage();
  const errors = [];
  isolated.on("pageerror", error => errors.push(error.message));
  try {
    await isolated.goto(page.url());
    await isolated.waitForFunction(() => document.querySelector("canvas").width > 300);
    await isolated.evaluate(() => {
      const canvas = document.querySelector("canvas");
      const loss = canvas.getContext("webgl2").getExtension("WEBGL_lose_context");
      canvas.addEventListener("webglcontextlost", () => {
        canvas.getContext = () => null;
        setTimeout(() => loss.restoreContext(), 0);
      }, { once: true });
      loss.loseContext();
    });
    const status = isolated.locator('[role="status"]');
    await isolated.waitForFunction(() => document.querySelector('[role="status"]').textContent.includes("needs WebGL2"));
    check("context-restore-failure", { errors, message: await status.textContent() },
      await status.isVisible() && !errors.length);
  } finally {
    await isolated.close();
  }
}

export const fixtureName = "日本語の剣.scriptsaber";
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

export async function checkImports({ page, context, drop, check, selected, stored, waitForStorage, reload, state, wait }) {
  const expected = new Map();
  const add = async (name, id, target = page) => {
    const source = `// ${expected.size}\n${fixture.slice(1)}`;
    await drop(name, Buffer.from(source), target);
    if (target === page) await selected(id);
    await waitForStorage("", value => value && JSON.parse(value).selected === id);
    expected.set(id, source);
  };
  const upper = "É.scriptsaber", lower = "é.scriptsaber";
  await add(upper, upper);
  await add(lower, lower);
  await add(upper, "É (1).scriptsaber");
  await add(lower, "é (1).scriptsaber");
  const other = await context.newPage();
  try {
    await other.goto(page.url());
    await other.locator('[role="status"]').waitFor({ state: "hidden", timeout: 10000 });
    await add("Blue.scriptsaber", "Blue.scriptsaber", other);
  } finally {
    await other.close();
  }
  await add("Blue.scriptsaber", "Blue (1).scriptsaber");
  await add("Blue.scriptsaber", "Blue (2).scriptsaber");
  await add("blue.scriptsaber", "blue.scriptsaber");
  const stem = "a".repeat(238);
  const long = stem + "🟦xyz.scriptsaber";
  await add(long, long);
  const last = stem + " (1).scriptsaber";
  await add(long, last);
  await reload();
  await selected(last);
  const ids = new Set((await state()).catalog.map(row => row.id));
  for (const [id, source] of expected) {
    assert(ids.has(id), id);
    assert.equal(await stored(id), source, id);
  }
  check("imports-preserve-exact-keys-across-tabs", { count: expected.size, lastLength: last.length }, ids.has(last));

  const rejected = "Blue (3).scriptsaber";
  await page.evaluate(key => {
    const add = IDBObjectStore.prototype.add;
    IDBObjectStore.prototype.add = function (...args) {
      if (this.transaction.db.name !== `ScriptSaber ${location.pathname}` || this.name !== "files" || args[1] !== key)
        return add.apply(this, args);
      IDBObjectStore.prototype.add = add;
      throw new DOMException("Import blocked during this test", "QuotaExceededError");
    };
  }, rejected);
  await drop("Blue.scriptsaber", Buffer.from(fixture));
  await wait(() => document.querySelector('[role="status"]').textContent.includes("Import blocked"));
  check("failed-import-keeps-selection-and-source", { rejected },
    await stored(rejected) === null && (await state()).viewer.settings.selected === last
    && await stored("Blue.scriptsaber") === expected.get("Blue.scriptsaber"));
}

export async function checkStudio({
  page, context, output, result, downloads, builtinCount, defaultBuiltinId,
  check, wait, state, waitForFullscreen, reload, previewWidth, workArea, cell, tab,
  fileMenu, language, selected, stored, waitForStorage, setStage,
}) {
  const bodyTop = 60; // 12 px workspace + 6 px panel + 36 px strip + 6 px body
  const rowCenter = (top, height, index) => top + index * height + (height - 4) / 2;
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

  setStage("file-menu");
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

  setStage("events");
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

  setStage("adjusted-persistence");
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

  setStage("source");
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
  await clickEditor();
  await page.keyboard.press("Home");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Home");
  for (let i = 0; i < "    let body = box(".length; ++i) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("F2");
  await wait(() => scriptSaberTest.read().viewer.source?.editing);
  await page.keyboard.insertText("75");
  await page.screenshot({ path: fileURLToPath(new URL("value-editor.png", output)) });
  result.screenshots.push("value-editor.png");
  assert.equal((await state()).viewer.source.source, fixture);
  await page.keyboard.press("Enter");
  await wait(text => scriptSaberTest.read().viewer.source?.source === text, fixture.replace("68mm", "75mm"));
  await page.keyboard.press("Control+z");
  await wait(text => scriptSaberTest.read().viewer.source?.source === text, fixture);
  check("inline-value-undo", { editing: (await state()).viewer.source.editing }, !(await state()).viewer.source.editing);

  // The first HEX value wraps to the fourth display row at 1280 px.
  await page.keyboard.down("Control");
  await workClick(0.31, bodyTop + 34 + 4 + 6 + 34 + 4 + 3.5 * 23);
  await page.keyboard.up("Control");
  await wait(() => scriptSaberTest.read().viewer.source?.editing);
  await page.keyboard.insertText("#2AD498");
  await page.screenshot({ path: fileURLToPath(new URL("value-color.png", output)) });
  result.screenshots.push("value-color.png");
  await page.keyboard.press("Escape");
  await wait(() => !scriptSaberTest.read().viewer.source?.editing);
  check("inline-color-cancel", {}, (await state()).viewer.source.source === fixture);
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
  const escapes = () => page.evaluate(() => scriptSaberTest.escapes);
  const previous = await escapes();
  await page.keyboard.press("Escape");
  assert.equal(await escapes(), previous + 1);
  const cdp = await context.newCDPSession(page);
  await cdp.send("Input.imeSetComposition", { text: "// にほん", selectionStart: 6, selectionEnd: 6 });
  await wait(() => scriptSaberTest.text.some(event => event.preedit && event.size > 0));
  await page.evaluate(() => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", {
    key: "Escape", bubbles: true, cancelable: true,
  })));
  assert.equal(await escapes(), previous + 1);
  await waitForFullscreen();
  check("ime-preedit-leaves-source-intact", (await state()).text, (await state()).viewer.source.source === fixture);
  await cdp.send("Input.insertText", { text: suffix });
  await wait(text => scriptSaberTest.read().viewer.source?.source.includes(text), suffix);
  edited = (await state()).viewer.source;
  check("ime-commits-once", { dirty: edited.dirty, diagnostics: edited.diagnostics },
    edited.dirty && edited.diagnostics === 0 && edited.source.split(suffix).length === 2);

  setStage("webgl-context-loss");
  await checkContextLoss(page, cdp, check, edited.source);
  await page.bringToFront();
  setStage("source-save");

  // An unrelated write must not consume the failure intended for the first explicit Save.
  await page.evaluate(target => {
    const database = `ScriptSaber ${location.pathname}`;
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (...args) {
      if (this.transaction.db.name !== database || this.name !== "files" || args[1] !== target)
        return put.apply(this, args);
      IDBObjectStore.prototype.put = put;
      throw new DOMException("Storage blocked during this test", "QuotaExceededError");
    };
  }, fixtureName);
  const controlKey = "unrelated-write";
  await stored(controlKey, { ok: true });
  const control = await stored(controlKey);
  assert.equal(control, JSON.stringify({ ok: true }));
  await sourceButton(1);
  await wait(() => scriptSaberTest.read().viewer.source?.status.includes("Storage blocked"));
  const failed = (await state()).viewer.source;
  const unchanged = await stored(fixtureName) === fixture;
  check("explicit-save-failure-preserves-draft", {
    control, dirty: failed.dirty, unchanged, downloads: downloads.length,
  }, failed.dirty && failed.source === edited.source && unchanged && downloads.length === 0);
  const downloaded = page.waitForEvent("download", { timeout: 6000 });
  await sourceButton(1);
  const file = await downloaded;
  const exported = await readFile(await file.path());
  await file.saveAs(fileURLToPath(new URL("downloaded.scriptsaber", output)));
  await wait(() => scriptSaberTest.read().viewer.source?.dirty === false);
  check("explicit-save-downloads-identical-source", {
    filename: file.suggestedFilename(), bytes: exported.length, downloads: downloads.length,
  },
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
  check("source-section-hides-3d", (await state()).scene, !(await state()).scene.visible);
  const section = await state();
  const [left, top, right, bottom] = section.clip;
  // The first path2 step contains just the origin.
  const x = (left + right) / 2, y = (top + bottom) / 2;
  const snapshot = () => page.screenshot({ clip: {
    x: left + 2, y: top + 2, width: right - left - 4, height: bottom - top - 4,
  } });
  const sourceIs = text => wait(value => scriptSaberTest.read().viewer.source.source === value, text);
  const drag = async dx => {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx, y - 24);
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  };
  const history = index => workClick((index + 0.5) / 3, bodyTop + 34 + 4 + 6 + 16);
  await drag(32);
  await page.mouse.up();
  await wait(value => scriptSaberTest.read().viewer.source.source !== value, edited.source);
  const committed = (await state()).viewer.source.source;
  await history(0);
  await sourceIs(edited.source);
  await page.mouse.move(0, 0);
  const originalSection = await snapshot();
  await drag(-32);
  const movedSection = await snapshot();
  assert.equal(await page.evaluate(() => document.activeElement.tagName === "TEXTAREA"), false);
  const beforeCancel = await escapes();
  await page.keyboard.press("Escape");
  await sourceIs(edited.source);
  assert.equal(await escapes(), beforeCancel + 1);
  assert.ok((await snapshot()).equals(originalSection));
  await page.mouse.up();
  await page.mouse.move(0, 0);
  const cancelled = await snapshot();
  check("section-escape-restores-preview", { clip: section.clip },
    !originalSection.equals(movedSection) && originalSection.equals(cancelled)
    && (await state()).viewer.source.source === edited.source);
  await history(1);
  await sourceIs(committed);
  await history(0);
  await sourceIs(edited.source);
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
    manual3D.scene.visible && manual3D.viewer.source.stop === section.viewer.source.stop
    && afterDisabled.viewer.source.displayMode === "section"
    && afterStep.viewer.source.displayMode === "section" && !afterStep.scene.visible);

  setStage("chat-ai");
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

  setStage("checker-captures");
  await tab("sabers");
  await wait(() => scriptSaberTest.read().gridCount > 0);
  await page.mouse.click(22 + 0.735 * (previewWidth() - 20), page.viewportSize().height - 36);
  await wait(() => scriptSaberTest.read().gridCount === 0);
  await tab("ai");
  for (const [name, options, size] of [
    ["checker-preview.png", "mode 3d", null],
    ["checker-preview-640x480.png", "mode 3d size 640x480", [640, 480]],
  ]) {
    const { rect, png } = await captureChatPreview(options);
    const width = png.readUInt32BE(16), height = png.readUInt32BE(20);
    const clip = size ? [0, 0, ...size] : (await state()).clip;
    const pixels = await measureChecker(page, png, clip, size ? 1 : dpr, size ? [0, 0] : rect);
    check(name, { width, height, pixels }, pixels.every(pixel => pixel.matches)
      && (!size || (width === size[0] && height === size[1])));
    await writeFile(new URL(name, output), png);
    result.screenshots.push(name);
  }
  await page.mouse.click(22 + 0.735 * (previewWidth() - 20), page.viewportSize().height - 36);

  setStage("session-toml");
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

  return { chatReply, captureChatPreview };
}
