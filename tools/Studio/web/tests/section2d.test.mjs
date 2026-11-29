import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { executeJson, executeText, WasmHost } from "../src/host.ts";
import {
  formatBeginDragCommand,
  formatCancelEditCommand,
  formatCommitEditCommand,
  formatPreviewDragCommand,
  formatStepCommand,
} from "../src/protocol.ts";
import {
  computeGridLinesMm,
  computeSectionViewport,
  controlAxisEditability,
  controlSourceRanges,
  describeControlReadonlyReason,
  mmToSvg,
  resolveViewMode,
  svgToMm,
} from "../src/section2d-math.ts";

const wasm = await readFile(new URL("../generated/studio_wasm.wasm", import.meta.url));

function assertClose(actual, expected, epsilon = 1e-6) {
  assert.ok(Math.abs(actual - expected) <= epsilon, `expected ${actual} ≈ ${expected}`);
}

test("formats B2 step and drag commands cleanly", () => {
  assert.equal(formatStepCommand(0), "step 0");
  assert.equal(formatStepCommand(4), "step 4");
  assert.throws(() => formatStepCommand(-1), RangeError);
  assert.throws(() => formatStepCommand(1.5), RangeError);

  assert.equal(formatBeginDragCommand(1, 1, 4, 2, "control1"), "begin-drag 1 1 4 2 control1");
  assert.equal(formatPreviewDragCommand(7, 3, -12, 8), "preview-drag 7 3 -12 8");
  assert.equal(formatPreviewDragCommand(7, 4, -12, null), "preview-drag 7 4 -12 -");
  assert.equal(formatPreviewDragCommand(7, 5, null, 8.5), "preview-drag 7 5 - 8.5");
  assert.throws(() => formatPreviewDragCommand(7, 6, null, null), RangeError);
  assert.equal(formatCommitEditCommand(7, 5), "commit-edit 7 5");
  assert.equal(formatCancelEditCommand(7), "cancel-edit 7");
});

test("resolves auto and manual preview modes and maps 2D section coordinates", () => {
  assert.equal(resolveViewMode("auto", false, true), "2d");
  assert.equal(resolveViewMode("auto", true, true), "3d");
  assert.equal(resolveViewMode("auto", true, false), "3d");
  assert.equal(resolveViewMode("split", true, false), "split");
  assert.equal(resolveViewMode("3d", false, true), "3d");

  const section = {
    name: "blade.section",
    pointsM: [[-0.02, 0], [0.02, 0], [0, -0.005]],
    closed: false,
    controls: [
      {
        step: 2,
        role: "control1",
        revision: 1,
        positionM: [-0.015, 0.008],
        positionMm: [-15, 8],
        coordinates: [{ start: 10, end: 13, unit: "mm" }, { start: 16, end: 17, unit: "mm" }],
        argument: { start: 0, end: 18 },
        roleSpan: null,
        provenance: [
          { expression: { start: 10, end: 15 }, editable: { start: 10, end: 13, unit: "mm" }, references: [] },
          { expression: { start: 16, end: 19 }, editable: { start: 16, end: 17, unit: "mm" }, references: [] },
        ],
        readOnly: false,
      },
    ],
    provenance: [],
  };

  const viewport = computeSectionViewport(section, 400, 300);
  const [sx, sy] = mmToSvg(viewport, -15, 8);
  const [rx, ry] = svgToMm(viewport, sx, sy);
  assertClose(rx, -15);
  assertClose(ry, 8);

  // Positive Y in mm moves upward (smaller SVG Y).
  const [, syUp] = mmToSvg(viewport, 0, 10);
  const [, syDown] = mmToSvg(viewport, 0, -10);
  assert.ok(syUp < syDown);

  const grid = computeGridLinesMm(viewport, 10);
  assert.ok(grid.xs.includes(0));
  assert.ok(grid.ys.includes(0));
});

test("evaluates control editability, provenance ranges, and readonly descriptions", () => {
  const mixedControl = {
    step: 3,
    role: "end",
    revision: 2,
    positionM: [0.01, 0.02],
    positionMm: [10, 20],
    coordinates: [null, { start: 50, end: 52, unit: "mm" }],
    argument: { start: 40, end: 55 },
    roleSpan: null,
    provenance: [
      { expression: { start: 41, end: 46 }, editable: null, references: [{ reference: { start: 41, end: 46 }, binding: { start: 10, end: 25 } }] },
      { expression: { start: 50, end: 54 }, editable: { start: 50, end: 52, unit: "mm" }, references: [] },
    ],
    readOnly: false,
  };
  assert.deepEqual(controlAxisEditability(mixedControl), { x: false, y: true, editable: true });
  assert.deepEqual(controlSourceRanges(mixedControl), {
    primary: { revision: 2, start: 40, end: 55 },
    references: [{ revision: 2, start: 10, end: 25 }],
  });
  assert.match(describeControlReadonlyReason(mixedControl, false), /only Y is directly editable/i);
  assert.match(describeControlReadonlyReason(mixedControl, true), /older revision/i);
});

test("executes B2 step, 2D control drag, commit, and single-step undo/redo via WASM", async t => {
  const host = await WasmHost.fromBytes(wasm, "etched-saber");
  t.after(() => host.dispose());

  const original = await executeText(host, "show");
  const steps = await executeJson(host, "steps");
  assert.ok(steps.steps.length >= 14);

  await executeJson(host, formatStepCommand(4));
  const scene4 = await executeJson(host, "scene");
  assert.equal(scene4.source.stop, 4);
  assert.ok(scene4.section !== null);
  const control1 = scene4.section.controls.find(c => c.step === 4 && c.role === "control1");
  assert.ok(control1);
  assert.deepEqual(control1.positionMm, [-15, 8]);

  const { editId } = await executeJson(
    host,
    formatBeginDragCommand(scene4.source.currentRevision, scene4.source.displayedRevision, 4, 4, "control1"),
  );
  const preview = await executeJson(host, formatPreviewDragCommand(editId, 1, -12, 8));
  assert.notEqual(preview.committable, false);

  const draftScene = await executeJson(host, "scene");
  assert.equal(draftScene.source.displayedRevision, draftScene.source.draftRevision);
  const draftControl1 = draftScene.section.controls.find(c => c.step === 4 && c.role === "control1");
  assertClose(draftControl1.positionMm[0], -12, 1e-3);

  await executeJson(host, formatCommitEditCommand(editId, 1));
  const committed = await executeText(host, "show");
  assert.ok(committed.includes("control1 = (-12mm, 8mm)"));
  assert.ok(!committed.includes("control1 = (-15mm, 8mm)"));

  const statusAfterCommit = await executeJson(host, "status");
  await executeJson(host, `undo ${statusAfterCommit.revision}`);
  assert.equal(await executeText(host, "show"), original);

  const statusAfterUndo = await executeJson(host, "status");
  await executeJson(host, `redo ${statusAfterUndo.revision}`);
  assert.equal(await executeText(host, "show"), committed);
});
