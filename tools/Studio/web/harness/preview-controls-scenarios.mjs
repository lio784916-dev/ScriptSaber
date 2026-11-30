import { readFile } from "node:fs/promises";
import { openExample } from "./editor-actions.mjs";
import {
  dragPreview, dropPreviewSource, fractionRegion, nextPreviewFrame, previewFrame, settlePreview,
} from "./preview-actions.mjs";

export const previewScreenshots = {
  "preview-horizontal-drag.png": "preview-canvas",
  "preview-vertical-drag.png": "preview-canvas",
  "preview-wheel-zoom.png": "preview-canvas",
  "preview-camera-reset.png": "preview-canvas",
  "preview-right-speed.png": "preview-canvas",
  "preview-left-speed.png": "preview-canvas",
  "preview-left-hidden.png": "preview-canvas",
  "preview-left-pose.png": "preview-canvas",
  "preview-switch-file.png": "preview-canvas",
  "preview-switch-refit.png": "preview-canvas",
  "preview-mobile-drawer.png": "preview-pane",
};

export const previewGates = {
  "preview-horizontal-drag": "Dragging captures the pointer, visibly spins both sabers around their fixed local Z axes and releases the pointer",
  "preview-vertical-drag": "Vertical drag visibly pitches the pair around the screen's horizontal axis",
  "preview-wheel-zoom": "Wheel zoom enlarges the sabers and preserves document and editor scroll positions",
  "preview-camera-reset": "Camera Reset exactly restores the initial Etched Saber framebuffer",
  "preview-independent-speed": "Studio starts at 0/8 m/s with on frame enabled, and at least 80% of each blade band turns from dark blue to bright cyan with its own speed at the original framing",
  "preview-frame-toggle": "At positive speeds, disabling on frame exactly restores the enabled zero-speed colors, and reenabling at 0/8 restores the startup pixels",
  "preview-pose-visibility": "Hiding only the left hand removes its silhouette and preserves the right hand's pixels",
  "preview-pose-position-rotation": "Changing the left position and rotation independently changes its pixels and matrix while preserving the right hand's pixels",
  "preview-pose-reset": "Left Reset restores its original pixels and pose while a nondefault right-hand pose persists",
  "preview-pose-input-range": "Out-of-range pose coordinates restore their previous values on commit, including while focused, and a valid draft survives a scene refresh",
  "preview-mobile-drawer": "At 390 × 844 the closed and open controls have no horizontal overflow and the open pose fields are reachable",
  "preview-dynamic-buffer-uploads": "No vertex or index buffer writes during camera, speed, frame and pose changes, including both Reset controls",
  "preview-document-switch": "Opening an example and a differently sized dropped file preserves camera angle, center, zoom, projected metres, hand settings, and either on frame state",
  "preview-explicit-refit": "Explicit camera Reset fits the dropped geometry and resets camera orientation and zoom while preserving hand/frame conditions",
  "preview-distant-refit": "A single saber still fits with the same silhouette and colors after a 1,000,000 m translation and explicit camera Reset",
};

function changed(frame, threshold = 250) {
  return frame.comparison?.sameSize && frame.comparison.changedPixels >= threshold;
}

function restored(frame) {
  return frame.comparison?.sameSize && frame.comparison.changedPixels === 0;
}

function equal(a, b) {
  return JSON.stringify(a) === JSON.stringify(b);
}

function zoomedProjection(frame) {
  const projection = frame.projection;
  if (!projection?.fit || !projection.scale) return null;
  const { scale, fit, zoom, models } = projection;
  // Model translations are in view space relative to the camera pivot. With a fixed
  // hand pose, these locate the pivot relative to each visible hand.
  const centersRelativeToHands = models.map(model => model.slice(12, 15).map(value => -value));
  return {
    centersRelativeToHands, zoom, models,
    pixelsPerMetre: [fit[0] * frame.width * zoom / (2 * scale), fit[1] * frame.height * zoom / (2 * scale)],
  };
}

async function scrollPositions(page) {
  return page.evaluate(() => ({
    page: [window.scrollX, window.scrollY],
    editor: [
      document.querySelector(".cm-scroller").scrollLeft,
      document.querySelector(".cm-scroller").scrollTop,
    ],
  }));
}

async function wheelPreview(page, deltaY) {
  await page.getByTestId("preview-canvas").hover();
  const before = await scrollPositions(page);
  await page.mouse.wheel(0, deltaY);
  return before;
}

async function runCamera(page, enter, gate, capture) {
  const canvas = page.getByTestId("preview-canvas");
  const reset = page.getByTestId("preview-reset-view");
  const projection = { measureProjection: true };
  enter("preview-horizontal-drag");
  await reset.click();
  const initial = await previewFrame(page, { ...projection, saveAs: "camera-initial" });
  const during = await dragPreview(page, 73, 0);
  const horizontal = await nextPreviewFrame(page, initial, { ...projection, saveAs: "camera-horizontal", compareTo: "camera-initial" });
  const released = await canvas.evaluate(element => ({
    captured: element.hasPointerCapture(1), dragging: element.dataset.dragging ?? null,
  }));
  await capture("preview-horizontal-drag.png");
  const initialModels = initial.projection?.models ?? [];
  const horizontalModels = horizontal.projection?.models ?? [];
  gate("preview-horizontal-drag", { during, released, initial, horizontal },
    during.captured && during.dragging === "true" && !released.captured && released.dragging !== "true" &&
    changed(horizontal) && initialModels.length === 2 && horizontalModels.length === 2 &&
    horizontalModels.every((model, i) => !equal(model, initialModels[i]) &&
      equal(model.slice(8), initialModels[i].slice(8))));

  enter("preview-vertical-drag");
  await dragPreview(page, 0, 66);
  const vertical = await nextPreviewFrame(page, horizontal, { ...projection, saveAs: "camera-vertical", compareTo: "camera-horizontal" });
  await capture("preview-vertical-drag.png");
  const verticalModels = vertical.projection?.models ?? [];
  gate("preview-vertical-drag", vertical,
    changed(vertical) && verticalModels.length === horizontalModels.length && verticalModels.length === 2 &&
    verticalModels.every((model, i) => Math.abs(model[9] - horizontalModels[i][9]) >= 0.1 &&
      Math.abs(model[8] - horizontalModels[i][8]) < 1e-5));

  enter("preview-wheel-zoom");
  const scrollBefore = await wheelPreview(page, -160);
  const zoomed = await nextPreviewFrame(page, vertical, { ...projection, compareTo: "camera-vertical" });
  const scrollAfter = await scrollPositions(page);
  await capture("preview-wheel-zoom.png");
  gate("preview-wheel-zoom", { zoomed, scrollBefore, scrollAfter },
    changed(zoomed) && zoomed.foregroundPixels > vertical.foregroundPixels * 1.08 &&
    zoomed.projection?.zoom > vertical.projection?.zoom && equal(scrollBefore, scrollAfter));

  enter("preview-camera-reset");
  await reset.click();
  const resetFrame = await nextPreviewFrame(page, zoomed, { ...projection, compareTo: "camera-initial" });
  await capture("preview-camera-reset.png");
  gate("preview-camera-reset", resetFrame, restored(resetFrame) && equal(resetFrame.projection, initial.projection));
  return Object.fromEntries(Object.entries({ initial, horizontal, vertical, zoomed, resetFrame })
    .map(([name, frame]) => [`camera-${name}`, frame.uploads]));
}

async function inputSpeedBurst(page, left, right) {
  await page.evaluate(({ left, right }) => {
    const leftSlider = document.querySelector('[data-testid="speed-left-input"]');
    const rightSlider = document.querySelector('[data-testid="speed-right-input"]');
    function input(slider, value) {
      slider.value = String(value);
      slider.dispatchEvent(new Event("input", { bubbles: true }));
    }
    for (let i = 1; i <= 12; i += 1) {
      input(leftSlider, i);
      input(rightSlider, 12 - i);
    }
    input(leftSlider, left);
    input(rightSlider, right);
  }, { left, right });
}

async function speeds(page) {
  return page.evaluate(() => ["left", "right"].map(side => ({
    input: document.querySelector(`[data-testid="speed-${side}-input"]`).valueAsNumber,
    label: document.querySelector(`[data-testid="speed-${side}-value"]`).textContent,
  })));
}

const bladeBands = [
  ["tip", 0.025, 0.28],
  ["middle", 0.28, 0.54],
  ["base", 0.54, 0.8],
];

const hands = ["left", "right"];

function speedRegions(initial) {
  const middle = Math.floor(initial.width / 2);
  const { scale, fit, zoom, models } = initial.projection;
  // At the initial angle, the blade bases (Z = 0) project to horizontal lines.
  // Start below the row that can contain coverage from both blade and grip.
  const bladeBase = Math.ceil(Math.max(...models.map(model =>
    (1 - model[13] / scale * fit[1] * zoom) * initial.height / 2)));
  return {
    left: [0, 0, middle, initial.height],
    right: [middle, 0, initial.width, initial.height],
    belowBlade: [0, bladeBase, initial.width, initial.height],
    ...Object.fromEntries(hands.flatMap((hand, side) => bladeBands.map(([name, from, to]) =>
      [`${hand}-${name}`, fractionRegion(initial, from, to, side)]))),
  };
}

function bladeChanges(fast, midpoint, hand) {
  return bladeBands.every(([name]) => {
    const band = fast.comparison?.regions?.[`${hand}-${name}`];
    const intermediate = midpoint.comparison?.regions?.[`${hand}-${name}`];
    if (!band || !intermediate) return false;
    const pixels = band.foregroundOverlap;
    return pixels >= 60 && band.foreground === pixels && band.referenceForeground === pixels &&
      intermediate.foreground === pixels && intermediate.foregroundOverlap === pixels &&
      band.darkBlueToBrightCyan >= pixels * 0.8 &&
      [1, 2].every(channel => intermediate.channelDelta[channel] >= pixels * 10 &&
        band.channelDelta[channel] - intermediate.channelDelta[channel] >= pixels * 10);
  });
}

export async function runInitialSpeedScenario(page, enter, gate, capture) {
  const frame = page.getByTestId("frame-enabled-toggle");
  enter("preview-independent-speed");
  const initial = await previewFrame(page, {
    saveAs: "speed-initial", measureSilhouettes: true, measureProjection: true,
  });
  const regions = speedRegions(initial);
  const staticComparison = { compareTo: "speed-static", regions, measureBladeColor: true };
  const available = await frame.isEnabled();
  const initialChecked = await frame.isChecked();
  const initialSpeeds = await speeds(page);
  await frame.check();
  await inputSpeedBurst(page, 0, 0);
  const zero = await nextPreviewFrame(page, initial, { saveAs: "speed-static" });
  const zeroSpeeds = await speeds(page);
  await inputSpeedBurst(page, 4, 4);
  const midpoint = await nextPreviewFrame(page, zero, staticComparison);
  const midpointSpeeds = await speeds(page);
  await inputSpeedBurst(page, 0, 8);
  const right = await nextPreviewFrame(page, midpoint, { ...staticComparison, saveAs: "speed-right" });
  await capture("preview-right-speed.png");
  const rightSpeed = await speeds(page);
  await inputSpeedBurst(page, 8, 0);
  const left = await nextPreviewFrame(page, right, { ...staticComparison, saveAs: "speed-left" });
  await capture("preview-left-speed.png");
  const leftSpeed = await speeds(page);
  await inputSpeedBurst(page, 8, 8);
  const both = await nextPreviewFrame(page, left, staticComparison);
  const bothSpeeds = await speeds(page);
  const halves = { left: regions.left, right: regions.right };
  const bothVersusLeft = await previewFrame(page, { compareTo: "speed-left", regions: halves });
  const bothVersusRight = await previewFrame(page, { compareTo: "speed-right", regions: halves });
  const at = value => ({ input: value, label: `${value.toFixed(1)} m/s` });
  gate("preview-independent-speed", {
    initial, available, initialChecked, initialSpeeds, zero, zeroSpeeds, midpoint, midpointSpeeds,
    right, rightSpeed, left, leftSpeed, both, bothSpeeds, bothVersusLeft, bothVersusRight,
  }, available && initialChecked && equal(initialSpeeds, [at(0), at(8)]) &&
    initial.projection?.zoom === 1 && initial.hash === right.hash &&
    equal(zeroSpeeds, [at(0), at(0)]) && equal(midpointSpeeds, [at(4), at(4)]) &&
    equal(rightSpeed, [at(0), at(8)]) && bladeChanges(right, midpoint, "right") &&
    right.comparison?.regions?.left.changedPixels === 0 &&
    equal(leftSpeed, [at(8), at(0)]) && bladeChanges(left, midpoint, "left") &&
    left.comparison?.regions?.right.changedPixels === 0 &&
    equal(bothSpeeds, [at(8), at(8)]) &&
    bothVersusLeft.comparison?.regions?.left.changedPixels === 0 &&
    bothVersusRight.comparison?.regions?.right.changedPixels === 0 &&
    [midpoint, right, left, both].every(sample => sample.comparison?.regions?.belowBlade.changedPixels === 0));

  enter("preview-frame-toggle");
  await frame.uncheck();
  const disabled = await nextPreviewFrame(page, both, { compareTo: "speed-static" });
  const disabledChecked = await frame.isChecked();
  const disabledSpeeds = await speeds(page);
  await inputSpeedBurst(page, 0, 8);
  const disabledWithInitialSpeeds = await nextPreviewFrame(page, disabled, { compareTo: "speed-static" });
  await frame.check();
  const enabled = await nextPreviewFrame(page, disabledWithInitialSpeeds, { compareTo: "speed-initial" });
  const enabledChecked = await frame.isChecked();
  const enabledSpeeds = await speeds(page);
  gate("preview-frame-toggle", {
    disabled, disabledChecked, disabledSpeeds, disabledWithInitialSpeeds, enabled, enabledChecked, enabledSpeeds,
  }, !disabledChecked && equal(disabledSpeeds, [at(8), at(8)]) &&
    restored(disabled) && restored(disabledWithInitialSpeeds) &&
    enabledChecked && equal(enabledSpeeds, [at(0), at(8)]) && restored(enabled));
  return Object.fromEntries(Object.entries({ initial, zero, midpoint, right, left, both, disabled,
    disabledWithInitialSpeeds, enabled })
    .map(([name, frame]) => [`speed-${name}`, frame.uploads]));
}

async function poseInput(page, name, value) {
  const input = page.getByTestId(name);
  await input.fill(String(value));
  await input.press("Tab");
}

async function controlValues(page) {
  return page.evaluate(() => {
    const value = testId => {
      const input = document.querySelector(`[data-testid="${testId}"]`);
      return input.type === "checkbox" ? input.checked : input.valueAsNumber;
    };
    const frame = document.querySelector('[data-testid="frame-enabled-toggle"]');
    const hands = Object.fromEntries(["left", "right"].map(side => [
      side,
      {
        visible: value(`pose-${side}-visible`),
        position: ["x", "y", "z"].map(axis => value(`pose-${side}-pos-${axis}`)),
        rotation: ["x", "y", "z"].map(axis => value(`pose-${side}-rot-${axis}`)),
        speed: value(`speed-${side}-input`),
      },
    ]));
    return { frame: frame.checked, frameAvailable: !frame.disabled, hands };
  });
}

async function runPoseInputRange(page, enter, gate, resetFrame, options) {
  enter("preview-pose-input-range");
  const rotation = page.getByTestId("pose-left-rot-x");
  const position = page.getByTestId("pose-left-pos-x");
  const inputState = input => input.evaluate(element => ({
    value: element.valueAsNumber,
    focused: element === document.activeElement,
  }));

  await poseInput(page, "pose-left-rot-x", 360);
  const atLimit = await nextPreviewFrame(page, resetFrame, options);
  await rotation.press("ArrowUp");
  const arrow = await inputState(rotation);
  await rotation.fill("362");
  const beforeTab = await inputState(rotation);
  await rotation.press("Tab");
  const afterTab = await inputState(rotation);
  await position.fill("1000001");
  await position.press("Tab");
  const rejectedPosition = await inputState(position);
  await settlePreview(page);
  const rejected = await previewFrame(page, options);

  await rotation.fill("33");
  await page.getByTestId("pose-left-pos-y").evaluate(input => {
    input.value = "0.14";
    input.dispatchEvent(new Event("change", { bubbles: true }));
  });
  const refreshed = await nextPreviewFrame(page, rejected, options);
  const draft = await inputState(rotation);
  await rotation.press("Tab");
  const committed = await nextPreviewFrame(page, refreshed, options);
  const committedInput = await inputState(rotation);
  await page.getByTestId("pose-left-reset").click();
  const restoredFrame = await nextPreviewFrame(page, committed, options);

  gate("preview-pose-input-range", { arrow, beforeTab, afterTab, rejectedPosition, atLimit, rejected, refreshed,
    draft, committed, committedInput, restoredFrame },
  equal(arrow, { value: 360, focused: true }) && equal(beforeTab, { value: 362, focused: true }) &&
    equal(afterTab, { value: 360, focused: false }) && equal(rejectedPosition, { value: 0, focused: false }) &&
    rejected.hash === atLimit.hash && equal(rejected.projection?.models, atLimit.projection?.models) &&
    equal(draft, { value: 33, focused: true }) && equal(committedInput, { value: 33, focused: false }) &&
    refreshed.hash !== committed.hash && restored(restoredFrame));
  return { atLimit, rejected, refreshed, committed, restoredFrame };
}

async function runPoses(page, enter, gate, capture) {
  const toggle = page.getByTestId("preview-controls-toggle");
  const drawer = page.getByTestId("preview-controls-drawer");
  const visible = page.getByTestId("pose-left-visible");
  const reset = page.getByTestId("pose-left-reset");
  enter("preview-pose-visibility");
  const closed = await toggle.getAttribute("aria-expanded") === "false" && !(await drawer.isVisible());
  await toggle.click();
  const opened = await toggle.getAttribute("aria-expanded") === "true" && await drawer.isVisible();
  await settlePreview(page);
  const prePose = await previewFrame(page);
  await poseInput(page, "pose-right-pos-y", -0.155);
  const initial = await nextPreviewFrame(page, prePose, { saveAs: "pose-initial", measureProjection: true });
  const initialControls = await controlValues(page);
  const middle = Math.floor(initial.width / 2);
  const regions = { left: [0, 0, middle, initial.height], right: [middle, 0, initial.width, initial.height] };
  const options = { compareTo: "pose-initial", regions, measureProjection: true };
  await visible.uncheck();
  const hidden = await nextPreviewFrame(page, initial, options);
  await capture("preview-left-hidden.png");
  gate("preview-pose-visibility", { closed, opened, initialControls, hidden },
    closed && opened && changed(hidden) && hidden.comparison?.regions?.left.foreground === 0 &&
    hidden.comparison.regions.left.referenceForeground >= 250 && hidden.comparison.regions.right.changedPixels === 0);

  enter("preview-pose-position-rotation");
  await visible.check();
  const shown = await nextPreviewFrame(page, hidden, options);
  await poseInput(page, "pose-left-pos-y", 0.16);
  const positioned = await nextPreviewFrame(page, shown, { ...options, saveAs: "pose-positioned" });
  await poseInput(page, "pose-left-rot-x", -14);
  const rotated = await nextPreviewFrame(page, positioned, { ...options, compareTo: "pose-positioned" });
  const rotatedControls = await controlValues(page);
  await capture("preview-left-pose.png");
  const [startModel] = initial.projection?.models ?? [];
  const [translatedModel] = positioned.projection?.models ?? [];
  const [rotatedModel] = rotated.projection?.models ?? [];
  const changesLeftOnly = frame => changed(frame) && frame.comparison?.regions?.right.changedPixels === 0;
  gate("preview-pose-position-rotation", { shown, positioned, rotated, rotatedControls },
    restored(shown) && changesLeftOnly(positioned) && changesLeftOnly(rotated) && Boolean(startModel && translatedModel && rotatedModel) &&
    equal(startModel.slice(0, 12), translatedModel.slice(0, 12)) && !equal(startModel.slice(12), translatedModel.slice(12)) &&
    !equal(translatedModel.slice(0, 12), rotatedModel.slice(0, 12)) && equal(translatedModel.slice(12), rotatedModel.slice(12)) &&
    rotatedControls.hands.left.position[1] === 0.16 && rotatedControls.hands.left.rotation[0] === -14);

  enter("preview-pose-reset");
  await reset.click();
  const resetFrame = await nextPreviewFrame(page, rotated, options);
  const resetControls = await controlValues(page);
  gate("preview-pose-reset", { resetFrame, resetControls },
    restored(resetFrame) && equal(resetControls, initialControls) && initialControls.hands.right.position[1] === -0.155);
  const rangeFrames = await runPoseInputRange(page, enter, gate, resetFrame, options);
  return Object.fromEntries(Object.entries({ prePose, initial, hidden, shown, positioned, rotated, resetFrame, ...rangeFrames })
    .map(([name, frame]) => [`pose-${name}`, frame.uploads]));
}

function sameFraming(first, next) {
  return Boolean(first && next && equal(first.models, next.models) &&
    first.zoom === next.zoom && first.pixelsPerMetre.every((scale, i) => Math.abs(scale - next.pixelsPerMetre[i]) < 0.001));
}

function uploadedGeometry(first, next) {
  return first.uploads.vertex < next.uploads.vertex && first.uploads.index < next.uploads.index;
}

async function runDocumentSwitches(page, enter, gate, capture) {
  enter("preview-document-switch");
  const frame = page.getByTestId("frame-enabled-toggle");
  const projection = { measureProjection: true };
  const standard = await previewFrame(page, projection);
  await page.getByTestId("pose-left-visible").uncheck();
  await poseInput(page, "pose-right-rot-x", 12);
  await poseInput(page, "pose-right-pos-z", 0.04);
  await frame.check();
  await inputSpeedBurst(page, 1, 7);
  await dragPreview(page, 35, 27);
  await wheelPreview(page, -70);
  const previous = await nextPreviewFrame(page, standard, projection);
  const initialControls = await controlValues(page);

  await openExample(page, "compact-prism-core");
  const example = await nextPreviewFrame(page, previous, projection);
  const exampleControls = await controlValues(page);

  const source = await readFile(new URL("../../../../examples/design/etched-saber.scriptsaber", import.meta.url), "utf8");
  const shortEtched = source.replace("section.extrude(700mm", "section.extrude(525mm")
    .replace("cylinder(1.5mm, 680mm)", "cylinder(1.5mm, 505mm)")
    .replace(".move(y = 7mm, z = 350mm)", ".move(y = 7mm, z = 262.5mm)");
  await dropPreviewSource(page, "short-etched.scriptsaber", shortEtched);
  const imported = await nextPreviewFrame(page, example, { ...projection, saveAs: "short-active" });
  const fileControls = await controlValues(page);
  await capture("preview-switch-file.png");
  await frame.uncheck();
  const inactive = await nextPreviewFrame(page, imported, { compareTo: "short-active", saveAs: "short-inactive" });
  await openExample(page, "compact-prism-core");
  const inactiveExample = await nextPreviewFrame(page, inactive, projection);
  const inactiveExampleControls = await controlValues(page);
  await dropPreviewSource(page, "short-etched.scriptsaber", shortEtched);
  const inactiveFile = await nextPreviewFrame(page, inactiveExample, { ...projection, compareTo: "short-inactive" });
  const inactiveFileControls = await controlValues(page);
  await frame.check();
  const active = await nextPreviewFrame(page, inactiveFile, { ...projection, compareTo: "short-active" });

  const previousFraming = zoomedProjection(previous);
  const exampleFraming = zoomedProjection(example);
  const fileFraming = zoomedProjection(imported);
  gate("preview-document-switch", {
    previous, previousFraming, initialControls, example, exampleFraming, exampleControls,
    imported, fileFraming, fileControls, inactive, inactiveExample, inactiveExampleControls,
    inactiveFile, inactiveFileControls, active,
  }, initialControls.frame && initialControls.frameAvailable && previousFraming?.models.length === 1 &&
    !initialControls.hands.left.visible && initialControls.hands.left.speed === 1 &&
    initialControls.hands.right.visible && initialControls.hands.right.rotation[0] === 12 &&
    initialControls.hands.right.position[2] === 0.04 && initialControls.hands.right.speed === 7 &&
    equal(exampleControls, { ...initialControls, frameAvailable: false }) && equal(fileControls, initialControls) &&
    equal(inactiveExampleControls, { ...initialControls, frame: false, frameAvailable: false }) &&
    equal(inactiveFileControls, { ...initialControls, frame: false }) &&
    sameFraming(previousFraming, exampleFraming) && sameFraming(previousFraming, fileFraming) &&
    sameFraming(exampleFraming, zoomedProjection(inactiveExample)) &&
    sameFraming(fileFraming, zoomedProjection(inactiveFile)) &&
    previousFraming.zoom > 1 && !equal(standard.projection?.models.at(-1), previousFraming.models[0]) &&
    uploadedGeometry(previous, example) && uploadedGeometry(example, imported) &&
    previous.hash !== example.hash && example.hash !== imported.hash && imported.hash !== previous.hash &&
    previous.foregroundPixels >= 250 && example.foregroundPixels >= 250 && imported.foregroundPixels >= 250 &&
    changed(inactive, 60) && restored(inactiveFile) && restored(active));

  enter("preview-explicit-refit");
  await page.getByTestId("preview-reset-view").click();
  const refit = await nextPreviewFrame(page, active, { ...projection, compareTo: "short-active" });
  const refitFraming = zoomedProjection(refit);
  const refitControls = await controlValues(page);
  await capture("preview-switch-refit.png");
  gate("preview-explicit-refit", { refit, refitFraming, refitControls },
    fileFraming && refitFraming && changed(refit) &&
    refitFraming.zoom === 1 && !equal(refitFraming.centersRelativeToHands, fileFraming.centersRelativeToHands) &&
    refit.projection.scale < imported.projection.scale * 0.9 &&
    Math.abs(refitFraming.pixelsPerMetre[0] - fileFraming.pixelsPerMetre[0]) >= 1 &&
    !equal(refitFraming.models, fileFraming.models) && refitFraming.models.length === 1 &&
    equal(refitControls, initialControls) && equal(refit.uploads, active.uploads));
}

async function runDistantRefit(page, enter, gate) {
  enter("preview-distant-refit");
  const position = 1_000_000;
  const initialControls = await controlValues(page);
  const reference = await previewFrame(page, { saveAs: "single-fit" });
  await poseInput(page, "pose-right-pos-x", position);
  const translated = await nextPreviewFrame(page, reference);
  await page.getByTestId("preview-reset-view").click();
  const refit = await nextPreviewFrame(page, translated, {
    compareTo: "single-fit", regions: { full: [0, 0, reference.width, reference.height] },
  });
  const controls = await controlValues(page);
  const expectedControls = structuredClone(initialControls);
  expectedControls.hands.right.position[0] = position;
  const measured = refit.comparison?.regions?.full;
  gate("preview-distant-refit", { reference, translated, refit, initialControls, controls },
    !initialControls.hands.left.visible && initialControls.hands.right.visible &&
    initialControls.hands.right.position[0] === 0 && translated.foregroundPixels === 0 &&
    equal(controls, expectedControls) && equal(reference.uploads, refit.uploads) &&
    measured?.referenceForeground >= 250 &&
    measured.foregroundOverlap >= Math.max(measured.foreground, measured.referenceForeground) * 0.99 &&
    refit.comparison.changedPixels <= measured.referenceForeground * 0.01);
}

export async function runPreviewControlsScenarios(page, enter, gate, capture, speedUploads) {
  const cameraUploads = await runCamera(page, enter, gate, capture);
  const poseUploads = await runPoses(page, enter, gate, capture);
  const uploads = { startup: speedUploads, controls: { ...cameraUploads, ...poseUploads } };
  gate("preview-dynamic-buffer-uploads", uploads, Object.values(uploads).every(group => {
    const initial = Object.values(group)[0];
    return initial.vertex > 0 && initial.index > 0 && Object.values(group).every(counts => equal(counts, initial));
  }));
  await runDocumentSwitches(page, enter, gate, capture);
  await runDistantRefit(page, enter, gate);
}

function drawerLayout(page) {
  return page.evaluate(() => {
    const ids = ["preview-pane", "simulation-controls", "preview-controls-drawer", "pose-left-controls", "pose-right-controls"];
    const elements = ids.map(id => [id, document.querySelector(`[data-testid="${id}"]`)]);
    const widths = Object.fromEntries([
      ["document", document.documentElement], ["body", document.body], ...elements,
    ].map(([id, element]) => [id, { scroll: element.scrollWidth, client: element.clientWidth }]));
    const drawer = elements[2][1];
    const fields = Array.from(drawer.querySelectorAll("input, button"), element => {
      const { left, right, width, height } = element.getBoundingClientRect();
      return { id: element.dataset.testid, left, right, width, height, enabled: !element.disabled };
    });
    const canvas = document.querySelector('[data-testid="preview-canvas"]').getBoundingClientRect();
    const toggle = document.querySelector('[data-testid="preview-controls-toggle"]');
    return {
      viewport: { width: innerWidth, height: innerHeight }, widths, canvas: { width: canvas.width, height: canvas.height },
      drawerHidden: drawer.hidden, expanded: toggle.getAttribute("aria-expanded"), fields,
    };
  });
}

export async function runMobileDrawerScenario(page, enter, gate, capture) {
  enter("preview-mobile-drawer");
  await page.setViewportSize({ width: 390, height: 844 });
  await settlePreview(page);
  const closed = await drawerLayout(page);
  const toggle = page.getByTestId("preview-controls-toggle");
  await toggle.click();
  await settlePreview(page);
  const opened = await drawerLayout(page);
  const rightRotZ = page.getByTestId("pose-right-rot-z");
  await rightRotZ.scrollIntoViewIfNeeded();
  await rightRotZ.focus();
  const rightFieldReachable = await rightRotZ.evaluate(element => {
    const drawer = document.querySelector('[data-testid="preview-controls-drawer"]').getBoundingClientRect();
    const field = element.getBoundingClientRect();
    return document.activeElement === element && field.bottom <= drawer.bottom && field.top >= drawer.top;
  });
  await capture("preview-mobile-drawer.png");
  await toggle.click();
  const closedAgain = await drawerLayout(page);
  const noOverflow = layout => Object.values(layout.widths).every(({ scroll, client }) => scroll <= client + 1);
  gate("preview-mobile-drawer", { closed, opened, closedAgain, rightFieldReachable },
    closed.viewport.width === 390 && closed.viewport.height === 844 &&
    closed.drawerHidden && closed.expanded === "false" && closed.canvas.width < closed.canvas.height &&
    !opened.drawerHidden && opened.expanded === "true" && opened.fields.length === 16 && rightFieldReachable &&
    opened.fields.every(field => field.enabled && field.width > 0 && field.height > 0 && field.left >= 0 && field.right <= 390) &&
    closedAgain.drawerHidden && closedAgain.expanded === "false" && [closed, opened, closedAgain].every(noOverflow));
}
