import { readFile } from "node:fs/promises";
import { dragFile, replaceInLine } from "./editor-actions.mjs";
import { dragPreview, nextPreviewFrame, previewFrame, settlePreview } from "./preview-actions.mjs";

export const steppingScreenshots = {
  "stepping-open-section.png": "section-2d-pane",
  "stepping-closed-section.png": "section-2d-pane",
  "stepping-split.png": "preview-pane",
  "stepping-guide-present.png": "preview-canvas",
  "stepping-guide-deleted.png": "preview-canvas",
  "stepping-stale.png": "preview-pane",
};

export const steppingGates = {
  "stepping-views": "Etched Saber shows the guide at stops 1–2, auto 2D with an open then closed contour at 3–6, auto 3D extrusion at 7, and the guide alongside the open contour in Split at 4",
  "stepping-guide-camera": "Deleting the guide removes one box per hand and changes at least 250 pixels with identical camera angle, center and magnification",
  "stepping-stale-recovery": "An early error preserves the older Split geometry and blocks control dragging; browsing an older stop preserves the live stop request, which recovers with the original geometry and editable controls after the error is corrected",
};

const etchedFile = new URL("../../../../examples/design/etched-saber.scriptsaber", import.meta.url);

export function readStepState(page) {
  return page.getByTestId("studio-app").evaluate(app => {
    const byTestId = id => app.querySelector('[data-testid="' + id + '"]');
    const visible = element => element.getClientRects().length > 0;
    const select = byTestId("step-select");
    const section = byTestId("section-2d-svg");
    const contour = section.querySelector(".section-contour, .section-contour-point");
    const banner = byTestId("stale-banner");
    const stats = app.querySelector("#geometry-stats").textContent;
    const count = unit => Number(stats.match(new RegExp("([\\d,]+) " + unit))?.[1].replaceAll(",", ""));
    return {
      revision: Number(app.dataset.revision),
      displayedRevision: Number(app.dataset.displayedRevision),
      stop: Number(app.dataset.stop),
      stale: app.dataset.stale === "true",
      mode: app.querySelector("#preview-stage").dataset.viewMode,
      canvasVisible: visible(byTestId("preview-canvas")),
      sectionVisible: visible(byTestId("section-2d-pane")),
      sectionState: section.dataset.sectionState,
      contour: contour?.localName ?? null,
      contourPoints: contour?.getAttribute("points") ?? null,
      selectedStop: Number(select.value),
      operation: select.selectedOptions[0]?.textContent.split(" · ")[1] ?? null,
      meshCount: count("mesh"),
      triangleCount: count("triangle"),
      banner: visible(banner) ? banner.textContent : null,
    };
  });
}

async function waitForStop(page, stop) {
  await page.waitForFunction(expected => {
    const app = document.querySelector('[data-testid="studio-app"]');
    return app?.dataset.ready === "true" && Number(app.dataset.stop) === expected;
  }, stop);
  await settlePreview(page);
  return readStepState(page);
}

export async function selectStop(page, stop) {
  await page.getByTestId("step-select").selectOption(String(stop));
  return waitForStop(page, stop);
}

async function clickStop(page, button, stop) {
  await page.getByTestId("step-" + button).click();
  return waitForStop(page, stop);
}

async function selectMode(page, mode) {
  await page.getByTestId("preview-mode-" + mode).click();
  await settlePreview(page);
  return readStepState(page);
}

function viewIs(state, stop, mode, sectionState, contour) {
  return state.stop === stop && state.selectedStop === stop && state.mode === mode &&
    state.canvasVisible === (mode !== "2d") && state.sectionVisible === (mode !== "3d") &&
    state.sectionState === sectionState && state.contour === contour;
}

function guideOnly(state) {
  return state.meshCount === 2 && state.triangleCount === 24;
}

async function runStepViews(page, enter, gate, capture) {
  enter("stepping-views");
  const initial = await clickStop(page, "first", 0);
  const guideBox = await clickStop(page, "next", 1);
  const boxFrame = await previewFrame(page);
  const guideMoved = await clickStop(page, "next", 2);
  const movedFrame = await previewFrame(page);
  const path = await clickStop(page, "next", 3);
  const cubic = await clickStop(page, "next", 4);
  if (cubic.sectionVisible) await capture("stepping-open-section.png");
  const open = await clickStop(page, "next", 5);
  const closed = await clickStop(page, "next", 6);
  if (closed.sectionVisible) await capture("stepping-closed-section.png");
  const extrusion = await clickStop(page, "next", 7);
  const extrusionFrame = await previewFrame(page);

  await selectStop(page, 4);
  const split = await selectMode(page, "split");
  const splitFrame = await previewFrame(page);
  await capture("stepping-split.png");

  gate("stepping-views", {
    initial, guideBox, boxFrame, guideMoved, movedFrame, path, cubic, open, closed,
    extrusion, extrusionFrame, split, splitFrame,
  }, viewIs(initial, 0, "3d", "empty", null) && initial.meshCount === 0 &&
    viewIs(guideBox, 1, "3d", "empty", null) && guideOnly(guideBox) && guideBox.operation === "blade.guide.box" &&
    viewIs(guideMoved, 2, "3d", "empty", null) && guideOnly(guideMoved) && guideMoved.operation === "blade.guide.move" &&
    boxFrame.foregroundPixels >= 250 && movedFrame.foregroundPixels >= 250 && boxFrame.hash !== movedFrame.hash &&
    viewIs(path, 3, "2d", "open", "circle") && viewIs(cubic, 4, "2d", "open", "polyline") &&
    viewIs(open, 5, "2d", "open", "polyline") && viewIs(closed, 6, "2d", "closed", "polygon") &&
    extrusion.stop === 7 && extrusion.selectedStop === 7 && extrusion.mode === "3d" &&
    extrusion.canvasVisible && !extrusion.sectionVisible && extrusion.operation?.endsWith(".extrude") &&
    extrusion.meshCount === 4 && extrusion.triangleCount > split.triangleCount &&
    extrusionFrame.foregroundPixels >= 250 && viewIs(split, 4, "split", "open", "polyline") &&
    guideOnly(split) && splitFrame.foregroundPixels >= 250);
}

function framing(frame) {
  if (!frame.projection?.scale) return null;
  const { scale, fit, zoom, models } = frame.projection;
  // Each mesh of a hand uses the same matrix, so ignore repeated matrices when a mesh disappears.
  const hands = [...new Set(models.map(model => JSON.stringify(model)))].map(model => JSON.parse(model));
  return { scale, fit, zoom, hands, width: frame.width, height: frame.height };
}

function equal(actual, expected) {
  return JSON.stringify(actual) === JSON.stringify(expected);
}

async function runGuideComparison(page, enter, gate, capture) {
  enter("stepping-guide-camera");
  await selectMode(page, "3d");
  const present = await selectStop(page, 13);
  const defaultFrame = await previewFrame(page, { measureProjection: true });
  await dragPreview(page, 43, 22);
  await page.getByTestId("preview-canvas").hover();
  const rotated = await previewFrame(page);
  await page.mouse.wheel(0, -100);
  const before = await nextPreviewFrame(page, rotated, { measureProjection: true, saveAs: "stepping-guide" });
  await capture("stepping-guide-present.png");
  const deleted = await clickStop(page, "next", 14);
  const after = await previewFrame(page, { measureProjection: true, compareTo: "stepping-guide" });
  await capture("stepping-guide-deleted.png");
  await clickStop(page, "prev", 13);
  const restored = await previewFrame(page, { compareTo: "stepping-guide" });

  const beforeFraming = framing(before);
  const afterFraming = framing(after);
  gate("stepping-guide-camera", { present, deleted, beforeFraming, afterFraming, before, after, restored },
    present.mode === "3d" && deleted.mode === "3d" && deleted.operation === "blade.guide.delete" &&
    present.meshCount - deleted.meshCount === 2 && present.triangleCount - deleted.triangleCount === 24 &&
    beforeFraming?.hands.length === 2 && beforeFraming.zoom > 1 &&
    !equal(beforeFraming.hands, framing(defaultFrame)?.hands) && equal(beforeFraming, afterFraming) &&
    before.foregroundPixels >= 250 && after.foregroundPixels >= 250 &&
    after.comparison?.sameSize && after.comparison.changedPixels >= 250 &&
    restored.comparison?.sameSize && restored.comparison.changedPixels === 0);
}

function control1(page) {
  return page.getByTestId("section-control").and(page.locator('[data-step="4"][data-role="control1"]'));
}

function controlState(page) {
  return control1(page).evaluate(handle => ({
    label: handle.getAttribute("aria-label"),
    editable: handle.dataset.editable === "true",
    visible: handle.getClientRects().length > 0,
  }));
}

async function probeControlDrag(page, whileDown) {
  const hit = control1(page).locator(".section-handle-hit");
  const svg = page.getByTestId("section-2d-svg");
  await hit.scrollIntoViewIfNeeded();
  const box = await hit.boundingBox();
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  try {
    await whileDown(svg, x, y);
    return await svg.evaluate(element => ({
      captured: element.hasPointerCapture(1),
      dragging: element.dataset.dragging === "true",
    }));
  } finally {
    await page.mouse.up();
  }
}

async function runStaleRecovery(page, enter, gate, capture) {
  enter("stepping-stale-recovery");
  await selectStop(page, 4);
  const original = await selectMode(page, "split");
  const editable = await controlState(page);
  const originalFrame = await previewFrame(page, { measureProjection: true, saveAs: "stepping-live-section" });
  const source = await readFile(etchedFile, "utf8");
  // A rejected document must preserve the manual mode and the live stop request through the next edit.
  await dragFile(page, "invalid.scriptsaber", Buffer.from([0xff]));
  await page.getByTestId("file-notice").filter({ hasText: /UTF-8/ }).waitFor();
  const afterRejectedFile = await readStepState(page);
  const valid = "let grain";
  const invalid = "??? grain";
  await replaceInLine(page, source, valid, invalid);
  await settlePreview(page);
  const stale = await readStepState(page);
  const readonly = await controlState(page);
  const staleFrame = await previewFrame(page, { measureProjection: true });
  const attempt = await probeControlDrag(page, async (_svg, x, y) => {
    await page.mouse.move(x + 24, y, { steps: 3 });
    await settlePreview(page);
  });
  const afterAttempt = await readStepState(page);
  const attemptedControl = await controlState(page);
  const notice = page.getByTestId("section-2d-notice");
  const readonlyReason = await notice.isVisible() ? await notice.textContent() : null;
  await capture("stepping-stale.png");

  const oldStop = await selectStop(page, 6);
  const oldControl = await controlState(page);
  await replaceInLine(page, source.replace(valid, invalid), invalid, valid);
  await settlePreview(page);
  const recovered = await readStepState(page);
  const recoveredControl = await controlState(page);
  const recoveredFrame = await previewFrame(page, { compareTo: "stepping-live-section" });
  const recoveredDrag = await probeControlDrag(page, async (_svg, x, y) => {
    await page.mouse.move(x + 24, y, { steps: 3 });
    await page.waitForFunction(base => {
      const app = document.querySelector('[data-testid="studio-app"]');
      return Number(app.dataset.displayedRevision) > base && Number(app.dataset.revision) === base;
    }, recovered.revision);
  });

  gate("stepping-stale-recovery", {
    original, editable, originalFrame, afterRejectedFile, stale, readonly, staleFrame, attempt, afterAttempt,
    attemptedControl, readonlyReason, oldStop, oldControl, recovered, recoveredControl, recoveredFrame, recoveredDrag,
  }, equal(afterRejectedFile, original) && !original.stale && original.displayedRevision === original.revision && editable.editable && editable.visible &&
    viewIs(stale, 4, "split", "open", "polyline") && stale.stale && stale.revision > original.revision &&
    stale.displayedRevision === original.revision && stale.banner?.includes("r" + original.revision + " · stop 4/") &&
    guideOnly(original) && guideOnly(stale) && originalFrame.foregroundPixels >= 250 &&
    staleFrame.foregroundPixels >= 250 && equal(framing(staleFrame)?.hands, framing(originalFrame)?.hands) &&
    readonly.visible && !readonly.editable && readonly.label === editable.label &&
    !attempt.captured && !attempt.dragging && equal(attemptedControl, readonly) &&
    viewIs(afterAttempt, 4, "split", "open", "polyline") && afterAttempt.stale &&
    afterAttempt.revision === stale.revision && afterAttempt.displayedRevision === stale.displayedRevision &&
    readonlyReason?.includes("an older revision is displayed") &&
    viewIs(oldStop, 6, "split", "closed", "polygon") && oldStop.stale && oldStop.revision === stale.revision &&
    oldStop.displayedRevision === stale.displayedRevision && oldStop.banner?.includes("stop 6/") &&
    equal(oldControl, readonly) && viewIs(recovered, 4, "split", "open", "polyline") &&
    !recovered.stale && recovered.banner === null && recovered.revision > oldStop.revision &&
    recovered.displayedRevision === recovered.revision && equal(recoveredControl, editable) &&
    recoveredDrag.captured && recoveredDrag.dragging &&
    guideOnly(recovered) && recovered.contourPoints === original.contourPoints &&
    recoveredFrame.comparison?.sameSize && recoveredFrame.comparison.changedPixels === 0);
}

export async function runSteppingScenarios(page, enter, gate, capture) {
  await runStepViews(page, enter, gate, capture);
  await runGuideComparison(page, enter, gate, capture);
  await runStaleRecovery(page, enter, gate, capture);
}
