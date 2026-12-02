import type {
  CameraState,
  MotionResponse,
  RenderHand,
  RenderScene,
  RenderTrail,
  RgbSrgb,
  SaberPose,
  Vector3,
} from "./protocol";

export const DEFAULT_BASE_AZIMUTH_DEG = -50;
export const MIN_PITCH_DEG = -85;
export const MAX_PITCH_DEG = 85;
export const MIN_ZOOM = 0.4;
export const MAX_ZOOM = 6.0;
export const DRAG_DEG_PER_PIXEL = 0.55;
export const WHEEL_ZOOM_SENSITIVITY = 0.0015;

/** Row basis [right, up, depth] in world/saber coordinates. */
export type Basis3 = readonly [Vector3, Vector3, Vector3];
export type Mat3 = Float32Array;
export type Mat4 = Float32Array;

export interface PreviewViewState {
  baseAzimuthDeg: number;
  pitchDeg: number;
  localSpinDeg: number;
  zoom: number;
}

export interface HandDynamicState {
  pose: SaberPose;
  /** Keyed by SceneMesh.creationStop. */
  frameColorsSrgb: ReadonlyMap<number, RgbSrgb>;
  /** Swing ribbons sampled by the Engine, oldest first. */
  trails: readonly RenderTrail[];
  /** Reserved per-part local transform overrides (column-major 4x4) for future animated/jiggle parts. */
  partTransforms?: ReadonlyMap<number, Mat4>;
}

export interface PreviewDynamicFrame {
  view: PreviewViewState;
  hands: {
    left: HandDynamicState;
    right: HandDynamicState;
  };
  frameEnabled: boolean;
  timeSec: number;
}

export interface StaticBounds {
  pivot: PreviewPivot;
  width: number;
  height: number;
  scale: number;
}

interface PreviewPivot {
  anchorWorldM: Vector3;
  offsetM: Vector3;
}

export interface LocalBounds {
  min: Vector3;
  max: Vector3;
}

export interface PreviewStats {
  sabers: number;
  meshes: number;
  triangles: number;
}

export function createDefaultPreviewView(): PreviewViewState {
  return {
    baseAzimuthDeg: DEFAULT_BASE_AZIMUTH_DEG,
    pitchDeg: 0,
    localSpinDeg: 0,
    zoom: 1,
  };
}

function wrapAngleDeg(degrees: number): number {
  const wrapped = ((((degrees + 180) % 360) + 360) % 360) - 180;
  const normalized = wrapped === -180 ? 180 : wrapped;
  return normalized === 0 ? 0 : normalized;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function sinCosDeg(degrees: number): [number, number] {
  const radians = (degrees * Math.PI) / 180;
  return [Math.sin(radians), Math.cos(radians)];
}

/**
 * Horizontal drag spins each saber around its own local longitudinal (Z) axis.
 * Vertical drag tilts around the screen's horizontal axis.
 */
export function applyDragDelta(
  view: PreviewViewState,
  deltaX: number,
  deltaY: number,
): PreviewViewState {
  if (!Number.isFinite(deltaX) || !Number.isFinite(deltaY)) return view;
  const localSpinDeg = wrapAngleDeg(view.localSpinDeg + deltaX * DRAG_DEG_PER_PIXEL);
  const pitchDeg = clamp(view.pitchDeg + deltaY * DRAG_DEG_PER_PIXEL, MIN_PITCH_DEG, MAX_PITCH_DEG);
  return {
    ...view,
    localSpinDeg,
    pitchDeg: pitchDeg === 0 ? 0 : pitchDeg,
  };
}

export function applyZoomWheel(view: PreviewViewState, deltaY: number): PreviewViewState {
  if (!Number.isFinite(deltaY)) return view;
  const zoom = clamp(view.zoom * Math.exp(-deltaY * WHEEL_ZOOM_SENSITIVITY), MIN_ZOOM, MAX_ZOOM);
  return { ...view, zoom };
}

export function geometryCacheKey(scene: RenderScene): string {
  return `${scene.source.displayedRevision}:${scene.source.stop}:${scene.source.stale ? "stale" : "live"}`;
}

function extractHandDynamicState(hand: RenderHand): HandDynamicState {
  const frameColorsSrgb = new Map<number, RgbSrgb>();
  for (const mesh of hand.meshes) {
    if (mesh.frameColorSrgb !== null) frameColorsSrgb.set(mesh.creationStop, mesh.frameColorSrgb);
  }
  return {
    pose: hand.pose,
    frameColorsSrgb,
    trails: hand.trails,
  };
}

export function extractDynamicFrame(
  scene: RenderScene,
  view: PreviewViewState,
  timeSec = scene.swing.timeS,
): PreviewDynamicFrame {
  return {
    view,
    hands: {
      left: extractHandDynamicState(scene.hands.left),
      right: extractHandDynamicState(scene.hands.right),
    },
    frameEnabled: scene.frameEnabled,
    timeSec,
  };
}

function extractMotionHand(hand: MotionResponse["hands"]["left"]): HandDynamicState {
  const frameColorsSrgb = new Map<number, RgbSrgb>();
  for (const { creationStop, colorSrgb } of hand.frameColors) {
    frameColorsSrgb.set(creationStop, colorSrgb);
  }
  return {
    pose: hand.pose,
    frameColorsSrgb,
    trails: hand.trails,
  };
}

/** Builds the same dynamic-frame shape from a stateless `motion` response. */
export function extractMotionFrame(
  response: MotionResponse,
  view: PreviewViewState,
  frameEnabled: boolean,
): PreviewDynamicFrame {
  return {
    view,
    hands: {
      left: extractMotionHand(response.hands.left),
      right: extractMotionHand(response.hands.right),
    },
    frameEnabled,
    timeSec: response.timeS,
  };
}

/** Swing motion repeats every two beats. */
export function swingTimeSeconds(startTimeS: number, elapsedS: number, ebpm: number): number {
  if (!Number.isFinite(startTimeS) || !Number.isFinite(elapsedS) || !Number.isFinite(ebpm) || ebpm <= 0) {
    return 0;
  }
  const period = (2 * 60) / ebpm;
  const time = (startTimeS + elapsedS) % period;
  return time < 0 ? time + period : time;
}

export function handRotationBasis(degrees: Vector3): Basis3 {
  const [[sx, cx], [sy, cy], [sz, cz]] = degrees.map(sinCosDeg) as [
    [number, number],
    [number, number],
    [number, number],
  ];
  return [
    [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
    [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
    [-sy, cy * sx, cy * cx],
  ];
}

function multiplyBases(a: Basis3, b: Basis3): Basis3 {
  const row = (i: 0 | 1 | 2): Vector3 => [
    a[i][0] * b[0][0] + a[i][1] * b[1][0] + a[i][2] * b[2][0],
    a[i][0] * b[0][1] + a[i][1] * b[1][1] + a[i][2] * b[2][1],
    a[i][0] * b[0][2] + a[i][1] * b[1][2] + a[i][2] * b[2][2],
  ];
  return [row(0), row(1), row(2)];
}

export function composeHandRotation(poseRotationDeg: Vector3, localSpinDeg: number): Basis3 {
  const base = handRotationBasis(poseRotationDeg);
  if (localSpinDeg === 0) return base;
  const [sz, cz] = sinCosDeg(localSpinDeg);
  const localSpin: Basis3 = [
    [cz, -sz, 0],
    [sz, cz, 0],
    [0, 0, 1],
  ];
  return multiplyBases(base, localSpin);
}

export function buildViewBasis(baseAzimuthDeg: number, pitchDeg: number): Basis3 {
  const [sinAz, cosAz] = sinCosDeg(baseAzimuthDeg);
  const right: Vector3 = [sinAz, -cosAz, 0];
  const up: Vector3 = [0, 0, 1];
  const depth: Vector3 = [cosAz, sinAz, 0];
  if (pitchDeg === 0) {
    return [right, up, depth];
  }
  const [sinPitch, cosPitch] = sinCosDeg(pitchDeg);
  const pitchedUp: Vector3 = [
    cosPitch * up[0] - sinPitch * depth[0],
    cosPitch * up[1] - sinPitch * depth[1],
    cosPitch * up[2] - sinPitch * depth[2],
  ];
  const pitchedDepth: Vector3 = [
    sinPitch * up[0] + cosPitch * depth[0],
    sinPitch * up[1] + cosPitch * depth[1],
    sinPitch * up[2] + cosPitch * depth[2],
  ];
  return [right, pitchedUp, pitchedDepth];
}

/** Engine orthographic orbit in WebGL axes, with depth increasing away from the viewer. */
export function buildCameraBasis(camera: CameraState, pitchOffsetDeg: number): Basis3 {
  const [sy, cy] = sinCosDeg(camera.yawDeg);
  const [sp, cp] = sinCosDeg(camera.pitchDeg + pitchOffsetDeg);
  const [sr, cr] = sinCosDeg(camera.rollDeg);
  const right: Vector3 = [-sy, 0, cy];
  const up: Vector3 = [sp * cy, cp, sp * sy];
  const roll = (a: Vector3, b: Vector3, sine: number): Vector3 => [
    cr * a[0] + sine * b[0], cr * a[1] + sine * b[1], cr * a[2] + sine * b[2],
  ];
  return [roll(right, up, sr), roll(up, right, -sr), [cp * cy, -sp, cp * sy]];
}

export function transformByBasis(basis: Basis3, [x, y, z]: Vector3): Vector3 {
  return [
    basis[0][0] * x + basis[0][1] * y + basis[0][2] * z,
    basis[1][0] * x + basis[1][1] * y + basis[1][2] * z,
    basis[2][0] * x + basis[2][1] * y + basis[2][2] * z,
  ];
}

/** Inverse of transformByBasis for the orthonormal view basis. */
export function transformFromBasis(basis: Basis3, [x, y, z]: Vector3): Vector3 {
  return [
    basis[0][0] * x + basis[1][0] * y + basis[2][0] * z,
    basis[0][1] * x + basis[1][1] * y + basis[2][1] * z,
    basis[0][2] * x + basis[1][2] * y + basis[2][2] * z,
  ];
}

export function relativePosition(positionM: Vector3, originM: Vector3): Vector3 {
  return [positionM[0] - originM[0], positionM[1] - originM[1], positionM[2] - originM[2]];
}

/**
 * Builds GPU column-major matrices from saber-local coordinates to view coordinates:
 * - modelToView: +X right, +Y up, +Z into screen (matching WebGL NDC depth)
 * - normalToUnityView: +X right, +Y up, +Z toward camera (matching Surface.shader & MatCapLight)
 */
export function buildModelMatrices(
  viewBasis: Basis3,
  handBasis: Basis3,
  handPositionM: Vector3,
  pivot?: PreviewPivot,
): { modelToView: Mat4; normalToUnityView: Mat3 } {
  const m = multiplyBases(viewBasis, handBasis);
  // Rebase in double precision before writing the GPU matrices.
  const positionM = pivot
    ? relativePosition(relativePosition(handPositionM, pivot.anchorWorldM), pivot.offsetM)
    : handPositionM;
  const t = transformByBasis(viewBasis, positionM);

  const modelToView = new Float32Array([
    m[0][0], m[1][0], m[2][0], 0,
    m[0][1], m[1][1], m[2][1], 0,
    m[0][2], m[1][2], m[2][2], 0,
    t[0], t[1], t[2], 1,
  ]);

  const normalToUnityView = new Float32Array([
    m[0][0], m[1][0], -m[2][0],
    m[0][1], m[1][1], -m[2][1],
    m[0][2], m[1][2], -m[2][2],
  ]);

  return { modelToView, normalToUnityView };
}

/** Bounds of a local box on the current view depth axis. */
export function projectDepthBounds({ min, max }: LocalBounds, modelToView: Mat4): [number, number] {
  let near = modelToView[14];
  let far = near;
  for (let axis = 0; axis < 3; axis++) {
    const weight = modelToView[axis * 4 + 2];
    const first = weight * min[axis];
    const second = weight * max[axis];
    near += Math.min(first, second);
    far += Math.max(first, second);
  }
  return [near, far];
}

/** The depth range follows visible geometry independently of the XY camera fit. */
export function depthToClip(modelToView: Mat4, near: number, far: number): Float32Array {
  const center = (near + far) / 2;
  // Leave space at the clip planes for floating-point roundoff.
  const span = Math.max(far - near, Math.abs(center) * 2 ** -18, 1e-30);
  const scale = 1.8 / span;
  return new Float32Array([
    modelToView[2] * scale,
    modelToView[6] * scale,
    modelToView[10] * scale,
    (modelToView[14] - center) * scale,
  ]);
}
