export type Vector2 = readonly [number, number];
export type Vector3 = readonly [number, number, number];
export type RgbSrgb = readonly [number, number, number];
export type SaberSide = "left" | "right";

export const POSITION_LIMIT_M = 1_000_000;
export const MIN_CAMERA_DISTANCE_M = 0.01;
export const ROTATION_LIMIT_DEG = 360;

export interface CameraState {
  targetM: Vector3;
  yawDeg: number;
  pitchDeg: number;
  rollDeg: number;
  distanceM: number;
}

export interface SaberPose {
  visible: boolean;
  positionM: Vector3;
  rotationDeg: Vector3;
  speedMps: number;
}

export type TrailKind = "plane" | "stock" | "line";

interface TrailBase {
  name: string;
  blend: "additive" | "alpha";
  /** Distant-to-near draw order across both hands. */
  order: number;
  /** Older samples first. */
  colorsSrgb: RgbSrgb[];
  emission: number;
  bloomAlphas: number[];
  /** Older samples first. */
  intensity: number[];
}

export interface RibbonTrail extends TrailBase {
  kind: "plane" | "stock";
  bottomM: Vector3[];
  topM: Vector3[];
}

export interface LineTrail extends TrailBase {
  kind: "line";
  centerM: Vector3[];
  widthM: number;
}

export type RenderTrail = RibbonTrail | LineTrail;

export interface SwingState {
  enabled: boolean;
  ebpm: number;
  timeS: number;
}

export interface SurfaceStripes {
  kind: "stripes";
  axis: "u" | "v";
  repeat: number;
  colorsSrgb: readonly [RgbSrgb, RgbSrgb];
}

export interface SurfaceNoiseTexture {
  kind: "noise";
  scaleM: number;
  seed: number;
  range: readonly [number, number];
}

export type SurfaceTexture = SurfaceStripes | SurfaceNoiseTexture;

export interface SurfaceNormalMap {
  scaleM: number;
  seed: number;
  heightM: number;
}

export interface MatCapLight {
  direction: Vector3;
  cosWidth: number;
  intensity: number;
  colorSrgb: RgbSrgb;
}

export interface SurfaceMatCap {
  colorSrgb: RgbSrgb;
  lights: readonly MatCapLight[];
}

export interface MeshSurface {
  texture: SurfaceTexture | null;
  normalMap: SurfaceNormalMap | null;
  matcap: SurfaceMatCap | null;
}

export interface SourceRange {
  revision: number;
  start: number;
  end: number;
}

export interface ByteSpan {
  start: number;
  end: number;
}

export interface EditableCoordinate {
  start: number;
  end: number;
  unit: "mm" | "cm" | "m";
}

export interface CoordinateReference {
  reference: ByteSpan;
  binding: ByteSpan;
}

export interface CoordinateProvenance {
  expression: ByteSpan;
  editable: EditableCoordinate | null;
  references: readonly CoordinateReference[];
}

export interface StepEntry {
  stop: number;
  line: number;
  column: number;
  target: string;
  operation: string;
  nameSpan: ByteSpan;
  callSpan: ByteSpan;
}

export interface StepsResponse {
  steps: readonly StepEntry[];
  revision?: number;
  currentRevision?: number;
  stop?: number;
  stale?: boolean;
  readOnly?: boolean;
  stopResetReason?: string;
}

export interface BeginDragResponse {
  editId: number;
}

export interface PreviewDragResponse {
  revision: number;
  currentRevision?: number;
  draftRevision?: number;
  stop: number;
  editId: number;
  sequence: number;
  committable?: boolean;
}

export interface CommitEditResponse {
  revision: number;
  currentRevision?: number;
  stop: number;
}

export interface PasteCommandReply {
  line: number;
  command: string;
  result: unknown;
}

export interface PasteCommandsResponse {
  commands: readonly PasteCommandReply[];
}

export interface SceneOperation {
  revision: number;
  stop: number;
  line: number;
  column: number;
  target: string;
  operation: string;
  nameSpan: SourceRange;
  callSpan: SourceRange;
}

export interface SceneHalt {
  revision: number;
  range: SourceRange;
  line: number;
  column: number;
  message: string;
  operation: {
    name: string;
    nameRange: SourceRange;
    target: string | null;
  } | null;
}

export interface SceneMesh {
  name: string;
  creationStop: number;
  positionsM: Vector3[];
  normals: Vector3[];
  uvs: Vector2[];
  indices: number[];
  baseColorSource: "playerColor" | "fixedSrgb";
  baseColorSrgb: RgbSrgb;
  frameColorSrgb: RgbSrgb | null;
  colorSrgb: RgbSrgb;
  emission: number;
  surface: MeshSurface | null;
  provenance: SceneOperation[];
}

export interface RenderHand {
  pose: SaberPose;
  configuredPose: SaberPose;
  frameError: string | null;
  meshes: SceneMesh[];
  trails: RenderTrail[];
}

export interface MotionFrameColor {
  creationStop: number;
  colorSrgb: RgbSrgb;
}

export interface MotionHand {
  pose: SaberPose;
  frameColors: MotionFrameColor[];
  frameError: string | null;
  trails: RenderTrail[];
}

export interface MotionResponse {
  timeS: number;
  hands: {
    left: MotionHand;
    right: MotionHand;
  };
}

export interface SceneSource {
  displayedRevision: number;
  currentRevision: number;
  draftRevision: number | null;
  stop: number;
  totalSteps: number;
  requestedStop: number;
  requestedRevision: number;
  stale: boolean;
  readOnly: boolean;
  stopResetReason: string | null;
  cursorByteOffset: number | null;
}

export interface SectionControl {
  step: number;
  role: string;
  revision: number;
  positionM: Vector2;
  positionMm: Vector2;
  coordinates: readonly [EditableCoordinate | null, EditableCoordinate | null];
  argument: ByteSpan;
  roleSpan: ByteSpan | null;
  provenance: readonly [CoordinateProvenance, CoordinateProvenance];
  readOnly: boolean;
}

export interface RenderSection {
  name: string | null;
  pointsM: Vector2[];
  closed: boolean;
  controls: SectionControl[];
  provenance: SceneOperation[];
}

export interface RenderScene {
  source: SceneSource;
  camera: CameraState;
  hands: {
    left: RenderHand;
    right: RenderHand;
  };
  frameEnabled: boolean;
  frameProgramAvailable: boolean;
  swing: SwingState;
  section: RenderSection | null;
  highlight: SceneOperation | null;
  evaluationStopped: SceneHalt | null;
}

export interface SpeedCommandResponse {
  side: SaberSide;
  speedMps: number;
}

export interface FrameCommandResponse {
  enabled: boolean;
}

export function normalizeAngleDeg(degrees: number): number {
  if (!Number.isFinite(degrees)) {
    throw new RangeError("Angle in degrees must be finite.");
  }
  const wrapped = ((((degrees + 180) % 360) + 360) % 360) - 180;
  const normalized = wrapped === -180 ? 180 : wrapped;
  return normalized === 0 ? 0 : normalized;
}

export function formatNumber(value: number, label: string): string {
  if (!Number.isFinite(value)) {
    throw new RangeError(`${label} must be finite.`);
  }
  const rounded = Number(value.toFixed(6));
  return String(rounded === 0 ? 0 : rounded);
}

function assertBounded(value: number, min: number, max: number, label: string): number {
  if (!Number.isFinite(value) || value < min || value > max) {
    throw new RangeError(`${label} must be between ${min} and ${max}.`);
  }
  return value;
}

export function formatCameraSetCommand(camera: CameraState): string {
  const yaw = assertBounded(camera.yawDeg, -ROTATION_LIMIT_DEG, ROTATION_LIMIT_DEG, "camera yaw");
  const pitch = assertBounded(camera.pitchDeg, -ROTATION_LIMIT_DEG, ROTATION_LIMIT_DEG, "camera pitch");
  const roll = assertBounded(camera.rollDeg, -ROTATION_LIMIT_DEG, ROTATION_LIMIT_DEG, "camera roll");
  const distance = assertBounded(
    camera.distanceM,
    MIN_CAMERA_DISTANCE_M,
    POSITION_LIMIT_M,
    "camera distance",
  );
  const [x, y, z] = camera.targetM.map((component, index) =>
    assertBounded(component, -POSITION_LIMIT_M, POSITION_LIMIT_M, `camera target[${index}]`),
  );
  return [
    "camera set",
    formatNumber(yaw, "camera yaw"),
    formatNumber(pitch, "camera pitch"),
    formatNumber(roll, "camera roll"),
    formatNumber(distance, "camera distance"),
    formatNumber(x, "camera target X"),
    formatNumber(y, "camera target Y"),
    formatNumber(z, "camera target Z"),
  ].join(" ");
}

export function formatPoseSetCommand(side: SaberSide, pose: Omit<SaberPose, "speedMps">): string {
  const [x, y, z] = pose.positionM.map((component, index) =>
    assertBounded(component, -POSITION_LIMIT_M, POSITION_LIMIT_M, `${side} position[${index}]`),
  );
  const [rx, ry, rz] = pose.rotationDeg.map((component, index) =>
    assertBounded(component, -ROTATION_LIMIT_DEG, ROTATION_LIMIT_DEG, `${side} rotation[${index}]`),
  );
  return [
    "pose",
    side,
    "set",
    pose.visible ? "true" : "false",
    formatNumber(x, `${side} position X`),
    formatNumber(y, `${side} position Y`),
    formatNumber(z, `${side} position Z`),
    formatNumber(rx, `${side} rotation X`),
    formatNumber(ry, `${side} rotation Y`),
    formatNumber(rz, `${side} rotation Z`),
  ].join(" ");
}

export function formatSpeedCommand(side: SaberSide, speedMps: number): string {
  if (!Number.isFinite(speedMps) || speedMps < 0) {
    throw new RangeError(`${side} saber speed must be finite and nonnegative.`);
  }
  return `speed ${side} ${formatNumber(speedMps, `${side} speed`)}`;
}

export function formatFrameCommand(enabled: boolean): string {
  return enabled ? "frame on" : "frame off";
}

export function formatSwingEnabledCommand(enabled: boolean): string {
  return enabled ? "swing on" : "swing off";
}

export function formatSwingEbpmCommand(ebpm: number): string {
  assertBounded(ebpm, 30, 600, "swing eBPM");
  return `swing ebpm ${formatNumber(ebpm, "swing eBPM")}`;
}

export function formatSwingTimeCommand(timeS: number): string {
  assertBounded(timeS, 0, 3600, "swing time");
  return `swing time ${formatNumber(timeS, "swing time")}`;
}

export function formatMotionCommand(timeS: number): string {
  if (!Number.isFinite(timeS) || timeS < 0) {
    throw new RangeError("motion time must be finite and nonnegative.");
  }
  return `motion ${formatNumber(timeS, "motion time")}`;
}

function assertNonnegativeInt(value: number, label: string): number {
  if (!Number.isInteger(value) || value < 0) {
    throw new RangeError(`${label} must be a nonnegative integer.`);
  }
  return value;
}

export function formatStepCommand(stop: number): string {
  return `step ${assertNonnegativeInt(stop, "stop")}`;
}

export function formatBeginDragCommand(
  baseRevision: number,
  displayedRevision: number,
  stop: number,
  step: number,
  role: string,
): string {
  if (!role || /\s/.test(role)) {
    throw new RangeError("control role must be a non-empty token.");
  }
  return [
    "begin-drag",
    assertNonnegativeInt(baseRevision, "base revision"),
    assertNonnegativeInt(displayedRevision, "displayed revision"),
    assertNonnegativeInt(stop, "stop"),
    assertNonnegativeInt(step, "control step"),
    role,
  ].join(" ");
}

export function formatPreviewDragCommand(
  editId: number,
  sequence: number,
  xMm: number | null,
  yMm: number | null,
): string {
  if (xMm === null && yMm === null) {
    throw new RangeError("preview-drag requires at least one coordinate in millimeters.");
  }
  const formatAxis = (value: number | null, label: string): string =>
    value === null ? "-" : formatNumber(value, label);
  return [
    "preview-drag",
    assertNonnegativeInt(editId, "edit ID"),
    assertNonnegativeInt(sequence, "sequence"),
    formatAxis(xMm, "preview X (mm)"),
    formatAxis(yMm, "preview Y (mm)"),
  ].join(" ");
}

export function formatCommitEditCommand(editId: number, sequence: number): string {
  return `commit-edit ${assertNonnegativeInt(editId, "edit ID")} ${assertNonnegativeInt(sequence, "sequence")}`;
}

export function formatCancelEditCommand(editId: number): string {
  return `cancel-edit ${assertNonnegativeInt(editId, "edit ID")}`;
}

export function formatPasteSourceCommand(baseRevision: number, text: string): string {
  return `paste-source ${assertNonnegativeInt(baseRevision, "base revision")} ${JSON.stringify(text)}`;
}

export function formatPasteCommandsCommand(commandsText: string): string {
  return `paste-commands ${JSON.stringify(commandsText)}`;
}
