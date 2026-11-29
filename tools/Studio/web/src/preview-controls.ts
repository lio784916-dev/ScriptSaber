import type { RenderScene, SaberPose, SaberSide } from "./protocol";

export interface PreviewControlsCallbacks {
  onResetView(): void;
  onFrameEnabledChange(enabled: boolean): void | Promise<void>;
  onSpeedChange(side: SaberSide, speedMps: number): void | Promise<void>;
  onPoseChange(side: SaberSide, pose: Omit<SaberPose, "speedMps">): void | Promise<void>;
  onPoseReset(side: SaberSide): void | Promise<void>;
}

interface PoseInputs {
  visible: HTMLInputElement;
  reset: HTMLButtonElement;
  posX: HTMLInputElement;
  posY: HTMLInputElement;
  posZ: HTMLInputElement;
  rotX: HTMLInputElement;
  rotY: HTMLInputElement;
  rotZ: HTMLInputElement;
}

export class PreviewControls {
  private readonly resetViewButton = el<HTMLButtonElement>("preview-reset-view");
  private readonly drawerToggle = el<HTMLButtonElement>("preview-controls-toggle");
  private readonly drawer = el<HTMLElement>("preview-controls-drawer");
  private readonly frameToggle = el<HTMLInputElement>("frame-enabled-toggle");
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

  constructor(private readonly callbacks: PreviewControlsCallbacks) {
    this.resetViewButton.addEventListener("click", () => callbacks.onResetView());
    this.drawerToggle.addEventListener("click", () => this.setDrawerOpen(!this.isDrawerOpen()));
    this.frameToggle.addEventListener("change", () => {
      void callbacks.onFrameEnabledChange(this.frameToggle.checked);
    });

    for (const side of ["left", "right"] as const) {
      const speed = this.speedInputs[side];
      speed.range.addEventListener("input", () => {
        const value = Number(speed.range.value);
        speed.output.textContent = formatSpeedLabel(value);
        void callbacks.onSpeedChange(side, value);
      });

      const pose = this.poseInputs[side];
      const emitPose = () => {
        const next = this.readPoseValues(side);
        if (next) void callbacks.onPoseChange(side, next);
      };
      pose.visible.addEventListener("change", emitPose);
      for (const input of [pose.posX, pose.posY, pose.posZ, pose.rotX, pose.rotY, pose.rotZ]) {
        input.addEventListener("change", emitPose);
      }
      pose.reset.addEventListener("click", () => {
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

  sync(scene: RenderScene) {
    this.frameProgramAvailable = scene.frameProgramAvailable;
    this.frameToggle.checked = scene.frameEnabled;

    for (const side of ["left", "right"] as const) {
      const pose = scene.hands[side].pose;
      const speedControl = this.speedInputs[side];
      speedControl.range.value = String(pose.speedMps);
      speedControl.output.textContent = formatSpeedLabel(pose.speedMps);

      const inputs = this.poseInputs[side];
      inputs.visible.checked = pose.visible;
      setInputValueIfIdle(inputs.posX, pose.positionM[0]);
      setInputValueIfIdle(inputs.posY, pose.positionM[1]);
      setInputValueIfIdle(inputs.posZ, pose.positionM[2]);
      setInputValueIfIdle(inputs.rotX, pose.rotationDeg[0]);
      setInputValueIfIdle(inputs.rotY, pose.rotationDeg[1]);
      setInputValueIfIdle(inputs.rotZ, pose.rotationDeg[2]);
    }

    this.applyDisabledState();
  }

  private applyDisabledState() {
    this.resetViewButton.disabled = this.locked;
    this.drawerToggle.disabled = this.locked;
    this.frameToggle.disabled = this.locked || !this.frameProgramAvailable;
    for (const side of ["left", "right"] as const) {
      this.speedInputs[side].range.disabled = this.locked;
      const pose = this.poseInputs[side];
      pose.visible.disabled = this.locked;
      pose.reset.disabled = this.locked;
      pose.posX.disabled = this.locked;
      pose.posY.disabled = this.locked;
      pose.posZ.disabled = this.locked;
      pose.rotX.disabled = this.locked;
      pose.rotY.disabled = this.locked;
      pose.rotZ.disabled = this.locked;
    }
  }

  private readPoseValues(side: SaberSide): Omit<SaberPose, "speedMps"> | null {
    const inputs = this.poseInputs[side];
    const values = [
      Number(inputs.posX.value),
      Number(inputs.posY.value),
      Number(inputs.posZ.value),
      Number(inputs.rotX.value),
      Number(inputs.rotY.value),
      Number(inputs.rotZ.value),
    ];
    if (values.some((value) => !Number.isFinite(value))) return null;
    return {
      visible: inputs.visible.checked,
      positionM: [values[0], values[1], values[2]],
      rotationDeg: [values[3], values[4], values[5]],
    };
  }
}

function readPoseInputs(side: SaberSide): PoseInputs {
  return {
    visible: el<HTMLInputElement>(`pose-${side}-visible`),
    reset: el<HTMLButtonElement>(`pose-${side}-reset`),
    posX: el<HTMLInputElement>(`pose-${side}-pos-x`),
    posY: el<HTMLInputElement>(`pose-${side}-pos-y`),
    posZ: el<HTMLInputElement>(`pose-${side}-pos-z`),
    rotX: el<HTMLInputElement>(`pose-${side}-rot-x`),
    rotY: el<HTMLInputElement>(`pose-${side}-rot-y`),
    rotZ: el<HTMLInputElement>(`pose-${side}-rot-z`),
  };
}

function setInputValueIfIdle(input: HTMLInputElement, value: number) {
  if (document.activeElement === input) return;
  input.value = String(Number(value.toFixed(4)));
}

function formatSpeedLabel(speedMps: number): string {
  return `${speedMps.toFixed(1)} m/s`;
}

function el<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Missing preview control element #${id}.`);
  return found as T;
}
