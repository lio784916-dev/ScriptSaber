import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { readStepState, selectStop } from "./stepping-scenarios.mjs";
import { downloadSource, openExample, selectionState, sourceEditor, waitForEdit } from "./editor-actions.mjs";
import { dropPreviewSource, previewFrame, settlePreview } from "./preview-actions.mjs";

const etchedName = "etched-saber.scriptsaber";
const etchedFile = new URL("../../../../examples/etched-saber.scriptsaber", import.meta.url);
const originalPoint = "control1 at (-15.0mm, 8.0mm)";
const editedPoint = "control1 at (-12.0mm, 8.0mm)";
const guideFrame = "section-drag-guide-4";
const originalFrame = "section-drag-extruded-original";
const editedFrame = "section-drag-extruded-edited";

export const sectionDragScreenshots = {
  "section-drag-control-draft.png": null,
  "section-drag-control-extrusion.png": "preview-canvas",
  "section-drag-control-provenance.png": null,
};

export const sectionDragGates = {
  "section-drag-control-drag": "At stop 4 in Split, moving control1 X by +3 mm changes the draft contour, preserves the guide pixels, and commits only -15mm to -12mm; the extruded shape at stop 14 changes",
  "section-drag-control-history": "A single Undo and Redo each restore the exact downloaded bytes, 2D contour and later extrusion pixels",
  "section-drag-control-cancel": "Escape and pointercancel restore the committed contour; a one-pixel move leaves it unchanged, and all three preserve revision, source and available Redo",
  "section-drag-control-provenance": "A shared Y coordinate stays unchanged during a diagonal drag; a control with both coordinates locked stays fixed and explains its lock, highlights the argument and binding, and jumps to the binding",
  "section-drag-control-editor-race": "Typing while a control draft is displayed and stepping before pointer release preserve all typed text and add only the typing to Undo history",
  "section-drag-control-composition": "An attempted 2D drag and stop change during a live IME candidate preserve the source until confirmation; Undo restores the composition and prior source histories separately",
};

function check(gate, name, actual, passed) {
  gate(name, actual, passed);
  if (!passed) throw new Error(`Section drag scenario failed: ${name}`);
}

function control(page, role = "control1") {
  return page.locator(`[data-testid="section-control"][data-step="4"][data-role="${role}"]`);
}

function sectionSvg(page) {
  return page.getByTestId("section-2d-svg");
}

async function sectionState(page, role) {
  const step = await readStepState(page);
  const { handle, points } = await control(page, role).evaluate(node => {
    const svg = node.ownerSVGElement;
    const origin = svg.querySelector(".section-origin");
    const grid = [...svg.querySelectorAll(".section-grid line")]
      .filter(line => line.x1.baseVal.value === line.x2.baseVal.value);
    const scale = Math.abs(grid[1].x1.baseVal.value - grid[0].x1.baseVal.value) / 10;
    const contour = svg.querySelector(".section-contour");
    const points = Array.from(contour.points, point => [
      Number(((point.x - origin.cx.baseVal.value) / scale).toFixed(3)),
      Number(((origin.cy.baseVal.value - point.y) / scale).toFixed(3)),
    ]);
    return { points, handle: {
      label: node.getAttribute("aria-label"),
      editable: node.dataset.editable === "true",
      style: node.querySelector(".section-handle-dot") ? "dot" : "diamond",
    } };
  });
  return {
    revision: step.revision, displayedRevision: step.displayedRevision, stop: step.stop,
    mode: step.mode, contour: step.contour, points, handle,
    dragging: await sectionSvg(page).getAttribute("data-dragging") === "true",
    undo: await page.getByTestId("undo").isEnabled(),
    redo: await page.getByTestId("redo").isEnabled(),
  };
}

async function dragCoordinates(page, role, dxMm, dyMm) {
  return control(page, role).evaluate((node, { dxMm, dyMm }) => {
    const hit = node.querySelector(".section-handle-hit");
    const svg = hit.ownerSVGElement;
    const matrix = svg.getScreenCTM();
    const grid = [...svg.querySelectorAll(".section-grid line")]
      .filter(line => line.x1.baseVal.value === line.x2.baseVal.value);
    const scale = Math.abs(grid[1].x1.baseVal.value - grid[0].x1.baseVal.value) / 10;
    const cx = hit.cx.baseVal.value;
    const cy = hit.cy.baseVal.value;
    const from = new DOMPoint(cx, cy).matrixTransform(matrix);
    const to = new DOMPoint(cx + scale * dxMm, cy - scale * dyMm).matrixTransform(matrix);
    return { from: { x: from.x, y: from.y }, to: { x: to.x, y: to.y } };
  }, { dxMm, dyMm });
}

async function mouseDrag(page, { role, dx = 3, dy = 0, underThreshold = false }, whileDown) {
  const { from, to } = await dragCoordinates(page, role, dx, dy);
  let snapping = false;
  const releaseSnap = async () => {
    if (!snapping) return;
    snapping = false;
    await page.keyboard.up("Shift");
  };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  try {
    if (!underThreshold) {
      await page.keyboard.down("Shift");
      snapping = true;
    }
    await page.mouse.move(underThreshold ? from.x + 1 : to.x, underThreshold ? from.y : to.y);
    return await whileDown?.(releaseSnap);
  } finally {
    try {
      await page.mouse.up();
    } finally {
      await releaseSnap();
    }
  }
}

async function waitForPoint(page, label) {
  await page.getByTestId("section-control").and(page.locator(`[aria-label="${label}"]`))
    .waitFor({ state: "visible" });
  await settlePreview(page);
}

function sameFrame(frame) {
  return frame.foregroundPixels >= 250 && frame.comparison?.sameSize === true && frame.comparison.changedPixels === 0;
}

function sameSection(actual, expected) {
  return actual.handle.label === expected.handle.label && sameContour(actual, expected) && !actual.dragging;
}

function sameContour(actual, expected) {
  // SVG samples are rounded in pixels. A notice can change the SVG's vertical origin.
  const toleranceMm = 0.01;
  return actual.contour === expected.contour && actual.points.length > 0 &&
    actual.points.length === expected.points.length && actual.points.every(([x, y], index) => {
      const [expectedX, expectedY] = expected.points[index];
      return Math.abs(x - expectedX) <= toleranceMm && Math.abs(y - expectedY) <= toleranceMm;
    });
}

async function touchCancel(page) {
  const { from, to } = await dragCoordinates(page, "control1", 3, 0);
  const session = await page.context().newCDPSession(page);
  const observed = await sectionSvg(page).evaluateHandle(svg => {
    const observation = { event: null };
    svg.addEventListener("pointercancel", event => {
      observation.event = { trusted: event.isTrusted, type: event.pointerType };
    }, { once: true });
    return observation;
  });
  try {
    await session.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [from] });
    await session.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [to], modifiers: 8 });
    await waitForPoint(page, editedPoint);
    const draft = await sectionState(page);
    await session.send("Input.dispatchTouchEvent", { type: "touchCancel", touchPoints: [] });
    return { draft, ...(await observed.jsonValue()) };
  } finally {
    await observed.dispose();
    await session.detach();
  }
}

async function testDragHistory(page, etched, enter, gate, capture) {
  enter("section-drag-control-drag");
  await page.getByTestId("preview-mode-split").click();
  await selectStop(page, 14);
  const original3d = await previewFrame(page, { saveAs: originalFrame });
  await selectStop(page, 4);
  const before = await sectionState(page);
  const originalGuide = await previewFrame(page, { saveAs: guideFrame });
  const edited = etched.replace("control1 = (-15mm, 8mm)", "control1 = (-12mm, 8mm)");
  const draft = await mouseDrag(page, {}, async () => {
    await waitForPoint(page, editedPoint);
    const section = await sectionState(page);
    const guide = await previewFrame(page, { compareTo: guideFrame });
    await capture("section-drag-control-draft.png");
    return { section, guide };
  });
  const committed = await waitForEdit(page, before.revision);
  const committed2d = await sectionState(page);
  const committedBytes = await downloadSource(page, etchedName, edited);
  await selectStop(page, 14);
  const committed3d = await previewFrame(page, { saveAs: editedFrame, compareTo: originalFrame });
  await capture("section-drag-control-extrusion.png");
  check(gate, "section-drag-control-drag", { before, original3d, originalGuide, draft, committed2d, committedBytes, committed3d },
    before.mode === "split" && !before.undo && !before.redo && before.handle.label === originalPoint &&
    draft.section.dragging && draft.section.revision === before.revision && !draft.section.undo &&
    draft.section.handle.label === editedPoint && !sameContour(draft.section, before) && sameFrame(draft.guide) &&
    committed.revision > before.revision && committed2d.handle.label === editedPoint &&
    sameContour(committed2d, draft.section) && committedBytes.identical &&
    original3d.foregroundPixels >= 250 && committed3d.foregroundPixels >= 250 &&
    committed3d.comparison?.sameSize === true && committed3d.comparison.changedPixels > 0);

  enter("section-drag-control-history");
  await page.getByTestId("undo").click();
  const { revision: undoRevision } = await waitForEdit(page, committed.revision);
  await settlePreview(page);
  const undo3d = await previewFrame(page, { compareTo: originalFrame });
  await selectStop(page, 4);
  const undo2d = await sectionState(page);
  const undoBytes = await downloadSource(page, etchedName, etched);

  enter("section-drag-control-cancel");
  const escapeDraft = await mouseDrag(page, {}, async () => {
    await waitForPoint(page, editedPoint);
    const state = await sectionState(page);
    await page.keyboard.press("Escape");
    return state;
  });
  await waitForPoint(page, originalPoint);
  const escape = await sectionState(page);
  const touch = await touchCancel(page);
  await waitForPoint(page, originalPoint);
  const pointerCancel = await sectionState(page);
  const thresholdDraft = await mouseDrag(page, { underThreshold: true }, async () => {
    await settlePreview(page);
    return sectionState(page);
  });
  await page.locator('[data-testid="section-2d-svg"][data-dragging="true"]').waitFor({ state: "hidden" });
  await settlePreview(page);
  const threshold = await sectionState(page);
  const cancelGuide = await previewFrame(page, { compareTo: guideFrame });
  const cancelBytes = await downloadSource(page, etchedName, etched);
  check(gate, "section-drag-control-cancel", { escapeDraft, escape, touch, pointerCancel, thresholdDraft, threshold, cancelGuide, cancelBytes },
    escapeDraft.dragging && touch.draft.dragging && touch.event?.trusted && touch.event.type === "touch" &&
    escapeDraft.handle.label === editedPoint && touch.draft.handle.label === editedPoint &&
    sameSection(thresholdDraft, before) &&
    [escape, pointerCancel, threshold].every(state =>
      state.revision === undoRevision && state.displayedRevision === undoRevision && !state.undo && state.redo &&
      sameSection(state, before)) &&
    sameFrame(cancelGuide) && cancelBytes.identical);

  enter("section-drag-control-history");
  await page.getByTestId("redo").click();
  await waitForEdit(page, undoRevision);
  const redo2d = await sectionState(page);
  const redoBytes = await downloadSource(page, etchedName, edited);
  await selectStop(page, 14);
  const redo3d = await previewFrame(page, { compareTo: editedFrame });
  check(gate, "section-drag-control-history", { undo2d, undo3d, undoBytes, redo2d, redo3d, redoBytes },
    !undo2d.undo && undo2d.redo && undoBytes.identical && sameSection(undo2d, before) && sameFrame(undo3d) &&
    redo2d.undo && !redo2d.redo && redoBytes.identical && sameSection(redo2d, committed2d) && sameFrame(redo3d));
}

async function testControlProvenance(page, etched, enter, gate, capture) {
  enter("section-drag-control-provenance");
  const name = "section-provenance.scriptsaber";
  const binding = "let sharedY = 8mm";
  const argument = "(10mm + 5mm, sharedY)";
  const source = etched.replace("blade {", `${binding}\n\nblade {`)
    .replace("(-15mm, 8mm)", "(-15mm, sharedY)")
    .replace("(15mm, 8mm)", argument);
  const edited = source.replace("(-15mm, sharedY)", "(-12mm, sharedY)");
  await dropPreviewSource(page, name, source);
  await page.getByTestId("preview-mode-2d").click();
  await selectStop(page, 4);
  const before = await sectionState(page);
  const notice = page.getByTestId("section-2d-notice");
  const singleAxis = await mouseDrag(page, { dy: -3 }, async () => {
    await waitForPoint(page, editedPoint);
    return { state: await sectionState(page), notice: await notice.innerText() };
  });
  await waitForEdit(page, before.revision);
  const editable = await sectionState(page);
  const preLocked = await sectionState(page, "control2");
  const locked = await mouseDrag(page, { role: "control2", dx: -3, dy: -3 }, async () => {
    await settlePreview(page);
    return sectionState(page, "control2");
  });
  const explanation = await notice.innerText();
  const bindingLine = source.slice(0, source.indexOf(binding)).split("\n").length;
  const scroller = page.getByTestId("source-editor").locator(".cm-scroller");
  await scroller.evaluate((node, line) => {
    const lineHeight = node.querySelector(".cm-line").getBoundingClientRect().height;
    node.scrollTop = Math.max(0, (line - 5) * lineHeight);
  }, bindingLine);
  await settlePreview(page);
  const highlights = await sourceEditor(page).locator(".cm-line").evaluateAll(lines => lines.flatMap(line => {
    const text = [...line.querySelectorAll(".cm-provenance-highlight")].map(span => span.textContent).join("");
    return text ? [text] : [];
  }));
  await capture("section-drag-control-provenance.png");
  await page.getByTestId("section-2d-jump").click();
  const jumped = await selectionState(page);
  const after = await sectionState(page, "control2");
  const bytes = await downloadSource(page, name, edited);
  check(gate, "section-drag-control-provenance", { before, singleAxis, editable, preLocked, locked, explanation, highlights, jumped, after, bytes },
    before.handle.editable && singleAxis.state.dragging && singleAxis.state.handle.label === editedPoint &&
    singleAxis.notice.includes("only X is directly editable") && singleAxis.notice.includes("shared binding") &&
    editable.revision > before.revision && editable.handle.label === editedPoint &&
    !locked.handle.editable && locked.handle.style === "diamond" && locked.handle.label === "control2 at (15.0mm, 8.0mm)" &&
    sameSection(locked, preLocked) && sameSection(after, preLocked) && after.revision === editable.revision &&
    explanation.includes("both coordinates") && explanation.includes("shared binding") &&
    highlights.includes(argument) && highlights.includes("sharedY") && jumped?.focused &&
    jumped.line === binding && jumped.column === 5 && bytes.identical);
}

async function goToFirstLineEnd(page) {
  await sourceEditor(page).focus();
  await page.keyboard.press(process.platform === "darwin" ? "Meta+ArrowUp" : "Control+Home");
  await page.keyboard.press("End");
}

async function testEditorConcurrency(page, etched, enter, gate) {
  enter("section-drag-control-editor-race");
  await openExample(page, "etched-saber");
  await page.getByTestId("preview-mode-2d").click();
  await selectStop(page, 4);
  const before = await sectionState(page);
  await goToFirstLineEnd(page);
  const typedText = " xyz";
  const firstNewline = etched.indexOf("\n");
  const typedSource = etched.slice(0, firstNewline) + typedText + etched.slice(firstNewline);
  const interrupted = await mouseDrag(page, {}, async releaseSnap => {
    await waitForPoint(page, editedPoint);
    const draft = await sectionState(page);
    await releaseSnap();
    await page.keyboard.type(typedText);
    await waitForEdit(page, before.revision);
    await selectStop(page, 6);
    return { draft, step: await readStepState(page) };
  });
  await selectStop(page, 4);
  const typed = await sectionState(page);
  const typedBytes = await downloadSource(page, etchedName, typedSource);
  enter("section-drag-control-composition");
  await goToFirstLineEnd(page);
  const candidateText = " とう";
  const committedText = " 刀身";
  const session = await page.context().newCDPSession(page);
  const step = page.getByTestId("step-select");
  let composing;
  try {
    await session.send("Input.imeSetComposition", {
      text: candidateText, selectionStart: candidateText.length, selectionEnd: candidateText.length,
    });
    await page.getByTestId("studio-app").and(page.locator('[data-ready="loading"]')).waitFor();
    const disabled = { step: await step.isDisabled(), control: await control(page).getAttribute("aria-disabled") };
    await mouseDrag(page, {});
    await page.getByTestId("step-next").click({ force: true });
    await settlePreview(page);
    composing = { disabled, section: await sectionState(page), caret: await selectionState(page),
      ready: await page.getByTestId("studio-app").getAttribute("data-ready") };
    await session.send("Input.insertText", { text: committedText });
  } finally {
    await session.detach();
  }
  const composed = await waitForEdit(page, typed.revision);
  const originalFirstLine = etched.slice(0, firstNewline);
  const composedSource = `${originalFirstLine}${typedText}${committedText}${etched.slice(firstNewline)}`;
  const composedBytes = await downloadSource(page, etchedName, composedSource);
  const restoredControl = await sectionState(page);
  await page.getByTestId("undo").click();
  let { revision } = await waitForEdit(page, composed.revision);
  const undoComposition = await downloadSource(page, etchedName, typedSource);
  const expectedUndoHashes = Array.from({ length: typedText.length }, (_, length) => createHash("sha256")
    .update(`${originalFirstLine}${typedText.slice(0, length)}${etched.slice(firstNewline)}`).digest("hex"));
  const undoneTyping = [];
  for (let undo = 0; undo < typedText.length && await page.getByTestId("undo").isEnabled(); undo += 1) {
    await page.getByTestId("undo").click();
    ({ revision } = await waitForEdit(page, revision));
    const bytes = await downloadSource(page, etchedName, etched);
    undoneTyping.push({ bytes, prefixLength: expectedUndoHashes.indexOf(bytes.sha256) });
  }
  const final = await sectionState(page);
  check(gate, "section-drag-control-composition",
    { composing, composed, composedBytes, restoredControl, undoComposition },
    composing.disabled.step && composing.disabled.control === "true" && composing.ready === "loading" &&
    composing.section.stop === typed.stop && composing.section.revision === typed.revision && sameSection(composing.section, typed) &&
    composing.caret?.focused && composing.caret.line === `${originalFirstLine}${typedText}${candidateText}` &&
    composed.revision > typed.revision && composedBytes.identical && restoredControl.handle.editable &&
    sameSection(restoredControl, before) && undoComposition.identical);
  check(gate, "section-drag-control-editor-race", { before, interrupted, typed, typedBytes, undoneTyping, final },
    !before.undo && interrupted.draft.dragging && interrupted.draft.handle.label === editedPoint &&
    interrupted.step.stop === 6 && typed.revision > before.revision && typed.undo && !typed.redo &&
    typed.revision === typed.displayedRevision && sameSection(typed, before) && typedBytes.identical &&
    undoneTyping.every(({ prefixLength }, index) => prefixLength >= 0 &&
      (index === 0 || prefixLength < undoneTyping[index - 1].prefixLength)) &&
    undoneTyping.at(-1)?.bytes.identical && !final.undo && final.redo && sameSection(final, before));
}

export async function runSectionDragScenarios(page, enter, gate, capture) {
  const etched = await readFile(etchedFile, "utf8");
  await openExample(page, "compact-prism-core");
  await openExample(page, "etched-saber");
  await page.getByTestId("preview-reset-view").click();
  await testDragHistory(page, etched, enter, gate, capture);
  await testControlProvenance(page, etched, enter, gate, capture);
  await testEditorConcurrency(page, etched, enter, gate);
  await openExample(page, "compact-prism-core");
  await openExample(page, "etched-saber");
}
