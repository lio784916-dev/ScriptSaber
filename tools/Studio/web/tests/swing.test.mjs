import assert from "node:assert/strict";
import { test } from "node:test";

import { extractMotionFrame, swingTimeSeconds } from "../src/preview-state.ts";
import { buildTrailMesh, lineRibbonEdges } from "../src/trail.ts";

function assertClose(actual, expected, epsilon = 1e-6) {
  assert.ok(Math.abs(actual - expected) <= epsilon, `expected ${actual} ≈ ${expected}`);
}

const pose = {
  visible: true,
  positionM: [0, 0.12, 0],
  rotationDeg: [30, 0, 0],
  speedMps: 4,
};

test("builds a dynamic frame from a motion response", () => {
  const leftTrail = {
    name: "standard",
    kind: "stock",
    blend: "additive",
    order: 1,
    colorsSrgb: [[255, 50, 65], [255, 50, 65]],
    emission: 1,
    bloomAlphas: [1, 1],
    intensity: [0, 0.5],
    bottomM: [[0, 0, 0], [0, 0, 0.1]],
    topM: [[0, 0, 1], [0, 0, 1.1]],
  };
  const rightTrail = {
    name: "glow",
    kind: "line",
    blend: "additive",
    order: 2,
    colorsSrgb: [[45, 127, 255], [45, 127, 255]],
    emission: 2,
    bloomAlphas: [0, 0],
    intensity: [0, 0.5],
    centerM: [[0, 0, 0], [0, 0, 0.1]],
    widthM: 0.02,
  };
  const response = {
    timeS: 1.25,
    hands: {
      left: {
        pose,
        frameColors: [{ creationStop: 2, colorSrgb: [1, 2, 3] }, { creationStop: 5, colorSrgb: [4, 5, 6] }],
        frameError: null,
        trails: [leftTrail],
      },
      right: { pose, frameColors: [], frameError: "frame failed", trails: [rightTrail] },
    },
  };
  const view = { baseAzimuthDeg: -50, pitchDeg: 0, localSpinDeg: 0, zoom: 1 };
  const frame = extractMotionFrame(response, view, true);
  assert.equal(frame.timeSec, 1.25);
  assert.equal(frame.frameEnabled, true);
  assert.deepEqual([...frame.hands.left.frameColorsSrgb.entries()], [[2, [1, 2, 3]], [5, [4, 5, 6]]]);
  assert.equal(frame.hands.left.trails, response.hands.left.trails);
  assert.equal(frame.hands.right.trails, response.hands.right.trails);
  assert.equal(frame.hands.right.frameColorsSrgb.size, 0);
});

test("wraps the swing time into a two-beat period", () => {
  assert.equal(swingTimeSeconds(0, 0, 120), 0);
  assertClose(swingTimeSeconds(0.25, 0.9, 120), 0.15);
  assertClose(swingTimeSeconds(0, 5.5, 60), 1.5);
  assertClose(swingTimeSeconds(0.8, 0.6, 120), 0.4);
  assert.equal(swingTimeSeconds(0, 2, 120), 0);
  assert.equal(swingTimeSeconds(0, 1, 0), 0);
});

test("expands line samples across the Web camera direction with fallbacks", () => {
  const centers = [[0, 0, 0], [0, 0, 1], [0, 0, 2]];
  const edges = lineRibbonEdges(centers, 0.2, [0, -1, 0]);
  assert.deepEqual(edges[0], [[-0.1, 0, 0], [0.1, 0, 0]]);
  assert.deepEqual(edges[1], [[-0.1, 0, 1], [0.1, 0, 1]]);
  for (const [first, second] of edges) {
    assertClose(Math.hypot(second[0] - first[0], second[1] - first[1], second[2] - first[2]), 0.2);
  }

  const degenerate = lineRibbonEdges([[1, 2, 3], [1, 2, 3]], 0.2, [0, -1, 0]);
  assert.deepEqual(degenerate[0], [[0.9, 2, 3], [1.1, 2, 3]]);

  const parallel = lineRibbonEdges([[0, 0, 0], [0, 1, 0]], 0.2, [0, 1, 0]);
  assert.deepEqual(parallel[0], [[-0.1, 0, 0], [0.1, 0, 0]]);
});

test("keeps preview-space ribbon points and builds both quad triangles", () => {
  const trail = {
    name: "sheet",
    kind: "plane",
    blend: "additive",
    order: 0,
    colorsSrgb: [[17, 34, 51], [17, 34, 51]],
    emission: 2,
    bloomAlphas: [0, 0],
    intensity: [1, 0.5],
    bottomM: [[0, 0, 0], [0, 0, 0.1]],
    topM: [[0, 0, 1], [0, 0, 1.1]],
  };
  const mesh = buildTrailMesh(trail, [0, -1, 0]);
  assert.ok(mesh);
  assert.equal(mesh.indexCount, 6);
  assert.deepEqual([...mesh.vertices.slice(0, 4)], [0, 0, 0, 1]);
  assert.deepEqual([...mesh.vertices.slice(8, 12)], [0, 0, 1, 1]);
  assert.deepEqual([...mesh.indices], [0, 1, 2, 2, 1, 3]);
});
