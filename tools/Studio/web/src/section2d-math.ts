import type { RenderSection, SectionControl, SourceRange, Vector2 } from "./protocol";

export type PreviewViewMode = "3d" | "2d" | "split";
export type UserViewMode = "auto" | PreviewViewMode;

export interface SectionViewport {
  centerMm: Vector2;
  scalePxPerMm: number;
  widthPx: number;
  heightPx: number;
}

export interface ControlEditability {
  x: boolean;
  y: boolean;
  editable: boolean;
}

export function resolveViewMode(
  userMode: UserViewMode,
  hasMeshes: boolean,
  hasSection: boolean,
): PreviewViewMode {
  if (userMode !== "auto") return userMode;
  if (!hasMeshes && hasSection) return "2d";
  return "3d";
}

export function computeSectionViewport(
  section: RenderSection | null,
  widthPx: number,
  heightPx: number,
  paddingPx = 28,
): SectionViewport {
  const safeWidth = Math.max(1, widthPx);
  const safeHeight = Math.max(1, heightPx);
  const innerWidth = Math.max(16, safeWidth - paddingPx * 2);
  const innerHeight = Math.max(16, safeHeight - paddingPx * 2);

  let minX = 0;
  let maxX = 0;
  let minY = 0;
  let maxY = 0;

  if (section) {
    for (const [xm, ym] of section.pointsM) {
      const x = xm * 1000;
      const y = ym * 1000;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
    for (const control of section.controls) {
      const [x, y] = control.positionMm;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
  }

  const spanX = Math.max(maxX - minX, 20);
  const spanY = Math.max(maxY - minY, 20);
  const scalePxPerMm = Math.min(innerWidth / spanX, innerHeight / spanY);

  return {
    centerMm: [(minX + maxX) / 2, (minY + maxY) / 2],
    scalePxPerMm,
    widthPx: safeWidth,
    heightPx: safeHeight,
  };
}

export function mmToSvg(
  viewport: SectionViewport,
  xMm: number,
  yMm: number,
): readonly [number, number] {
  return [
    viewport.widthPx / 2 + (xMm - viewport.centerMm[0]) * viewport.scalePxPerMm,
    viewport.heightPx / 2 - (yMm - viewport.centerMm[1]) * viewport.scalePxPerMm,
  ];
}

export function svgToMm(
  viewport: SectionViewport,
  svgX: number,
  svgY: number,
): readonly [number, number] {
  return [
    viewport.centerMm[0] + (svgX - viewport.widthPx / 2) / viewport.scalePxPerMm,
    viewport.centerMm[1] - (svgY - viewport.heightPx / 2) / viewport.scalePxPerMm,
  ];
}

export function computeGridLinesMm(
  viewport: SectionViewport,
  baseStepMm = 10,
): { stepMm: number; xs: number[]; ys: number[] } {
  const halfW = viewport.widthPx / (2 * viewport.scalePxPerMm);
  const halfH = viewport.heightPx / (2 * viewport.scalePxPerMm);
  const minX = viewport.centerMm[0] - halfW;
  const maxX = viewport.centerMm[0] + halfW;
  const minY = viewport.centerMm[1] - halfH;
  const maxY = viewport.centerMm[1] + halfH;

  let stepMm = baseStepMm;
  while ((maxX - minX) / stepMm > 36 || (maxY - minY) / stepMm > 36) {
    stepMm *= 5;
  }

  const rangeLines = (min: number, max: number): number[] => {
    const start = Math.ceil(min / stepMm) * stepMm;
    const end = Math.floor(max / stepMm) * stepMm;
    const values: number[] = [];
    for (let value = start; value <= end + stepMm * 1e-6; value += stepMm) {
      values.push(Math.abs(value) < 1e-9 ? 0 : Number(value.toFixed(6)));
    }
    return values;
  };

  return {
    stepMm,
    xs: rangeLines(minX, maxX),
    ys: rangeLines(minY, maxY),
  };
}

export function controlAxisEditability(control: SectionControl): ControlEditability {
  const x = !control.readOnly && control.coordinates[0] !== null;
  const y = !control.readOnly && control.coordinates[1] !== null;
  return { x, y, editable: x || y };
}

export function controlSourceRanges(control: SectionControl): {
  primary: SourceRange;
  references: SourceRange[];
} {
  const primary: SourceRange = {
    revision: control.revision,
    start: control.argument.start,
    end: control.argument.end,
  };
  const seen = new Set<string>();
  const references: SourceRange[] = [];
  for (const axis of control.provenance) {
    for (const ref of axis.references) {
      const key = `${ref.binding.start}:${ref.binding.end}`;
      if (seen.has(key)) continue;
      seen.add(key);
      references.push({
        revision: control.revision,
        start: ref.binding.start,
        end: ref.binding.end,
      });
    }
  }
  return { primary, references };
}

export function describeControlReadonlyReason(
  control: SectionControl,
  stale: boolean,
): string {
  const label = `${control.role} (step ${control.step})`;
  if (stale) {
    return `${label} is read-only because an older revision is displayed.`;
  }
  const { x, y } = controlAxisEditability(control);
  if (x && y) {
    return `${label} is directly editable.`;
  }
  const lockedAxes: string[] = [];
  let hasBindings = false;
  if (!x) {
    lockedAxes.push("X");
    if (control.provenance[0].references.length > 0) hasBindings = true;
  }
  if (!y) {
    lockedAxes.push("Y");
    if (control.provenance[1].references.length > 0) hasBindings = true;
  }
  const reason = hasBindings ? "an expression or shared binding" : "a non-literal expression";
  if (!x && !y) {
    return `${label} cannot be dragged because both coordinates use ${reason}.`;
  }
  return `${label}: only ${x ? "X" : "Y"} is directly editable (${lockedAxes.join("/")} uses ${reason}).`;
}
