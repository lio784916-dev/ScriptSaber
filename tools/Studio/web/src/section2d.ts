import type { RenderScene, RenderSection, SectionControl, SourceRange } from "./protocol";
import {
  computeGridLinesMm,
  computeSectionViewport,
  controlAxisEditability,
  controlSourceRanges,
  describeControlReadonlyReason,
  mmToSvg,
  type ControlEditability,
  type SectionViewport,
} from "./section2d-math";

const SVG_NS = "http://www.w3.org/2000/svg";

export interface Section2dCallbacks {
  onSelectControl(control: SectionControl, ranges: readonly SourceRange[]): void;
  onJumpToRanges(ranges: readonly SourceRange[]): void;
  onBeginDrag(control: SectionControl, stop: number, isCurrent: () => boolean): Promise<number | null>;
  onPreviewDrag(
    editId: number,
    sequence: number,
    xMm: number | null,
    yMm: number | null,
    isCurrent: () => boolean,
  ): Promise<{ committable: boolean } | null>;
  onCommitDrag(editId: number, sequence: number, revision: number): Promise<boolean>;
  onCancelDrag(editId: number): Promise<void>;
}

interface DragPosition {
  xMm: number | null;
  yMm: number | null;
}

interface ActiveDrag {
  control: SectionControl;
  stop: number;
  pointerId: number;
  viewport: SectionViewport;
  axis: ControlEditability;
  toSvg: DOMMatrix;
  startClientX: number;
  startClientY: number;
  lastClientDelta: readonly [number, number];
  moved: boolean;
  editId: number | null;
  sequence: number;
  committableSequence: number | null;
  target: DragPosition;
  queued: DragPosition | null;
  draining: Promise<void> | null;
  rafId: number | null;
  finishing: Promise<void> | null;
  cancelled: boolean;
  committing: boolean;
}

export class Section2dView {
  private readonly pane = el<HTMLElement>("section-2d-pane");
  private readonly meta = el<HTMLElement>("section-2d-meta");
  private readonly coords = el<HTMLElement>("section-2d-coords");
  private readonly svg = el<SVGSVGElement>("section-2d-svg");
  private readonly notice = el<HTMLElement>("section-2d-notice");
  private readonly resizeObserver: ResizeObserver;
  private readonly listeners = new AbortController();

  private scene: RenderScene | null = null;
  private selectedKey: string | null = null;
  private locked = true;
  private activeDrag: ActiveDrag | null = null;
  private disposed = false;

  constructor(private readonly callbacks: Section2dCallbacks) {
    this.resizeObserver = new ResizeObserver(() => this.redraw());
    this.resizeObserver.observe(this.pane);
    this.bindEvents();
  }

  setDisabled(disabled: boolean) {
    if (this.locked === disabled) return;
    this.locked = disabled;
    for (const handle of this.svg.querySelectorAll(".section-handle")) {
      handle.setAttribute("aria-disabled", String(disabled));
      handle.setAttribute("tabindex", disabled ? "-1" : "0");
    }
    const jump = this.notice.querySelector("button");
    if (jump) jump.disabled = disabled;
  }

  render(scene: RenderScene) {
    this.scene = scene;
    this.redraw();
  }

  clearSelection() {
    this.selectedKey = null;
    this.hideNotice();
    this.redraw();
  }

  async cancelActiveDrag(): Promise<void> {
    if (this.activeDrag) await this.finishDrag(this.activeDrag, true);
  }

  hasActiveDrag(): boolean {
    return this.activeDrag !== null;
  }

  dispose() {
    this.disposed = true;
    this.resizeObserver.disconnect();
    this.listeners.abort();
    void this.cancelActiveDrag();
  }

  private bindEvents() {
    const { signal } = this.listeners;
    this.pane.addEventListener("pointerdown", (event) => {
      if (this.locked) event.preventDefault();
    }, { capture: true, signal });
    this.svg.addEventListener("pointermove", (event) => {
      const drag = this.activeDrag;
      if (!drag || drag.finishing || drag.pointerId !== event.pointerId) return;
      this.trackPointer(drag, event);
      if (drag.queued && drag.rafId === null) {
        drag.rafId = requestAnimationFrame(() => {
          drag.rafId = null;
          this.drainPreview(drag);
        });
      }
    }, { signal });

    const onPointerDone = (event: PointerEvent, cancelled: boolean) => {
      const drag = this.activeDrag;
      if (!drag || drag.finishing || drag.pointerId !== event.pointerId) return;
      if (!cancelled) this.trackPointer(drag, event);
      void this.finishDrag(drag, cancelled);
    };

    this.svg.addEventListener("pointerup", (event) => onPointerDone(event, false), { signal });
    this.svg.addEventListener("pointercancel", (event) => onPointerDone(event, true), { signal });
    this.svg.addEventListener("lostpointercapture", (event) => onPointerDone(event, true), { signal });
    window.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && !this.locked && this.activeDrag) {
        event.preventDefault();
        void this.cancelActiveDrag();
      }
    }, { signal });
  }

  private redraw() {
    const scene = this.scene;
    const section = scene?.section ?? null;
    if (this.disposed) return;
    if (!scene || !section) {
      this.meta.textContent = "No 2D section at this stop";
      this.coords.textContent = "";
      this.svg.replaceChildren();
      this.svg.dataset.sectionState = "empty";
      return;
    }

    const rect = this.svg.getBoundingClientRect();
    const widthPx = Math.max(120, Math.round(rect.width) || 320);
    const heightPx = Math.max(120, Math.round(rect.height) || 320);
    const viewport = this.activeDrag?.viewport ?? computeSectionViewport(section, widthPx, heightPx);
    this.svg.setAttribute("viewBox", `0 0 ${viewport.widthPx} ${viewport.heightPx}`);
    this.svg.dataset.sectionState = section.closed ? "closed" : "open";

    const sectionTitle = section.name ?? "section";
    const statusLabel = section.closed ? "Closed" : "Open";
    this.meta.textContent = `${sectionTitle} · ${statusLabel} · ${section.pointsM.length} pts`;

    const children: SVGElement[] = [];
    const grid = computeGridLinesMm(viewport);
    this.appendGrid(children, viewport, grid);
    this.appendContour(children, section, viewport);
    this.appendTangents(children, section, viewport);
    const selected = this.appendControls(children, section, viewport, scene.source.stale);
    this.coords.textContent = selected
      ? `${selected.role}: (${formatMm(selected.positionMm[0])}, ${formatMm(selected.positionMm[1])})`
      : `Grid ${grid.stepMm} mm`;
    this.svg.replaceChildren(...children);
  }

  private appendGrid(out: SVGElement[], viewport: SectionViewport, grid: ReturnType<typeof computeGridLinesMm>) {
    const group = svgEl("g", { class: "section-grid" });

    for (const xMm of grid.xs) {
      const [svgX] = mmToSvg(viewport, xMm, 0);
      group.append(svgEl("line", {
        x1: svgX,
        y1: 0,
        x2: svgX,
        y2: viewport.heightPx,
        class: xMm === 0 ? "section-axis-line" : "section-grid-line",
      }));
    }
    for (const yMm of grid.ys) {
      const [, svgY] = mmToSvg(viewport, 0, yMm);
      group.append(svgEl("line", {
        x1: 0,
        y1: svgY,
        x2: viewport.widthPx,
        y2: svgY,
        class: yMm === 0 ? "section-axis-line" : "section-grid-line",
      }));
    }
    const [originX, originY] = mmToSvg(viewport, 0, 0);
    group.append(svgEl("circle", {
      cx: originX,
      cy: originY,
      r: 2.5,
      class: "section-origin",
    }));
    out.push(group);
  }

  private appendContour(out: SVGElement[], section: RenderSection, viewport: SectionViewport) {
    if (section.pointsM.length === 0) return;
    const points = section.pointsM.map(([xm, ym]) => {
      const [sx, sy] = mmToSvg(viewport, xm * 1000, ym * 1000);
      return `${sx.toFixed(2)},${sy.toFixed(2)}`;
    });
    if (section.pointsM.length === 1) {
      const [sx, sy] = mmToSvg(viewport, section.pointsM[0][0] * 1000, section.pointsM[0][1] * 1000);
      out.push(svgEl("circle", {
        cx: sx,
        cy: sy,
        r: 3,
        class: "section-contour-point",
      }));
      return;
    }
    out.push(svgEl(section.closed ? "polygon" : "polyline", {
      points: points.join(" "),
      class: "section-contour",
      "data-closed": String(section.closed),
    }));
  }

  private appendTangents(out: SVGElement[], section: RenderSection, viewport: SectionViewport) {
    const group = svgEl("g", { class: "section-tangents" });
    let lastAnchor: SectionControl | null = null;
    const byStep = new Map<number, SectionControl[]>();
    for (const control of section.controls) {
      const list = byStep.get(control.step) ?? [];
      list.push(control);
      byStep.set(control.step, list);
    }
    for (const controls of byStep.values()) {
      const c1 = controls.find((c) => c.role === "control1");
      const c2 = controls.find((c) => c.role === "control2");
      const end = controls.find((c) => c.role === "end" || c.role === "point");
      if (c1 && lastAnchor) {
        const [x1, y1] = mmToSvg(viewport, lastAnchor.positionMm[0], lastAnchor.positionMm[1]);
        const [x2, y2] = mmToSvg(viewport, c1.positionMm[0], c1.positionMm[1]);
        group.append(svgEl("line", { x1, y1, x2, y2, class: "section-tangent" }));
      }
      if (c2 && end) {
        const [x1, y1] = mmToSvg(viewport, end.positionMm[0], end.positionMm[1]);
        const [x2, y2] = mmToSvg(viewport, c2.positionMm[0], c2.positionMm[1]);
        group.append(svgEl("line", { x1, y1, x2, y2, class: "section-tangent" }));
      }
      if (end) {
        lastAnchor = end;
      } else if (controls.length === 1) {
        lastAnchor = controls[0];
      }
    }
    out.push(group);
  }

  private appendControls(
    out: SVGElement[],
    section: RenderSection,
    viewport: SectionViewport,
    stale: boolean,
  ) {
    const group = svgEl("g", { class: "section-controls" });
    let activeSelectedControl: SectionControl | null = null;

    for (const control of section.controls) {
      const key = controlKey(control);
      const axis = stale ? { x: false, y: false, editable: false } : controlAxisEditability(control);
      const selected = key === this.selectedKey;
      if (selected) activeSelectedControl = control;

      const [cx, cy] = mmToSvg(viewport, control.positionMm[0], control.positionMm[1]);
      const handleGroup = svgEl("g", {
        class: "section-handle",
        "data-testid": "section-control",
        "data-step": control.step,
        "data-role": control.role,
        "data-editable": String(axis.editable),
        "data-selected": String(selected),
        tabindex: this.locked ? -1 : 0,
        role: "button",
        "aria-disabled": String(this.locked),
        "aria-label": `${control.role} at (${control.positionMm[0].toFixed(1)}mm, ${control.positionMm[1].toFixed(1)}mm)`,
      });

      handleGroup.append(svgEl("circle", {
        cx,
        cy,
        r: 12,
        class: "section-handle-hit",
      }));

      if (selected) {
        handleGroup.append(svgEl("circle", {
          cx,
          cy,
          r: 8.5,
          class: "section-handle-ring",
        }));
      }

      if (axis.editable) {
        handleGroup.append(svgEl("circle", {
          cx,
          cy,
          r: control.role.startsWith("control") ? 4.5 : 5.5,
          class: "section-handle-dot",
        }));
      } else {
        const size = 8;
        handleGroup.append(svgEl("rect", {
          x: cx - size / 2,
          y: cy - size / 2,
          width: size,
          height: size,
          transform: `rotate(45 ${cx} ${cy})`,
          class: "section-handle-readonly",
        }));
      }

      handleGroup.addEventListener("pointerdown", (event) => {
        if (this.locked || !event.isPrimary || event.button !== 0) return;
        event.preventDefault();
        event.stopPropagation();
        this.handleControlPointerDown(control, axis, viewport, stale, event);
      });

      handleGroup.addEventListener("keydown", (event) => {
        if (this.locked || this.activeDrag) return;
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          this.selectControl(control, stale, true);
        }
      });

      group.append(handleGroup);
    }

    out.push(group);
    return activeSelectedControl;
  }

  private handleControlPointerDown(
    control: SectionControl,
    axis: ControlEditability,
    viewport: SectionViewport,
    stale: boolean,
    event: PointerEvent,
  ) {
    if (this.activeDrag) return;
    const stop = this.scene?.source.stop;
    const screenMatrix = this.svg.getScreenCTM();
    if (axis.editable && stop !== undefined && screenMatrix) {
      this.activeDrag = {
        control,
        stop,
        pointerId: event.pointerId,
        viewport,
        axis,
        toSvg: screenMatrix.inverse(),
        startClientX: event.clientX,
        startClientY: event.clientY,
        lastClientDelta: [0, 0],
        moved: false,
        editId: null,
        sequence: 0,
        committableSequence: null,
        target: { xMm: null, yMm: null },
        queued: null,
        draining: null,
        rafId: null,
        finishing: null,
        cancelled: false,
        committing: false,
      };
      this.svg.setPointerCapture(event.pointerId);
    }
    this.selectControl(control, stale, false);
  }

  private trackPointer(drag: ActiveDrag, event: PointerEvent) {
    const clientDx = event.clientX - drag.startClientX;
    const clientDy = event.clientY - drag.startClientY;
    const [previousDx, previousDy] = drag.lastClientDelta;
    // A modifier release alone should leave the displayed point in place.
    if (event.type === "pointerup" && clientDx === previousDx && clientDy === previousDy) return;
    drag.lastClientDelta = [clientDx, clientDy];
    if (!drag.moved) {
      if (distanceSq(drag.axis.x ? clientDx : 0, drag.axis.y ? clientDy : 0) < 4) return;
      drag.moved = true;
      this.svg.dataset.dragging = "true";
    }

    const { a, b, c, d } = drag.toSvg;
    const deltaX = (a * clientDx + c * clientDy) / drag.viewport.scalePxPerMm;
    const deltaY = -(b * clientDx + d * clientDy) / drag.viewport.scalePxPerMm;
    const precision = event.shiftKey ? 1 : 10;
    const snap = (value: number) => Math.round(value * precision) / precision;
    const coordinate = (editable: boolean, origin: number, delta: number) => {
      if (!editable || snap(delta) === 0) return null;
      const next = snap(origin + delta);
      return next === origin ? null : next;
    };
    const [originX, originY] = drag.control.positionMm;
    const xMm = coordinate(drag.axis.x, originX, deltaX);
    const yMm = coordinate(drag.axis.y, originY, deltaY);
    if (xMm === drag.target.xMm && yMm === drag.target.yMm) return;
    drag.target = { xMm, yMm };
    drag.queued = drag.target;
  }

  private drainPreview(drag: ActiveDrag): Promise<void> | null {
    if (!drag.draining && drag.queued && !drag.cancelled) {
      drag.draining = this.sendPreviews(drag).finally(() => { drag.draining = null; });
    }
    return drag.draining;
  }

  private async sendPreviews(drag: ActiveDrag) {
    const isCurrent = () => this.activeDrag === drag && !drag.cancelled && !this.disposed;
    while (isCurrent() && drag.queued) {
      const { xMm, yMm } = drag.queued;
      drag.queued = null;
      drag.committableSequence = null;
      if (xMm === null && yMm === null) {
        // Returning to the origin restores the exact source, including unsnapped values.
        await this.cancelEdit(drag);
        continue;
      }
      if (drag.editId === null) {
        drag.editId = await this.callbacks.onBeginDrag(drag.control, drag.stop, isCurrent);
        if (!isCurrent() || drag.editId === null) return;
        if (drag.queued) continue;
      }
      const sequence = ++drag.sequence;
      const ack = await this.callbacks.onPreviewDrag(drag.editId, sequence, xMm, yMm, isCurrent);
      if (ack?.committable) drag.committableSequence = sequence;
    }
  }

  private finishDrag(drag: ActiveDrag, cancelled: boolean): Promise<void> {
    if (cancelled && !drag.committing) drag.cancelled = true;
    if (drag.finishing) return drag.finishing;

    if (drag.rafId !== null) {
      cancelAnimationFrame(drag.rafId);
      drag.rafId = null;
    }
    drag.finishing = this.completeDrag(drag);
    this.releasePointer(drag.pointerId);
    delete this.svg.dataset.dragging;
    return drag.finishing;
  }

  private async completeDrag(drag: ActiveDrag) {
    try {
      await (drag.cancelled ? drag.draining : this.drainPreview(drag));
      if (!drag.cancelled && drag.editId !== null && drag.committableSequence !== null) {
        drag.committing = true;
        if (await this.callbacks.onCommitDrag(drag.editId, drag.committableSequence, drag.control.revision)) {
          drag.editId = null;
        }
      }
    } finally {
      try {
        await this.cancelEdit(drag);
      } finally {
        this.activeDrag = null;
        this.redraw();
      }
    }
  }

  private async cancelEdit(drag: ActiveDrag) {
    const editId = drag.editId;
    drag.editId = null;
    if (editId !== null) await this.callbacks.onCancelDrag(editId);
  }

  private selectControl(control: SectionControl, stale: boolean, jump: boolean) {
    this.selectedKey = controlKey(control);
    const { primary, references } = controlSourceRanges(control);
    const allRanges = [primary, ...references];
    const jumpRanges = stale ? [] : references.length > 0 ? references : [primary];
    this.callbacks.onSelectControl(control, stale ? [] : allRanges);
    if (jump && jumpRanges.length > 0) this.callbacks.onJumpToRanges(jumpRanges);
    const axis = controlAxisEditability(control);
    if (stale || !axis.x || !axis.y) {
      this.showNotice(describeControlReadonlyReason(control, stale), jumpRanges);
    } else {
      this.hideNotice();
    }
    this.redraw();
  }

  private showNotice(message: string, ranges: readonly SourceRange[]) {
    this.notice.hidden = false;
    const text = document.createElement("span");
    text.textContent = message;
    this.notice.replaceChildren(text);
    if (ranges.length === 0) return;
    const jumpButton = document.createElement("button");
    jumpButton.disabled = this.locked;
    jumpButton.type = "button";
    jumpButton.dataset.testid = "section-2d-jump";
    jumpButton.textContent = "Show in source";
    jumpButton.addEventListener("click", () => this.callbacks.onJumpToRanges(ranges));
    this.notice.append(jumpButton);
  }

  private hideNotice() {
    this.notice.hidden = true;
    this.notice.replaceChildren();
  }

  private releasePointer(pointerId: number) {
    if (this.svg.hasPointerCapture?.(pointerId)) {
      this.svg.releasePointerCapture(pointerId);
    }
  }
}

function controlKey(control: SectionControl): string {
  return `${control.step}:${control.role}`;
}

function formatMm(value: number): string {
  return `${Number(value.toFixed(1))}mm`;
}

function distanceSq(dx: number, dy: number): number {
  return dx * dx + dy * dy;
}

function svgEl<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | number>,
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [key, value] of Object.entries(attrs)) {
    node.setAttribute(key, String(value));
  }
  return node;
}

function el<T extends HTMLElement | SVGElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Missing 2D section element #${id}.`);
  return found as T;
}
