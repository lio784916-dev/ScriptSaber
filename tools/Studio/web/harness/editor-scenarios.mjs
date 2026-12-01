import { readFile } from "node:fs/promises";
import { setTimeout as delay } from "node:timers/promises";
import { readBrowserProbe } from "./browser-probe.mjs";
import {
  downloadSource, dragFile, drewSaber, editorState, frameState, openExample, replaceInLine,
  selectionState, sourceEditor, waitForEdit,
} from "./editor-actions.mjs";

const etchedId = "etched-saber";
const bladeId = "blade-and-grip";
const bodyCall = "section.extrude(700mm, endScale = 0.15).material(etchedSteel)";
const sectionDraft = "section.";
const materialDraft = "section.extrude(700mm, endScale = 0.15).material(";
const rib = "let rib = cylinder(1.5mm, 680mm)";
const invalidRib = "let rib = cylinder(1.5s, 680mm)";
const fakeDeclaration = "// let example = box(0s, 0s, 0s) }";
const oldColor = "#2863AD";
const newColor = "#36DF5F";

export const editorScreenshots = {
  "example-blade-and-grip-canvas.png": "preview-canvas",
  "completion-section.png": null,
  "completion-material.png": null,
  "diagnostics-draft.png": null,
  "history-edited-canvas.png": "preview-canvas",
  "ime-composing.png": null,
  "ime-committed.png": null,
  "file-drag.png": null,
  "file-drop.png": null,
  "file-error.png": null,
  "edit-context.png": null,
};

export const editorGates = {
  "preview-hand-order": "Compact Prism Core draws the left-hand player color on the left and the right-hand player color on the right",
  "example-switch": "Blade and Grip and Etched Saber show their exact source and distinct nonblank WebGL2 frames; switching back restores every pixel",
  "section-completion": "Typing section. in Etched Saber opens an extrude option and choosing it inserts extrude at the cursor",
  "material-completion": "Typing .material( in Etched Saber opens the etchedSteel and wrappedGrip options; choosing etchedSteel inserts it at the cursor",
  "material-argument-hint": "The material signature highlights its active Material parameter",
  "independent-diagnostics": "The incomplete call and the invalid radius after the comment have separate positioned diagnostics and editor underlines",
  "diagnostic-navigation": "Clicking the radius diagnostic focuses its range and keeps the underline visible when the cylinder hint appears",
  "diagnostic-repair": "Fixing both errors clears rows and underlines, preserves the comment, and restores the valid Etched Saber pixels",
  "editor-preview-update": "One source color edit updates the saved text and changes at least 250 WebGL2 pixels",
  "toolbar-history": "One Undo and one Redo through the toolbar restore exact source and pixels",
  "keyboard-history": "One Undo and one Redo through keyboard shortcuts restore exact source and pixels",
  "ime-composition": "Two live IME candidates leave the Engine revision and pixels unchanged; confirmation adds one revision and one Undo/Redo restores exact source",
  "drop-source": "File drag feedback appears and a valid dropped UTF-8 source updates editor and nonblank preview",
  "download-source": "The downloaded name and bytes exactly match the dropped source, including BOM, CRLF and multibyte text",
  "edit-imported-source": "Editing a UTF-8 BOM/CRLF source preserves the BOM and all untouched bytes in the download and updates the preview",
  "no-op-history": "Moving an identical comment line moves the caret without adding an Undo or dropping an available Redo",
  "reject-invalid-file": "Non-.scriptsaber and malformed UTF-8 inputs produce distinct error notices and preserve current source and pixels",
  "edit-context-surrogates": "Android-profile Chromium EditContext replaces emoji that share either UTF-16 surrogate, including through IME, with exact source and one revision per replacement",
};

const exampleFiles = [
  new URL("../../../../examples/etched-saber.scriptsaber", import.meta.url),
  new URL("../../../../examples/blade-and-grip.scriptsaber", import.meta.url),
];

function positionAt(source, offset) {
  const lines = source.slice(0, offset).split(/\r\n|\r|\n/);
  return { line: lines.length, column: Array.from(lines.at(-1)).length + 1 };
}

function changed(frame, threshold = 250) {
  return drewSaber(frame) && frame.comparison?.sameSize === true && frame.comparison.changedPixels >= threshold;
}

function restored(frame) {
  return drewSaber(frame) && frame.comparison?.sameSize === true && frame.comparison.changedPixels === 0;
}

function check(gate, name, actual, passed) {
  gate(name, actual, passed);
  if (passed !== true) throw new Error(`Editor scenario failed: ${name}`);
}

function completionList(page) {
  return page.getByRole("listbox").filter({ has: page.locator('[role="option"]') });
}

async function optionsShown(page, text) {
  const option = completionList(page).getByRole("option", { name: new RegExp(`^${text}\\b`) });
  await option.waitFor({ state: "visible" });
  return { option, options: (await completionList(page).getByRole("option").allTextContents())
    .map(value => value.trim()) };
}

function diagnosticRows(page) {
  return page.getByTestId("diagnostic-row");
}

async function reportDiagnostics(page) {
  const rows = await diagnosticRows(page).evaluateAll(elements => elements.map(element => ({
    position: element.querySelector(".diagnostic-position")?.textContent ?? null,
    text: element.textContent?.trim() ?? null,
  })));
  const underlines = await sourceEditor(page).locator(".cm-lintRange-error").allTextContents();
  return { rows, underlines, count: Number(await page.locator("#diagnostic-count").textContent()) };
}

async function visibleSourceLine(page, match) {
  const lines = await sourceEditor(page).locator(".cm-line").allTextContents();
  return lines.find(line => match.test(line)) ?? null;
}

async function readHistoryState(page, oldRevision, expectedSource, compareTo, linePattern) {
  const state = await waitForEdit(page, oldRevision);
  const line = await visibleSourceLine(page, linePattern);
  const source = await downloadSource(page, `${etchedId}.scriptsaber`, expectedSource);
  const frame = await frameState(page, { compareTo });
  return { state, source, frame, line };
}

async function openOriginal(page) {
  await openExample(page, bladeId);
  return openExample(page, etchedId);
}

async function switchExamples(page, etched, blade, enter, gate, capture) {
  enter("example-switch");
  const baseline = await frameState(page, { saveAs: "etched" });
  const bladeState = await openExample(page, bladeId);
  const bladeSource = await downloadSource(page, `${bladeId}.scriptsaber`, blade);
  const bladeFrame = await frameState(page, { saveAs: "blade", compareTo: "etched" });
  await capture("example-blade-and-grip-canvas.png");

  await openExample(page, "compact-prism-core");
  const { silhouettes } = await readBrowserProbe(page, { measureSilhouettes: true });
  const [left, right] = silhouettes ?? [];
  gate("preview-hand-order", silhouettes,
    left?.meanRedMinusBlue > 20 && right?.meanRedMinusBlue < -20);

  const etchedState = await openExample(page, etchedId);
  const etchedSource = await downloadSource(page, `${etchedId}.scriptsaber`, etched);
  const etchedFrame = await frameState(page, { compareTo: "etched" });
  check(gate, "example-switch", { baseline, bladeState, bladeSource, bladeFrame, etchedState, etchedSource, etchedFrame },
    drewSaber(baseline) && bladeState.activeExample === bladeId && etchedState.activeExample === etchedId &&
    bladeSource.identical && etchedSource.identical && changed(bladeFrame) && restored(etchedFrame));
}

async function completeAndRepair(page, etched, enter, gate, capture) {
  enter("section-completion");
  await replaceInLine(page, etched, bodyCall, sectionDraft);
  const { revision: sectionRevision } = await editorState(page);
  const sectionOptions = await optionsShown(page, "extrude");
  await capture("completion-section.png");
  await sectionOptions.option.click();
  const sectionDone = await waitForEdit(page, sectionRevision);
  const sectionSource = etched.replace(bodyCall, "section.extrude");
  const sectionLine = await visibleSourceLine(page, /let body =/);
  const sectionSaved = await downloadSource(page, `${etchedId}.scriptsaber`, sectionSource);
  check(gate, "section-completion", { options: sectionOptions.options, state: sectionDone, source: sectionSaved, line: sectionLine },
    sectionOptions.options.length === 1 && /^extrude\b/.test(sectionOptions.options[0]) &&
    sectionLine?.endsWith("= section.extrude") && sectionSaved.identical);

  enter("material-completion");
  const lineBreak = etched.match(/\r\n|\n|\r/)?.[0] ?? "\n";
  const commentThenRib = `${fakeDeclaration}${lineBreak}    ${invalidRib}`;
  await replaceInLine(page, sectionSource, rib, commentThenRib);
  const materialSource = sectionSource.replace(rib, commentThenRib);
  const { revision: materialRevision } = await replaceInLine(page, materialSource, "section.extrude", materialDraft);
  const draft = materialSource.replace("section.extrude", materialDraft);
  const materialOptions = await optionsShown(page, "etchedSteel");

  enter("material-argument-hint");
  const hint = page.getByTestId("argument-hint");
  await hint.waitFor({ state: "visible" });
  const signature = { text: await hint.innerText(), active: await hint.locator("strong.active-argument").innerText() };
  await capture("completion-material.png");
  check(gate, "material-argument-hint", signature,
    /\bmaterial\s*\(/i.test(signature.text) && /\bMaterial\b/.test(signature.text) && /\bmaterial\b/.test(signature.active));

  enter("independent-diagnostics");
  const callPosition = positionAt(draft, draft.indexOf(materialDraft) + materialDraft.length);
  const radiusPosition = positionAt(draft, draft.indexOf("1.5s"));
  const diagnosis = await reportDiagnostics(page);
  const draftFrame = await frameState(page, { compareTo: "etched" });
  const radiusLabel = `${radiusPosition.line}:${radiusPosition.column}`;
  check(gate, "independent-diagnostics", { ...diagnosis, callPosition, radiusPosition, frame: draftFrame },
    diagnosis.count === 2 && diagnosis.rows.length === 2 && diagnosis.underlines.length >= 2 &&
    diagnosis.underlines.some(text => text.includes("1.5s")) &&
    diagnosis.rows.some(row => row.position === `${callPosition.line}:${callPosition.column}` && /expected an expression/.test(row.text)) &&
    diagnosis.rows.some(row => row.position === radiusLabel && /radius.*expects length/.test(row.text)) &&
    changed(draftFrame));

  enter("material-completion");
  await materialOptions.option.click();
  const materialDone = await waitForEdit(page, materialRevision);
  const completedSource = draft.replace(materialDraft, `${materialDraft}etchedSteel`);
  const materialLine = await visibleSourceLine(page, /let body =/);
  const materialSaved = await downloadSource(page, `${etchedId}.scriptsaber`, completedSource);
  check(gate, "material-completion", { options: materialOptions.options, state: materialDone, source: materialSaved, line: materialLine },
    materialOptions.options.some(option => /^etchedSteel\b/.test(option)) &&
    materialOptions.options.some(option => /^wrappedGrip\b/.test(option)) &&
    materialLine?.endsWith(`${materialDraft}etchedSteel`) && materialSaved.identical);

  enter("diagnostic-navigation");
  await diagnosticRows(page).filter({ hasText: /radius.*expects length/ }).click();
  const cylinderHint = hint.filter({ hasText: /\bcylinder\s*\(/ });
  await cylinderHint.waitFor({ state: "visible" });
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const caret = await selectionState(page);
  const argumentHint = await cylinderHint.innerText();
  const underline = await sourceEditor(page).locator(".cm-lintRange-error").filter({ hasText: "1.5s" }).evaluate(element => {
    const mark = element.getBoundingClientRect().toJSON();
    const scroller = element.closest(".cm-scroller");
    if (!scroller) return { mark, viewport: null, visible: false };
    const bounds = scroller.getBoundingClientRect();
    const viewport = new DOMRect(bounds.left + scroller.clientLeft, bounds.top + scroller.clientTop,
      scroller.clientWidth, scroller.clientHeight).toJSON();
    const visible = mark.width > 0 && mark.height > 0 && mark.top >= viewport.top - 1 &&
      mark.bottom <= viewport.bottom + 1 && mark.left >= viewport.left - 1 && mark.right <= viewport.right + 1;
    return { mark, viewport, visible };
  });
  await capture("diagnostics-draft.png");
  check(gate, "diagnostic-navigation", { expected: radiusPosition, caret, argumentHint, underline },
    underline.visible && caret?.focused && caret.line?.includes(invalidRib) &&
    (caret.text === "1.5s" || (caret.column >= radiusPosition.column && caret.column <= radiusPosition.column + 4)));

  enter("diagnostic-repair");
  await replaceInLine(page, completedSource, `${materialDraft}etchedSteel`, bodyCall);
  const materialFixed = completedSource.replace(`${materialDraft}etchedSteel`, bodyCall);
  await replaceInLine(page, materialFixed, invalidRib, rib);
  const repaired = materialFixed.replace(invalidRib, rib);
  const repairedSource = await downloadSource(page, `${etchedId}.scriptsaber`, repaired);
  const clean = await reportDiagnostics(page);
  const repairedFrame = await frameState(page, { compareTo: "etched" });
  check(gate, "diagnostic-repair", { diagnostics: clean, source: repairedSource, frame: repairedFrame },
    clean.count === 0 && clean.rows.length === 0 && clean.underlines.length === 0 && repairedSource.identical && restored(repairedFrame));
}

async function editAndUseHistory(page, etched, enter, gate, capture) {
  enter("editor-preview-update");
  const initial = await openOriginal(page);
  const colorLine = /let bodyRest = /;
  const editedSource = etched.replace(oldColor, newColor);
  const edited = await replaceInLine(page, etched, oldColor, newColor);
  const editedLine = await visibleSourceLine(page, colorLine);
  const editedFrame = await frameState(page, { saveAs: "edited", compareTo: "etched" });
  const editedSaved = await downloadSource(page, `${etchedId}.scriptsaber`, editedSource);
  await capture("history-edited-canvas.png");
  check(gate, "editor-preview-update", { initial, edited, frame: editedFrame, source: editedSaved, line: editedLine },
    edited.revision === initial.revision + 1 && editedLine?.includes(newColor) && editedSaved.identical && changed(editedFrame));

  enter("toolbar-history");
  await page.getByTestId("undo").click();
  const toolbarUndo = await readHistoryState(page, edited.revision, etched, "etched", colorLine);
  await page.getByTestId("redo").click();
  const toolbarRedo = await readHistoryState(page, toolbarUndo.state.revision, editedSource, "edited", colorLine);
  check(gate, "toolbar-history", { undo: toolbarUndo, redo: toolbarRedo },
    toolbarUndo.line?.includes(oldColor) && toolbarUndo.source.identical && restored(toolbarUndo.frame) &&
    toolbarRedo.line?.includes(newColor) && toolbarRedo.source.identical && restored(toolbarRedo.frame));

  enter("keyboard-history");
  await sourceEditor(page).press("ControlOrMeta+z");
  const shortcutUndo = await readHistoryState(page, toolbarRedo.state.revision, etched, "etched", colorLine);
  await sourceEditor(page).press("ControlOrMeta+Shift+KeyZ");
  const shortcutRedo = await readHistoryState(page, shortcutUndo.state.revision, editedSource, "edited", colorLine);
  check(gate, "keyboard-history", { undo: shortcutUndo, redo: shortcutRedo },
    shortcutUndo.line?.includes(oldColor) && shortcutUndo.source.identical && restored(shortcutUndo.frame) &&
    shortcutRedo.line?.includes(newColor) && shortcutRedo.source.identical && restored(shortcutRedo.frame));
}

async function composeJapanese(page, etched, enter, gate, capture) {
  enter("ime-composition");
  const initial = await openOriginal(page);
  const editor = sourceEditor(page);
  await firstLineEnd(page);
  const observedEvents = await editor.evaluateHandle(editor => {
    const events = [];
    for (const event of ["compositionstart", "compositionupdate", "compositionend"]) {
      editor.addEventListener(event, entry => events.push({ event, data: entry.data }));
    }
    return events;
  });

  const cdp = await page.context().newCDPSession(page);
  const candidates = [];
  const committedText = " 刀身😀";
  let events;
  try {
    for (const text of [" とう", " 刀"]) {
      await cdp.send("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length });
      // Let the ordinary typing debounce elapse while this candidate is still active.
      await delay(400);
      candidates.push({ text, caret: await selectionState(page), state: await editorState(page),
        frame: await frameState(page, { compareTo: "etched" }) });
    }
    await capture("ime-composing.png");
    // Chromium commits the active candidate and dispatches compositionend on insertion.
    await cdp.send("Input.insertText", { text: committedText });
    events = await observedEvents.jsonValue();
  } finally {
    await cdp.detach();
    await observedEvents.dispose();
  }

  const completed = await waitForEdit(page, initial.revision);
  const initialLine = etched.split(/\r\n|\r|\n/, 1)[0];
  const committedSource = etched.replace(initialLine, `${initialLine}${committedText}`);
  const compositionLine = /^\/\/ Etched Saber/;
  const committedLine = await visibleSourceLine(page, compositionLine);
  const commitSaved = await downloadSource(page, `${etchedId}.scriptsaber`, committedSource);
  await capture("ime-committed.png");
  await page.getByTestId("undo").click();
  const undo = await readHistoryState(page, completed.revision, etched, "etched", compositionLine);
  await page.getByTestId("redo").click();
  const redo = await readHistoryState(page, undo.state.revision, committedSource, "etched", compositionLine);
  check(gate, "ime-composition", { initial, candidates, events, completed, committedLine, source: commitSaved, undo, redo },
    candidates.every(candidate => candidate.state.revision === initial.revision && candidate.caret?.focused &&
      candidate.caret.line === `${initialLine}${candidate.text}` && restored(candidate.frame)) &&
    events.some(event => event.event === "compositionstart") &&
    candidates.every(candidate => events.some(event => event.event === "compositionupdate" && event.data === candidate.text)) &&
    events.some(event => event.event === "compositionend" && event.data === committedText) &&
    completed.revision === initial.revision + 1 && committedLine === `${initialLine}${committedText}` && commitSaved.identical &&
    undo.line === initialLine && undo.source.identical && restored(undo.frame) &&
    redo.line === committedLine && redo.source.identical && restored(redo.frame));
}

async function testFiles(page, blade, enter, gate, capture) {
  enter("drop-source");
  const fileName = "刀身-test.scriptsaber";
  const fileSource = `\uFEFF// 取り込み 刀身 😀\r\n// same\r\n// same\r\n${blade.replace(/\r\n|\n|\r/g, "\r\n")}`;
  const before = await editorState(page);
  const dragFeedback = await dragFile(page, fileName, Buffer.from(fileSource), () => capture("file-drag.png"));
  await page.waitForFunction(name => {
    const app = document.querySelector('[data-testid="studio-app"]');
    return app?.dataset.ready === "true" && !app.dataset.example && app.querySelector("#document-name")?.textContent === name;
  }, fileName);
  const after = await editorState(page);
  const dragCleared = !(await page.getByTestId("drop-indicator").isVisible());
  const frame = await frameState(page, { compareTo: "blade" });
  const firstLine = await sourceEditor(page).locator(".cm-line").first().textContent();
  await capture("file-drop.png");
  check(gate, "drop-source", { dragFeedback, dragCleared, before, after, firstLine, frame },
    dragFeedback && dragCleared && after.name === fileName && firstLine?.includes("取り込み 刀身 😀") && restored(frame));

  enter("download-source");
  const exact = await downloadSource(page, fileName, fileSource);
  check(gate, "download-source", exact, exact.identical);

  enter("no-op-history");
  const noUndo = await moveIdenticalComment(page);
  if (!noUndo.moved || !noUndo.ready || noUndo.revisionBefore !== noUndo.revisionAfter || noUndo.undo || noUndo.redo) {
    check(gate, "no-op-history", { noUndo }, false);
  }

  enter("edit-imported-source");
  const changedSource = fileSource.replace(".color(#40C080).emission(1.5)", ".color(#C663F0).emission(1.5)");
  const edited = await replaceInLine(page, fileSource, ".color(#40C080).emission(1.5)", ".color(#C663F0).emission(1.5)");
  const editedFrame = await frameState(page, { saveAs: "imported-edited", compareTo: "blade" });
  const editedSaved = await downloadSource(page, fileName, changedSource);
  check(gate, "edit-imported-source", { state: edited, frame: editedFrame, source: editedSaved },
    editedSaved.identical && changed(editedFrame));

  enter("no-op-history");
  await page.getByTestId("undo").click();
  const undo = await waitForEdit(page, edited.revision);
  const preserveRedo = await moveIdenticalComment(page);
  if (!preserveRedo.moved || !preserveRedo.ready || preserveRedo.revisionBefore !== preserveRedo.revisionAfter ||
      preserveRedo.undo || !preserveRedo.redo) {
    check(gate, "no-op-history", { noUndo, preserveRedo }, false);
  }
  await page.getByTestId("redo").click();
  const redo = await waitForEdit(page, undo.revision);
  const redoSource = await downloadSource(page, fileName, changedSource);
  const redoFrame = await frameState(page, { compareTo: "imported-edited" });
  check(gate, "no-op-history", { noUndo, preserveRedo, redo, redoSource, redoFrame },
    redoSource.identical && restored(redoFrame));

  enter("reject-invalid-file");
  const attempts = [];
  for (const attempt of [
    { name: "wrong-type.txt", bytes: Buffer.from("not a ScriptSaber file"), message: /\.scriptsaber/i },
    { name: "wrong-encoding.scriptsaber", bytes: Buffer.from([0xc3, 0x28, 0xff]), message: /utf.?8/i },
  ]) {
    const notice = page.getByTestId("file-notice");
    const previousNotice = await notice.textContent();
    await dragFile(page, attempt.name, attempt.bytes);
    await page.waitForFunction(previous => {
      const notice = document.querySelector('[data-testid="file-notice"]');
      return notice?.dataset.state === "error" && notice.textContent !== previous;
    }, previousNotice);
    const message = await notice.textContent();
    attempts.push({ file: attempt.name, message, expectedMessage: attempt.message.source,
      visible: await notice.isVisible(), matches: attempt.message.test(message),
      state: await editorState(page), frame: await frameState(page, { compareTo: "imported-edited" }) });
  }
  await capture("file-error.png");
  const unchanged = await downloadSource(page, fileName, changedSource);
  check(gate, "reject-invalid-file", { attempts, source: unchanged }, unchanged.identical && attempts.every(attempt =>
    attempt.visible && attempt.matches && attempt.state.name === fileName && attempt.state.revision === redo.revision && restored(attempt.frame)));
}

async function moveIdenticalComment(page) {
  await firstLineEnd(page);
  await page.keyboard.press("ArrowDown");
  const caretBefore = await selectionState(page);
  const stateBefore = await editorState(page);
  await page.keyboard.press("Alt+ArrowDown");
  await delay(400);
  const caretAfter = await selectionState(page);
  const stateAfter = await editorState(page);
  return {
    caretBefore, caretAfter, revisionBefore: stateBefore.revision, revisionAfter: stateAfter.revision,
    moved: caretBefore?.line === "// same" && caretAfter?.line === "// same" &&
      caretAfter.visibleLineIndex === caretBefore.visibleLineIndex + 1,
    ready: stateAfter.ready === "true",
    undo: await page.getByTestId("undo").isEnabled(), redo: await page.getByTestId("redo").isEnabled(),
  };
}

export async function runEditorScenarios(page, enter, gate, capture) {
  const [etched, blade] = await Promise.all(exampleFiles.map(file => readFile(file, "utf8")));
  await switchExamples(page, etched, blade, enter, gate, capture);
  await completeAndRepair(page, etched, enter, gate, capture);
  await editAndUseHistory(page, etched, enter, gate, capture);
  await composeJapanese(page, etched, enter, gate, capture);
  await testFiles(page, blade, enter, gate, capture);
}

async function firstLineEnd(page) {
  await sourceEditor(page).focus();
  await page.keyboard.press(process.platform === "darwin" ? "Meta+ArrowUp" : "Control+Home");
  await page.keyboard.press("End");
}

async function selectLastCharacter(page) {
  await firstLineEnd(page);
  await page.keyboard.press("Shift+ArrowLeft");
  return sourceEditor(page).evaluate(editor => {
    const context = editor.editContext;
    if (!context) return null;
    const { selectionStart, selectionEnd, text } = context;
    return {
      selectionStart, selectionEnd,
      selected: text.slice(Math.min(selectionStart, selectionEnd), Math.max(selectionStart, selectionEnd)),
    };
  });
}

export async function runEditContextScenario(page, gate, capture) {
  const source = await readFile(exampleFiles[0], "utf8");
  const originalLine = source.split(/\r\n|\r|\n/, 1)[0];
  const initial = await editorState(page);
  const content = sourceEditor(page);
  await firstLineEnd(page);
  const editContext = await content.evaluate(editor => typeof EditContext !== "undefined" && editor.editContext instanceof EditContext);
  if (!editContext) check(gate, "edit-context-surrogates", { editContext, initial }, false);

  const baseEmoji = "😀";
  const sameLowEmoji = String.fromCodePoint(0x1fa00);
  const sameHighEmoji = "😁";
  const expected = emoji => source.replace(originalLine, `${originalLine}${emoji}`);

  await page.keyboard.insertText(baseEmoji);
  const seeded = await waitForEdit(page, initial.revision);
  const directSelection = await selectLastCharacter(page);
  await page.keyboard.insertText(sameLowEmoji);
  const direct = await waitForEdit(page, seeded.revision);
  const directSource = await downloadSource(page, `${etchedId}.scriptsaber`, expected(sameLowEmoji));

  await page.getByTestId("undo").click();
  const undone = await waitForEdit(page, direct.revision);
  const undoSource = await downloadSource(page, `${etchedId}.scriptsaber`, expected(baseEmoji));
  const imeSelection = await selectLastCharacter(page);

  const cdp = await page.context().newCDPSession(page);
  try {
    await cdp.send("Input.imeSetComposition", { text: sameHighEmoji, selectionStart: 2, selectionEnd: 2 });
    await cdp.send("Input.insertText", { text: sameHighEmoji });
  } finally {
    await cdp.detach();
  }
  const committed = await waitForEdit(page, undone.revision);
  const line = await visibleSourceLine(page, /^\/\/ Etched Saber/);
  await capture("edit-context.png");
  const imeSource = await downloadSource(page, `${etchedId}.scriptsaber`, expected(sameHighEmoji));
  check(gate, "edit-context-surrogates", {
    editContext, initial, seeded, directSelection, direct, directSource, undone, undoSource, imeSelection, committed, line, imeSource,
  }, seeded.revision === initial.revision + 1 &&
    direct.revision === seeded.revision + 1 && committed.revision === undone.revision + 1 &&
    line === originalLine + sameHighEmoji && directSource.identical && undoSource.identical && imeSource.identical);
}
