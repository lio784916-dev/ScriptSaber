import assert from "node:assert/strict";
import { test } from "node:test";

import {
  formatCameraSetCommand,
  formatFrameCommand,
  formatPoseSetCommand,
  formatSpeedCommand,
  normalizeAngleDeg,
} from "../src/protocol.ts";
import {
  DEFAULT_BASE_AZIMUTH_DEG,
  MAX_PITCH_DEG,
  MAX_ZOOM,
  MIN_PITCH_DEG,
  MIN_ZOOM,
  applyDragDelta,
  applyZoomWheel,
  buildCameraBasis,
  buildModelMatrices,
  buildViewBasis,
  composeHandRotation,
  createDefaultPreviewView,
  depthToClip,
  geometryCacheKey,
  handRotationBasis,
  projectDepthBounds,
  transformByBasis,
  transformFromBasis,
} from "../src/preview-state.ts";
import {
  applyEmissionLinear,
  packSurfaceUniforms,
  srgbByteToLinear,
  unpackSeed16,
} from "../src/surface-shader.ts";

function assertClose(actual, expected, epsilon = 1e-5) {
  assert.ok(Math.abs(actual - expected) <= epsilon, `expected ${actual} ≈ ${expected}`);
}

test("formats and validates Studio Engine view and simulation commands", () => {
  assert.equal(normalizeAngleDeg(0), 0);
  assert.equal(Object.is(normalizeAngleDeg(-0), 0), true);
  assert.equal(normalizeAngleDeg(270), -90);
  assert.equal(normalizeAngleDeg(-180), 180);
  assert.throws(() => normalizeAngleDeg(Number.NaN), RangeError);

  assert.equal(
    formatCameraSetCommand({
      targetM: [0, 0, 0.3],
      yawDeg: 18.5,
      pitchDeg: 26.5,
      rollDeg: -0,
      distanceM: 1,
    }),
    "camera set 18.5 26.5 0 1 0 0 0.3",
  );
  assert.equal(
    formatPoseSetCommand("left", {
      visible: true,
      positionM: [0, 0.12, 0],
      rotationDeg: [0, -15, 30],
    }),
    "pose left set true 0 0.12 0 0 -15 30",
  );
  assert.equal(formatSpeedCommand("right", 8), "speed right 8");
  assert.throws(() => formatSpeedCommand("left", -0.1), RangeError);
  assert.equal(formatFrameCommand(true), "frame on");
  assert.equal(formatFrameCommand(false), "frame off");
});

test("maintains upright portrait basis, drag axes, and zoom bounds", () => {
  const initial = createDefaultPreviewView();
  assert.equal(initial.baseAzimuthDeg, DEFAULT_BASE_AZIMUTH_DEG);
  assert.equal(initial.pitchDeg, 0);
  assert.equal(initial.localSpinDeg, 0);
  assert.equal(initial.zoom, 1);

  const upright = buildViewBasis(initial.baseAzimuthDeg, 0);
  // Saber +Z (tip) maps to screen +Y (up), left hand (+Y) maps to negative X (left side of screen).
  const tip = transformByBasis(upright, [0, 0, 0.7]);
  assertClose(tip[0], 0);
  assertClose(tip[1], 0.7);
  const leftOffset = transformByBasis(upright, [0, 0.12, 0]);
  assert.ok(leftOffset[0] < 0);

  const spun = applyDragDelta(initial, 100, 0);
  assert.ok(spun.localSpinDeg !== 0);
  assert.equal(spun.pitchDeg, 0);

  const pitchedHigh = applyDragDelta(initial, 0, 10_000);
  assert.equal(pitchedHigh.pitchDeg, MAX_PITCH_DEG);
  const pitchedLow = applyDragDelta(initial, 0, -10_000);
  assert.equal(pitchedLow.pitchDeg, MIN_PITCH_DEG);

  const zoomedIn = applyZoomWheel(initial, -10_000);
  assert.equal(zoomedIn.zoom, MAX_ZOOM);
  const zoomedOut = applyZoomWheel(initial, 10_000);
  assert.equal(zoomedOut.zoom, MIN_ZOOM);
});

test("composes local Z spin before pose rotation and exposes Unity view normals", () => {
  // Even when the saber is pitched 90 deg around X, local Z spin leaves the blade axis invariant.
  const tiltedPose = [90, 0, 0];
  const base = handRotationBasis(tiltedPose);
  const spun = composeHandRotation(tiltedPose, 45);
  const axisBefore = transformByBasis(base, [0, 0, 1]);
  const axisAfter = transformByBasis(spun, [0, 0, 1]);
  for (let i = 0; i < 3; i++) assertClose(axisAfter[i], axisBefore[i]);

  // Local +X should rotate within the saber's tilted XY plane.
  const radial = transformByBasis(spun, [1, 0, 0]);
  assertClose(radial[0], Math.SQRT1_2);
  assertClose(radial[1], 0);
  assertClose(radial[2], Math.SQRT1_2);

  // Camera view normal has +Z pointing toward the camera (opposite of screen depth).
  const upright = buildViewBasis(-50, 0);
  const { normalToUnityView } = buildModelMatrices(upright, handRotationBasis([0, 0, 0]), [0, 0, 0]);
  const towardCamera = upright[2].map((component) => -component);
  // Column-major mat3 * towardCamera should map to [0, 0, +1].
  const nx = normalToUnityView[0] * towardCamera[0] + normalToUnityView[3] * towardCamera[1] + normalToUnityView[6] * towardCamera[2];
  const ny = normalToUnityView[1] * towardCamera[0] + normalToUnityView[4] * towardCamera[1] + normalToUnityView[7] * towardCamera[2];
  const nz = normalToUnityView[2] * towardCamera[0] + normalToUnityView[5] * towardCamera[1] + normalToUnityView[8] * towardCamera[2];
  assertClose(nx, 0);
  assertClose(ny, 0);
  assertClose(nz, 1);
});

test("vertical drag keeps the fitted world center on the screen axis", () => {
  const upright = buildViewBasis(DEFAULT_BASE_AZIMUTH_DEG, 0);
  const pitched = buildViewBasis(DEFAULT_BASE_AZIMUTH_DEG, -65);
  const worldCenter = transformFromBasis(upright, [0.4, 0.7, -0.3]);
  const viewCenter = transformByBasis(pitched, worldCenter);
  assert.deepEqual(pitched[0], upright[0]);
  assertClose(viewCenter[0], 0.4);
  assertClose(viewCenter[1], 0.7 * Math.cos(65 * Math.PI / 180) - 0.3 * Math.sin(65 * Math.PI / 180));
  const restored = transformByBasis(upright, worldCenter);
  assertClose(restored[0], 0.4);
  assertClose(restored[1], 0.7);
  assertClose(restored[2], -0.3);
});

test("uses the Engine camera target and orbit for the native preview", () => {
  const camera = { targetM: [0.1, 0.2, 0.3], yawDeg: 90, pitchDeg: 30, rollDeg: 90, distanceM: 2 };
  const basis = buildCameraBasis(camera, 0);
  const expected = [[0, Math.sqrt(3) / 2, 0.5], [1, 0, 0], [0, -0.5, Math.sqrt(3) / 2]];
  for (const [axis, row] of basis.entries()) {
    row.forEach((value, component) => assertClose(value, expected[axis][component]));
  }
  const hand = handRotationBasis([0, 0, 0]);
  const pivot = { anchorWorldM: camera.targetM, offsetM: [0, 0, 0] };
  const { modelToView } = buildModelMatrices(basis, hand, camera.targetM, pivot);
  assert.deepEqual([...modelToView.slice(12, 15)], [0, 0, 0]);

  const engineDefault = { targetM: [0, 0, 0.3], yawDeg: 18.43494882292201, pitchDeg: 26.56505117707799, rollDeg: 0, distanceM: 1 };
  const explicit = buildCameraBasis(engineDefault, 0);
  assert.notDeepEqual(explicit, buildViewBasis(DEFAULT_BASE_AZIMUTH_DEG, 0));
  assert.notDeepEqual(explicit, buildCameraBasis({ ...engineDefault, yawDeg: engineDefault.yawDeg + 1 }, 0));
});

test("preserves a submillimetre fitted center when a hand moves to the pose limits", () => {
  const view = buildViewBasis(DEFAULT_BASE_AZIMUTH_DEG, -58);
  const hand = composeHandRotation([15, 0, -34], 45);
  const offsetM = [-0.00003, 0.000045, 0.000305];
  const modelAt = (anchorWorldM) => buildModelMatrices(view, hand, anchorWorldM, { anchorWorldM, offsetM });
  const atOrigin = modelAt([0, 0, 0]);
  assert.ok(atOrigin.modelToView.slice(12, 15).every(value => value !== 0));
  for (const anchor of [
    [1_000_000, 0, 0], [0, -1_000_000, 0], [0, 0, 1_000_000],
    [-1_000_000, 1_000_000, -1_000_000],
  ]) {
    assert.deepEqual(modelAt(anchor), atOrigin);
  }
});

test("fits depth independently for visible geometry across large opposing poses", () => {
  const view = buildViewBasis(DEFAULT_BASE_AZIMUTH_DEG, 70);
  const localBounds = { min: [-3, -2, -11], max: [5, 11, 9] };
  const posedModels = [
    buildModelMatrices(view, composeHandRotation([45, 30, -25], 55), [-1000, 1110, -500]),
    buildModelMatrices(view, composeHandRotation([-15, 65, 90], 55), [1450, -1200, 450]),
  ].map(({ modelToView }) => modelToView);
  const projectedBounds = posedModels.map((model) => projectDepthBounds(localBounds, model));
  const near = Math.min(...projectedBounds.map(([distance]) => distance));
  const far = Math.max(...projectedBounds.map(([, distance]) => distance));
  assert.ok(far - near > 1000);
  const depthsByHand = posedModels.map((model) => {
    const [dx, dy, dz, offset] = depthToClip(model, near, far);
    const depths = [];
    for (const x of [localBounds.min[0], localBounds.max[0]]) {
      for (const y of [localBounds.min[1], localBounds.max[1]]) {
        for (const z of [localBounds.min[2], localBounds.max[2]]) {
          depths.push(dx * x + dy * y + dz * z + offset);
        }
      }
    }
    return depths;
  });
  assert.ok(Math.max(...depthsByHand[0]) < Math.min(...depthsByHand[1]));
  assertClose(Math.min(...depthsByHand.flat()), -0.9);
  assertClose(Math.max(...depthsByHand.flat()), 0.9);
});

test("computes geometry cache key from revision, stop, and stale state only", () => {
  const scene = {
    source: {
      displayedRevision: 4,
      currentRevision: 4,
      draftRevision: null,
      stop: 21,
      totalSteps: 21,
      requestedStop: 21,
      requestedRevision: 4,
      stale: false,
      readOnly: false,
      stopResetReason: null,
      cursorByteOffset: 0,
    },
    camera: { targetM: [0, 0, 0.3], yawDeg: 0, pitchDeg: 0, rollDeg: 0, distanceM: 1 },
    hands: {
      left: { pose: { visible: true, positionM: [0, 0.12, 0], rotationDeg: [0, 0, 0], speedMps: 0 }, frameError: null, meshes: [] },
      right: { pose: { visible: true, positionM: [0, -0.12, 0], rotationDeg: [0, 0, 0], speedMps: 8 }, frameError: null, meshes: [] },
    },
    frameEnabled: true,
    frameProgramAvailable: true,
    section: null,
    highlight: null,
    evaluationStopped: null,
  };
  assert.equal(geometryCacheKey(scene), "4:21:live");
  assert.equal(geometryCacheKey({ ...scene, frameEnabled: false }), "4:21:live");
  assert.equal(geometryCacheKey({ ...scene, camera: { ...scene.camera, distanceM: 2 } }), "4:21:live");
  assert.equal(
    geometryCacheKey({ ...scene, source: { ...scene.source, stop: 13 } }),
    "4:13:live",
  );
  assert.equal(
    geometryCacheKey({ ...scene, source: { ...scene.source, stale: true } }),
    "4:21:stale",
  );
});

test("packs Surface.shader linear colors, seeds, and MatCap lights", () => {
  assert.equal(srgbByteToLinear(0), 0);
  assert.equal(srgbByteToLinear(255), 1);
  assertClose(srgbByteToLinear(128), 0.2158605);
  assert.deepEqual(unpackSeed16(0x1234_5678), [0x5678, 0x1234]);

  const emitted = applyEmissionLinear([255, 0, 0], 1.5);
  assertClose(emitted[0], 1.5);
  assert.equal(emitted[1], 0);

  const plain = packSurfaceUniforms([64, 192, 128], 1, null);
  assert.equal(plain.hasSurface, false);
  assert.equal(plain.matcapEnabled, false);
  assert.deepEqual(packSurfaceUniforms([64, 192, 128], 0, null).baseColorLinear, [0, 0, 0]);
  assert.deepEqual(packSurfaceUniforms([64, 192, 128], 2, null).baseColorLinear,
    plain.baseColorLinear.map((channel) => channel * 2));

  const packed = packSurfaceUniforms([164, 173, 185], 1.15, {
    texture: { kind: "noise", scaleM: 0.0015, seed: 7, range: [0.82, 1] },
    normalMap: { scaleM: 0.0015, seed: 7, heightM: 0.00008 },
    matcap: {
      colorSrgb: [37, 48, 67],
      lights: [
        { direction: [0, 0, 1], cosWidth: 0.978, intensity: 1.0, colorSrgb: [255, 255, 255] },
        { direction: [0.5, -0.5, 0.707], cosWidth: 0.906, intensity: 0.4, colorSrgb: [163, 207, 255] },
      ],
    },
  });
  assert.equal(packed.hasSurface, true);
  assert.equal(packed.matcapEnabled, true);
  assert.deepEqual(packed.noiseColorParams, [0.0015, 0.82, 1, 0]);
  assert.equal(packed.noiseColorSeed, 7);
  assert.deepEqual(packed.noiseNormalParams, [0.0015, 0.00008, 0, 0]);
  assert.deepEqual(packed.matcapLightIntensities, [1.0, 0.4, 0, 0]);
});

test("packs both stripe coordinates and preserves all 32 noise seed bits", () => {
  for (const axis of ["u", "v"]) {
    const stripe = packSurfaceUniforms([188, 255, 1], 1, {
      texture: { kind: "stripes", axis, repeat: 12, colorsSrgb: [[0, 128, 255], [255, 0, 64]] },
      normalMap: { scaleM: 0.004, seed: 0xdead_beef, heightM: 0.0001 },
      matcap: null,
    });
    assert.equal(stripe.hasSurface, true);
    assert.deepEqual(stripe.stripeParams, [12, axis === "u" ? 0 : 1, 0, 0]);
    assert.deepEqual(stripe.stripeColorALinear, [0, srgbByteToLinear(128), 1]);
    assert.deepEqual(stripe.stripeColorBLinear, [1, 0, srgbByteToLinear(64)]);
    assert.equal(stripe.noiseColorSeed, 0);
    assert.equal(stripe.noiseNormalSeed, 0xdead_beef);
  }
  const noise = packSurfaceUniforms([188, 255, 1], 1, {
    texture: { kind: "noise", scaleM: 0.02, seed: 0xffff_ffff, range: [0.5, 1] },
    normalMap: null,
    matcap: null,
  });
  assert.equal(noise.noiseColorSeed, 0xffff_ffff);
});
