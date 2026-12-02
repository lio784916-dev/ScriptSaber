import type { PreviewControl } from "./preview-commands";
import { POSITION_LIMIT_M, ROTATION_LIMIT_DEG, type RenderScene, type SaberPose, type SaberSide } from "./protocol";

export interface PreviewControlsCallbacks {
  onResetView(): void;
  onFrameEnabledChange(enabled: boolean): void | Promise<void>;
  onSpeedChange(side: SaberSide, speedMps: number): void | Promise<void>;
  onPoseChange(side: SaberSide, pose: Omit<SaberPose, "speedMps">): void | Promise<void>;
  onPoseReset(side: SaberSide): void | Promise<void>;
  onSwingEnabledChange(enabled: boolean): void | Promise<void>;
  onSwingEbpmChange(ebpm: number): void | Promise<void>;
  onSwingPlayToggle(): void | Promise<void>;
}

interface PoseInputs {
  visible: HTMLInputElement;
  reset: HTMLButtonElement;
  coordinates: { input: HTMLInputElement; value: number; limit: number }[];
}

export class PreviewControls {
  private readonly resetViewButton = el<HTMLButtonElement>("preview-reset-view");
  private readonly drawerToggle = el<HTMLButtonElement>("preview-controls-toggle");
  private readonly drawer = el<HTMLElement>("preview-controls-drawer");
  private readonly frameToggle = el<HTMLInputElement>("frame-enabled-toggle");
  private readonly swingToggle = el<HTMLInputElement>("swing-enabled-toggle");
  private readonly swingEbpmInput = el<HTMLInputElement>("swing-ebpm-input");
  private readonly swingPlayButton = el<HTMLButtonElement>("swing-play-toggle");
  private readonly speedInputs: Record<SaberSide, { range: HTMLInputElement; output: HTMLOutputElement }> = {
    left: {
      range: el<HTMLInputElement>("speed-left-input"),
      output: el<HTMLOutputElement>("speed-left-value"),
    },
    right: {
      range: el<HTMLInputElement>("speed-right-input"),
      output: el<HTMLOutputElement>("speed-right-value"),
    },
  };
  private readonly poseInputs: Record<SaberSide, PoseInputs> = {
    left: readPoseInputs("left"),
    right: readPoseInputs("right"),
  };

  private locked = true;
  private frameProgramAvailable = false;
  private swingEnabled = false;
  private swingEbpm = 120;
  private swingPlaying = false;
  private readonly rangePointers = new Set<number>();

  constructor(callbacks: PreviewControlsCallbacks) {
    this.resetViewButton.addEventListener("click", () => callbacks.onResetView());
    this.drawerToggle.addEventListener("click", () => this.setDrawerOpen(!this.isDrawerOpen()));
    this.frameToggle.addEventListener("change", () => {
      void callbacks.onFrameEnabledChange(this.frameToggle.checked);
    });
    this.swingToggle.addEventListener("change", () => {
      this.swingEnabled = this.swingToggle.checked;
      this.applyDisabledState();
      void callbacks.onSwingEnabledChange(this.swingEnabled);
    });
    this.swingEbpmInput.addEventListener("change", () => {
      const value = this.swingEbpmInput.valueAsNumber;
      if (!Number.isFinite(value) || value < 30 || value > 600) {
        this.swingEbpmInput.value = formatEbpm(this.swingEbpm);
        return;
      }
      this.swingEbpm = value;
      void callbacks.onSwingEbpmChange(value);
    });
    this.swingPlayButton.addEventListener("click", () => {
      void callbacks.onSwingPlayToggle();
    });
    const endPointer = (event: PointerEvent) => this.rangePointers.delete(event.pointerId);
    window.addEventListener("pointerup", endPointer, true);
    window.addEventListener("pointercancel", endPointer, true);
    window.addEventListener("blur", () => this.rangePointers.clear());

    for (const side of ["left", "right"] as const) {
      const speed = this.speedInputs[side];
      speed.range.addEventListener("pointerdown", (event) => this.rangePointers.add(event.pointerId));
      speed.range.addEventListener("input", () => {
        const value = Number(speed.range.value);
        speed.output.textContent = formatSpeedLabel(value);
        void callbacks.onSpeedChange(side, value);
      });

      const pose = this.poseInputs[side];
      const emitPose = () => {
        const [x, y, z, rx, ry, rz] = pose.coordinates.map(({ value }) => value);
        void callbacks.onPoseChange(side, {
          visible: pose.visible.checked,
          positionM: [x, y, z],
          rotationDeg: [rx, ry, rz],
        });
      };
      pose.visible.addEventListener("change", emitPose);
      for (const coordinate of pose.coordinates) {
        const { input } = coordinate;
        input.addEventListener("change", () => {
          const value = input.valueAsNumber;
          if (!Number.isFinite(value) || Math.abs(value) > coordinate.limit) {
            input.value = String(coordinate.value);
            return;
          }
          coordinate.value = value;
          emitPose();
        });
      }
      pose.reset.addEventListener("click", () => {
        // Subsequent edits should start from the reset pose even if the Engine is busy.
        pose.visible.checked = pose.visible.defaultChecked;
        for (const coordinate of pose.coordinates) {
          coordinate.input.value = coordinate.input.defaultValue;
          coordinate.value = coordinate.input.valueAsNumber;
        }
        void callbacks.onPoseReset(side);
      });
    }

    this.applyDisabledState();
  }

  isDrawerOpen(): boolean {
    return !this.drawer.hidden;
  }

  setDrawerOpen(open: boolean) {
    this.drawer.hidden = !open;
    this.drawerToggle.setAttribute("aria-expanded", String(open));
  }

  setDisabled(disabled: boolean) {
    this.locked = disabled;
    this.applyDisabledState();
  }

  setPlaying(playing: boolean) {
    this.swingPlaying = playing;
    this.applyDisabledState();
  }

  hasActiveInput(): boolean {
    return this.rangePointers.size > 0 || Object.values(this.poseInputs).some(pose =>
      pose.coordinates.some(({ input, value }) => document.activeElement === input && input.valueAsNumber !== value),
    ) || (document.activeElement === this.swingEbpmInput
      && this.swingEbpmInput.valueAsNumber !== this.swingEbpm);
  }

  sync(scene: RenderScene, hasPending: (control: PreviewControl) => boolean, syncFocused = false) {
    this.frameProgramAvailable = scene.frameProgramAvailable;
    if (!hasPending("frame")) this.frameToggle.checked = scene.frameEnabled;

    if (!hasPending("swing")) {
      this.swingEnabled = scene.swing.enabled;
      this.swingToggle.checked = scene.swing.enabled;
      this.swingEbpm = scene.swing.ebpm;
      if (syncFocused || document.activeElement !== this.swingEbpmInput) {
        this.swingEbpmInput.value = formatEbpm(scene.swing.ebpm);
      }
    }

    for (const side of ["left", "right"] as const) {
      const pose = scene.hands[side].configuredPose;
      if (!hasPending(`speed ${side}`)) {
        const speedControl = this.speedInputs[side];
        speedControl.range.value = String(pose.speedMps);
        speedControl.output.textContent = formatSpeedLabel(pose.speedMps);
      }

      if (!hasPending(`pose ${side}`)) {
        const inputs = this.poseInputs[side];
        inputs.visible.checked = pose.visible;
        const values = [...pose.positionM, ...pose.rotationDeg];
        inputs.coordinates.forEach((coordinate, index) => {
          coordinate.value = values[index];
          const { input } = coordinate;
          if (syncFocused || document.activeElement !== input) input.value = String(coordinate.value);
        });
      }
    }

    this.applyDisabledState();
  }

  private applyDisabledState() {
    this.resetViewButton.disabled = this.locked;
    this.drawerToggle.disabled = this.locked;
    this.frameToggle.disabled = this.locked || !this.frameProgramAvailable;
    this.swingToggle.disabled = this.locked;
    this.swingEbpmInput.disabled = this.locked;
    this.swingPlayButton.disabled = this.locked || !this.swingEnabled;
    this.swingPlayButton.textContent = this.swingPlaying ? "Pause" : "Play";
    for (const side of ["left", "right"] as const) {
      this.speedInputs[side].range.disabled = this.locked;
      const pose = this.poseInputs[side];
      pose.visible.disabled = this.locked;
      pose.reset.disabled = this.locked;
      for (const { input } of pose.coordinates) input.disabled = this.locked;
    }
  }
}

function readPoseInputs(side: SaberSide): PoseInputs {
  return {
    visible: el<HTMLInputElement>(`pose-${side}-visible`),
    reset: el<HTMLButtonElement>(`pose-${side}-reset`),
    coordinates: ["pos-x", "pos-y", "pos-z", "rot-x", "rot-y", "rot-z"].map((field) => {
      const input = el<HTMLInputElement>(`pose-${side}-${field}`);
      const limit = field.startsWith("pos-") ? POSITION_LIMIT_M : ROTATION_LIMIT_DEG;
      return { input, value: input.valueAsNumber, limit };
    }),
  };
}

function formatSpeedLabel(speedMps: number): string {
  return `${speedMps.toFixed(1)} m/s`;
}

function formatEbpm(ebpm: number): string {
  return String(Number(ebpm.toFixed(6)));
}

function el<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Missing preview control element #${id}.`);
  return found as T;
}
