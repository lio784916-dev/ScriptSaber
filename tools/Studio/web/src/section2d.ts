import type { RenderScene, RenderSection, SectionControl, SourceRange } from "./protocol";
import {
  computeGridLinesMm,
  computeSectionViewport,
  controlAxisEditability,
  controlSourceRanges,
  describeControlReadonlyReason,
  mmToSvg,
  svgToMm,
  type ControlEditability,
  type SectionViewport,
} from "./section2d-math";

const SVG_NS = "http://www.w3.org/2000/svg";

export interface Section2dCallbacks {
  onSelectControl(control: SectionControl, ranges: readonly SourceRange[]): void;
  onJumpToRanges(ranges: readonly SourceRange[]): void;
  onBeginDrag(control: SectionControl): Promise<number | null>;
  onPreviewDrag(
    editId: number,
    sequence: number,
    xMm: number | null,
    yMm: number | null,
  ): Promise<{ committable: boolean } | null>;
  onCommitDrag(editId: number, sequence: number): Promise<void>;
  onCancelDrag(editId: number): Promise<void>;
}

interface PendingDragSetup {
  controlKey: string;
  control: SectionControl;
  pointerId: number;
  viewport: SectionViewport;
  axis: ControlEditability;
  startClientX: number;
  startClientY: number;
  latestClientX: number;
  latestClientY: number;
  shiftKey: boolean;
  moved: boolean;
  released: boolean;
  cancelled: boolean;
}

interface ActiveDrag {
  controlKey: string;
  control: SectionControl;
  editId: number;
  pointerId: number;
  viewport: SectionViewport;
  axis: ControlEditability;
  startClientX: number;
  startClientY: number;
  moved: boolean;
  sequence: number;
  latestAcceptedSequence: number | null;
  committable: boolean;
  queued: { xMm: number | null; yMm: number | null } | null;
  draining: Promise<void>;
  rafId: number | null;
  finishing: boolean;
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
  private viewport: SectionViewport | null = null;
  private selectedKey: string | null = null;
  private locked = true;
  private pendingSetup: PendingDragSetup | null = null;
  private activeDrag: ActiveDrag | null = null;
  private disposed = false;

  constructor(private readonly callbacks: Section2dCallbacks) {
    this.resizeObserver = new ResizeObserver(() => this.redraw());
    this.resizeObserver.observe(this.pane);
    this.bindEvents();
  }

  setDisabled(disabled: boolean) {
    this.locked = disabled;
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
    if (this.pendingSetup) {
      this.pendingSetup.cancelled = true;
      this.releasePointer(this.pendingSetup.pointerId);
      this.pendingSetup = null;
    }
    const drag = this.activeDrag;
    if (!drag || drag.finishing) return;
    drag.finishing = true;
    drag.queued = null;
    if (drag.rafId !== null) {
      cancelAnimationFrame(drag.rafId);
      drag.rafId = null;
    }
    this.releasePointer(drag.pointerId);
    delete this.svg.dataset.dragging;
    try {
      await drag.draining;
    } catch {
      // Ignore intermediate preview errors while cancelling.
    }
    this.activeDrag = null;
    try {
      await this.callbacks.onCancelDrag(drag.editId);
    } finally {
      this.redraw();
    }
  }

  dispose() {
    this.disposed = true;
    this.resizeObserver.disconnect();
    this.listeners.abort();
    if (this.activeDrag?.rafId !== null && this.activeDrag?.rafId !== undefined) {
      cancelAnimationFrame(this.activeDrag.rafId);
    }
  }

  private bindEvents() {
    const { signal } = this.listeners;
    this.svg.addEventListener("pointermove", (event) => {
      if (this.pendingSetup && this.pendingSetup.pointerId === event.pointerId) {
        this.pendingSetup.latestClientX = event.clientX;
        this.pendingSetup.latestClientY = event.clientY;
        this.pendingSetup.shiftKey = event.shiftKey;
        if (distanceSq(
          event.clientX - this.pendingSetup.startClientX,
          event.clientY - this.pendingSetup.startClientY,
        ) >= 4) {
          this.pendingSetup.moved = true;
        }
        return;
      }
      const drag = this.activeDrag;
      if (!drag || drag.finishing || drag.pointerId !== event.pointerId) return;
      if (!drag.moved && distanceSq(
        event.clientX - drag.startClientX,
        event.clientY - drag.startClientY,
      ) < 4) {
        return;
      }
      drag.moved = true;
      this.schedulePreviewDrag(drag, event.clientX, event.clientY, event.shiftKey);
    }, { signal });

    const onPointerDone = (event: PointerEvent, cancelled: boolean) => {
      if (this.pendingSetup && this.pendingSetup.pointerId === event.pointerId) {
        this.pendingSetup.latestClientX = event.clientX;
        this.pendingSetup.latestClientY = event.clientY;
        this.pendingSetup.shiftKey = event.shiftKey;
        if (cancelled) this.pendingSetup.cancelled = true;
        else this.pendingSetup.released = true;
        this.releasePointer(event.pointerId);
        return;
      }
      const drag = this.activeDrag;
      if (!drag || drag.finishing || drag.pointerId !== event.pointerId) return;
      void this.finishDrag(drag, cancelled);
    };

    this.svg.addEventListener("pointerup", (event) => onPointerDone(event, false), { signal });
    this.svg.addEventListener("pointercancel", (event) => onPointerDone(event, true), { signal });
    window.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && (this.activeDrag || this.pendingSetup)) {
        event.preventDefault();
        void this.cancelActiveDrag();
      }
    }, { signal });
  }

  private redraw() {
    const scene = this.scene;
    const section = scene?.section ?? null;
    if (!scene || !section) {
      this.viewport = null;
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
    this.viewport = viewport;

    this.svg.setAttribute("viewBox", `0 0 ${widthPx} ${heightPx}`);
    this.svg.dataset.sectionState = section.closed ? "closed" : "open";

    const sectionTitle = section.name ?? "section";
    const statusLabel = section.closed ? "Closed" : "Open";
    this.meta.textContent = `${sectionTitle} · ${statusLabel} · ${section.pointsM.length} pts`;

    const children: SVGElement[] = [];
    this.appendGrid(children, viewport);
    this.appendContour(children, section, viewport);
    this.appendTangents(children, section, viewport);
    this.appendControls(children, section, viewport, scene.source.stale);
    this.svg.replaceChildren(...children);
  }

  private appendGrid(out: SVGElement[], viewport: SectionViewport) {
    const grid = computeGridLinesMm(viewport, 10);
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
      const axis = controlAxisEditability(control);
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
        tabindex: 0,
        role: "button",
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
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          this.selectControl(control, stale, true);
        }
      });

      group.append(handleGroup);
    }

    if (activeSelectedControl) {
      this.coords.textContent = `${activeSelectedControl.role}: (${formatMm(activeSelectedControl.positionMm[0])}, ${formatMm(activeSelectedControl.positionMm[1])})`;
    } else {
      this.coords.textContent = "Grid 10 mm";
    }

    out.push(group);
  }

  private handleControlPointerDown(
    control: SectionControl,
    axis: ControlEditability,
    viewport: SectionViewport,
    stale: boolean,
    event: PointerEvent,
  ) {
    this.selectControl(control, stale, false);
    if (!axis.editable || this.activeDrag || this.pendingSetup) {
      return;
    }

    const setup: PendingDragSetup = {
      controlKey: controlKey(control),
      control,
      pointerId: event.pointerId,
      viewport,
      axis,
      startClientX: event.clientX,
      startClientY: event.clientY,
      latestClientX: event.clientX,
      latestClientY: event.clientY,
      shiftKey: event.shiftKey,
      moved: false,
      released: false,
      cancelled: false,
    };
    this.pendingSetup = setup;
    this.svg.setPointerCapture?.(event.pointerId);

    void this.callbacks.onBeginDrag(control).then(async (editId) => {
      if (this.pendingSetup === setup) {
        this.pendingSetup = null;
      }
      if (editId === null) {
        this.releasePointer(setup.pointerId);
        return;
      }
      if (this.disposed || setup.cancelled) {
        this.releasePointer(setup.pointerId);
        await this.callbacks.onCancelDrag(editId);
        return;
      }

      const drag: ActiveDrag = {
        controlKey: setup.controlKey,
        control: setup.control,
        editId,
        pointerId: setup.pointerId,
        viewport: setup.viewport,
        axis: setup.axis,
        startClientX: setup.startClientX,
        startClientY: setup.startClientY,
        moved: setup.moved,
        sequence: 0,
        latestAcceptedSequence: null,
        committable: false,
        queued: null,
        draining: Promise.resolve(),
        rafId: null,
        finishing: false,
      };
      this.activeDrag = drag;
      this.svg.dataset.dragging = "true";

      if (setup.moved) {
        const coords = this.clientToDragMm(drag, setup.latestClientX, setup.latestClientY, setup.shiftKey);
        drag.queued = coords;
        this.drainPreview(drag);
      }

      if (setup.released) {
        await this.finishDrag(drag, false);
      }
    }).catch(() => {
      if (this.pendingSetup === setup) {
        this.pendingSetup = null;
      }
      this.releasePointer(setup.pointerId);
    });
  }

  private schedulePreviewDrag(
    drag: ActiveDrag,
    clientX: number,
    clientY: number,
    shiftKey: boolean,
  ) {
    drag.queued = this.clientToDragMm(drag, clientX, clientY, shiftKey);
    drag.rafId ??= requestAnimationFrame(() => {
      drag.rafId = null;
      if (!drag.finishing && this.activeDrag === drag) {
        this.drainPreview(drag);
      }
    });
  }

  private drainPreview(drag: ActiveDrag) {
    drag.draining = drag.draining.then(async () => {
      while (drag.queued && !drag.finishing && !this.disposed && this.activeDrag === drag) {
        const next = drag.queued;
        drag.queued = null;
        drag.sequence += 1;
        const seq = drag.sequence;
        const result = await this.callbacks.onPreviewDrag(drag.editId, seq, next.xMm, next.yMm);
        if (result !== null) {
          drag.latestAcceptedSequence = seq;
          drag.committable = result.committable;
        }
      }
    });
  }

  private async finishDrag(drag: ActiveDrag, cancelled: boolean) {
    if (drag.finishing) return;
    drag.finishing = true;
    if (drag.rafId !== null) {
      cancelAnimationFrame(drag.rafId);
      drag.rafId = null;
    }
    this.releasePointer(drag.pointerId);
    delete this.svg.dataset.dragging;

    if (!cancelled && drag.moved && drag.queued) {
      const next = drag.queued;
      drag.queued = null;
      drag.sequence += 1;
      const seq = drag.sequence;
      drag.draining = drag.draining.then(async () => {
        const result = await this.callbacks.onPreviewDrag(drag.editId, seq, next.xMm, next.yMm);
        if (result !== null) {
          drag.latestAcceptedSequence = seq;
          drag.committable = result.committable;
        }
      });
    } else {
      drag.queued = null;
    }

    try {
      await drag.draining;
    } catch {
      // Fall through to cancel if preview failed.
    }

    if (this.activeDrag === drag) {
      this.activeDrag = null;
    }

    if (!cancelled && drag.moved && drag.latestAcceptedSequence !== null && drag.committable) {
      await this.callbacks.onCommitDrag(drag.editId, drag.latestAcceptedSequence);
    } else {
      await this.callbacks.onCancelDrag(drag.editId);
    }
    this.redraw();
  }

  private clientToDragMm(
    drag: ActiveDrag,
    clientX: number,
    clientY: number,
    shiftKey: boolean,
  ): { xMm: number | null; yMm: number | null } {
    const rect = this.svg.getBoundingClientRect();
    const scaleX = rect.width > 0 ? drag.viewport.widthPx / rect.width : 1;
    const scaleY = rect.height > 0 ? drag.viewport.heightPx / rect.height : 1;
    const svgX = (clientX - rect.left) * scaleX;
    const svgY = (clientY - rect.top) * scaleY;
    const [rawX, rawY] = svgToMm(drag.viewport, svgX, svgY);
    const snap = (value: number) => (shiftKey ? Math.round(value) : Math.round(value * 10) / 10);
    return {
      xMm: drag.axis.x ? snap(rawX) : null,
      yMm: drag.axis.y ? snap(rawY) : null,
    };
  }

  private selectControl(control: SectionControl, stale: boolean, jump: boolean) {
    this.selectedKey = controlKey(control);
    const { primary, references } = controlSourceRanges(control);
    const allRanges = [primary, ...references];
    this.callbacks.onSelectControl(control, allRanges);
    if (jump) {
      this.callbacks.onJumpToRanges(references.length > 0 ? references : [primary]);
    }
    const axis = controlAxisEditability(control);
    if (!axis.editable || !axis.x || !axis.y) {
      this.showNotice(
        describeControlReadonlyReason(control, stale),
        references.length > 0 ? references : [primary],
      );
    } else {
      this.hideNotice();
    }
    this.redraw();
  }

  private showNotice(message: string, ranges: readonly SourceRange[]) {
    this.notice.hidden = false;
    const text = document.createElement("span");
    text.textContent = message;
    const jumpButton = document.createElement("button");
    jumpButton.type = "button";
    jumpButton.dataset.testid = "section-2d-jump";
    jumpButton.textContent = "Show in source";
    jumpButton.addEventListener("click", () => this.callbacks.onJumpToRanges(ranges));
    this.notice.replaceChildren(text, jumpButton);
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
