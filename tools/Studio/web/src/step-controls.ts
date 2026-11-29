import type { RenderScene, StepsResponse } from "./protocol";
import { resolveViewMode, type PreviewViewMode, type UserViewMode } from "./section2d-math";

export interface StepControlsCallbacks {
  onSelectStop(stop: number): void | Promise<void>;
  onChangeViewMode(mode: UserViewMode): void | Promise<void>;
}

export class StepControls {
  private readonly stage = el<HTMLElement>("preview-stage");
  private readonly pane3d = el<HTMLElement>("preview-viewport-3d");
  private readonly pane2d = el<HTMLElement>("section-2d-pane");
  private readonly staleBanner = el<HTMLElement>("stale-banner");
  private readonly firstButton = el<HTMLButtonElement>("step-first");
  private readonly prevButton = el<HTMLButtonElement>("step-prev");
  private readonly select = el<HTMLSelectElement>("step-select");
  private readonly nextButton = el<HTMLButtonElement>("step-next");
  private readonly lastButton = el<HTMLButtonElement>("step-last");
  private readonly modeButtons: Record<PreviewViewMode, HTMLButtonElement> = {
    "3d": el<HTMLButtonElement>("preview-mode-3d"),
    "2d": el<HTMLButtonElement>("preview-mode-2d"),
    split: el<HTMLButtonElement>("preview-mode-split"),
  };

  private locked = true;
  private stop = 0;
  private totalSteps = 0;
  private userMode: UserViewMode = "auto";
  private resolvedMode: PreviewViewMode = "3d";
  private stepsKey: string | null = null;

  constructor(private readonly callbacks: StepControlsCallbacks) {
    this.firstButton.addEventListener("click", () => void callbacks.onSelectStop(0));
    this.prevButton.addEventListener("click", () => void callbacks.onSelectStop(Math.max(0, this.stop - 1)));
    this.nextButton.addEventListener("click", () => void callbacks.onSelectStop(Math.min(this.totalSteps, this.stop + 1)));
    this.lastButton.addEventListener("click", () => void callbacks.onSelectStop(this.totalSteps));
    this.select.addEventListener("change", () => {
      const value = Number(this.select.value);
      if (Number.isInteger(value) && value >= 0) {
        void callbacks.onSelectStop(value);
      }
    });

    for (const mode of ["3d", "2d", "split"] as const) {
      this.modeButtons[mode].addEventListener("click", () => {
        this.userMode = mode;
        void callbacks.onChangeViewMode(mode);
      });
    }

    const keepEditorFocus = (event: Event) => {
      if (this.locked) event.preventDefault();
    };
    this.select.closest(".preview-stepbar")?.addEventListener("pointerdown", keepEditorFocus, true);
    this.modeButtons["3d"].parentElement?.addEventListener("pointerdown", keepEditorFocus, true);

    this.applyState();
  }

  setUserViewMode(mode: UserViewMode) {
    this.userMode = mode;
  }

  setDisabled(disabled: boolean) {
    this.locked = disabled;
    this.applyState();
  }

  sync(scene: RenderScene, steps: StepsResponse) {
    this.stop = scene.source.stop;
    this.totalSteps = scene.source.totalSteps;

    const nextKey = `${this.totalSteps}:${steps.steps.map((s) => `${s.stop}:${s.target}.${s.operation}`).join("|")}`;
    if (nextKey !== this.stepsKey) {
      this.stepsKey = nextKey;
      const options = [new Option(`0 / ${this.totalSteps} · Initial`, "0")];
      for (const entry of steps.steps) {
        options.push(new Option(`${entry.stop} / ${this.totalSteps} · ${entry.target}.${entry.operation}`, String(entry.stop)));
      }
      this.select.replaceChildren(...options);
    }
    this.select.value = String(this.stop);

    const hasSection = scene.section !== null;
    // A captured section is the current operation even when earlier meshes are also present.
    this.resolvedMode = resolveViewMode(this.userMode, !hasSection, hasSection);
    this.stage.dataset.viewMode = this.resolvedMode;
    this.pane3d.hidden = this.resolvedMode === "2d";
    this.pane2d.hidden = this.resolvedMode === "3d";

    if (scene.source.stale) {
      const halt = scene.evaluationStopped;
      const detail = halt ? ` · edit error at ${halt.line}:${halt.column}` : "";
      this.staleBanner.textContent = `Read-only older revision r${scene.source.displayedRevision} · stop ${scene.source.stop}/${scene.source.totalSteps}${detail}`;
      this.staleBanner.hidden = false;
    } else {
      this.staleBanner.hidden = true;
      this.staleBanner.textContent = "";
    }

    this.applyState();
  }

  private applyState() {
    this.firstButton.disabled = this.locked || this.stop <= 0;
    this.prevButton.disabled = this.locked || this.stop <= 0;
    this.select.disabled = this.locked || this.totalSteps === 0;
    this.nextButton.disabled = this.locked || this.stop >= this.totalSteps;
    this.lastButton.disabled = this.locked || this.stop >= this.totalSteps;

    for (const mode of ["3d", "2d", "split"] as const) {
      const button = this.modeButtons[mode];
      button.disabled = this.locked;
      button.setAttribute("aria-pressed", String(this.resolvedMode === mode));
    }
  }
}

function el<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Missing step control element #${id}.`);
  return found as T;
}
