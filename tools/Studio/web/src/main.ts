import { StudioEditor, type EditorSnapshot, type StudioDiagnostic, type StudioSignature } from "./editor";
import { createStudioHost, executeJson, executeText, NativeHost, type LiveChange, type StudioHost } from "./host";
import { WebGlPreview } from "./preview";
import { PreviewCommands, type PreviewControl } from "./preview-commands";
import { PreviewControls } from "./preview-controls";
import {
  formatBeginDragCommand,
  formatCancelEditCommand,
  formatCommitEditCommand,
  formatFrameCommand,
  formatMotionCommand,
  formatPasteCommandsCommand,
  formatPasteSourceCommand,
  formatPoseSetCommand,
  formatPreviewDragCommand,
  formatSpeedCommand,
  formatStepCommand,
  formatSwingEbpmCommand,
  formatSwingEnabledCommand,
  formatSwingTimeCommand,
  type BeginDragResponse,
  type CameraState,
  type CommitEditResponse,
  type MotionResponse,
  type PasteCommandsResponse,
  type PreviewDragResponse,
  type RenderScene,
  type SectionControl,
  type StepsResponse,
} from "./protocol";
import { extractMotionFrame, swingTimeSeconds } from "./preview-state";
import { Section2dView } from "./section2d";
import { isSessionTomlFile, type AiPromptSnapshot } from "./sharing-format";
import { SharingPanel } from "./sharing-panel";
import { StepControls } from "./step-controls";
import "./style.css";

const initialExample = "etched-saber";
const numberFormat = new Intl.NumberFormat("en");

const ui = {
  app: document.querySelector<HTMLElement>(".studio")!,
  example: element<HTMLSelectElement>("example-select"),
  undo: element<HTMLButtonElement>("undo"),
  redo: element<HTMLButtonElement>("redo"),
  openShare: element<HTMLButtonElement>("open-share"),
  openFile: element<HTMLButtonElement>("open-file"),
  download: element<HTMLButtonElement>("download-source"),
  source: element("source-editor"),
  signature: element("argument-hint"),
  canvas: element<HTMLCanvasElement>("preview-canvas"),
  previewMessage: element("preview-message"),
  geometryStats: element("geometry-stats"),
  rendererMode: element("renderer-mode"),
  documentName: element("document-name"),
  dirty: element("document-dirty"),
  diagnosticCount: element("diagnostic-count"),
  reports: element("diagnostic-reports"),
  status: element("engine-status"),
  fileNotice: element("file-notice"),
  dropZone: element("drop-zone"),
  dropIndicator: element("drop-indicator"),
};

type Phase = "idle" | "pending" | "composing";
type Status = { state: "loading" | "ready" | "issue" | "error"; message: string };

class Studio {
  private readonly nativeHost: NativeHost | null;
  private readonly editor: StudioEditor;
  private readonly controls: PreviewControls;
  private readonly stepControls: StepControls;
  private readonly section2d: Section2dView;
  private readonly sharing: SharingPanel;
  private readonly simulation: PreviewCommands;
  private snapshot: EditorSnapshot | null = null;
  private latestScene: RenderScene | null = null;
  private latestSteps: StepsResponse | null = null;
  private cameraModeOnNextScene: LiveChange["cameraMode"];
  private initializeStopOnNextSnapshot = true;
  private phase: Phase = "idle";
  private action: string | null = null;
  private liveUpdate: { token: number; applying: boolean; focused: Element | null } | null = null;
  private selectingStop = false;
  private activeExample: string | null = initialExample;
  private previewError: string | null = null;
  private contextLost = false;
  private sourceIssue: string | null = null;
  private diagnosticRows: HTMLButtonElement[] = [];
  private swingPlaying = false;
  private swingStartTimeS = 0;
  private swingStartedAtMs = 0;
  private swingAnchorEbpm = 120;
  private swingFrame: number | null = null;
  private motionInFlight = false;
  private sceneGeneration = 0;

  constructor(private readonly host: StudioHost, private readonly preview: WebGlPreview) {
    const nativeHost = this.nativeHost = host instanceof NativeHost ? host : null;
    this.controls = new PreviewControls({
      onResetView: () => {
        this.preview.resetView();
        if (nativeHost) this.queueSimulationCommand("camera", () => "camera reset");
      },
      onFrameEnabledChange: (enabled) => this.queueSimulationCommand("frame", () => formatFrameCommand(enabled)),
      onSpeedChange: (side, speedMps) => this.queueSimulationCommand(`speed ${side}`, () => formatSpeedCommand(side, speedMps)),
      onPoseChange: (side, pose) => this.queueSimulationCommand(`pose ${side}`, () => formatPoseSetCommand(side, pose)),
      onPoseReset: (side) => this.queueSimulationCommand(`pose ${side}`, () => `pose ${side} reset`),
      onSwingEnabledChange: (enabled) => this.setSwingEnabled(enabled),
      onSwingEbpmChange: (ebpm) => this.queueSimulationCommand("swing", () => formatSwingEbpmCommand(ebpm)),
      onSwingPlayToggle: () => this.toggleSwingPlayback(),
    });
    this.stepControls = new StepControls({
      onSelectStop: (stop) => this.selectStop(stop),
      onChangeViewMode: async () => {
        await this.section2d.cancelActiveDrag();
        if (!this.liveUpdate && this.latestScene && this.latestSteps) {
          this.renderScene(this.latestScene, this.latestSteps);
        }
      },
    });
    this.section2d = new Section2dView({
      onSelectControl: (_control, ranges) => this.editor.setProvenanceHighlight(ranges),
      onJumpToRanges: (ranges) => {
        if (ranges.length > 0) this.editor.jumpToRange(ranges[0]);
      },
      onBeginDrag: (control, stop, isCurrent) => this.beginDrag(control, stop, isCurrent),
      onPreviewDrag: (editId, sequence, xMm, yMm, isCurrent) =>
        this.previewDrag(editId, sequence, xMm, yMm, isCurrent),
      onCommitDrag: (editId, sequence, revision) => this.commitDrag(editId, sequence, revision),
      onCancelDrag: (editId) => this.cancelDrag(editId),
    });
    this.editor = new StudioEditor({
      parent: ui.source,
      host,
      onState: (snapshot) => this.applySnapshot(snapshot),
      onPhase: (phase) => {
        this.phase = phase;
        if (phase !== "idle") void this.section2d.cancelActiveDrag();
        this.updateStatus();
      },
      onSignature: showSignature,
      onError: (error) => showNotice("error", errorMessage("The editor could not finish the action", error)),
    });
    this.simulation = new PreviewCommands({
      schedule: (update) => this.editor.updatePreview(update),
      execute: async (command) => {
        await executeJson(this.host, command);
        if (command === "camera reset") this.cameraModeOnNextScene = "auto";
      },
      refresh: () => this.refreshCurrentPreview(),
      onError: (error) => showNotice("error", errorMessage("Preview control could not be applied", error)),
    });
    this.sharing = new SharingPanel({
      onLoadAiPromptSnapshot: async () => {
        await this.section2d.cancelActiveDrag();
        await this.simulation.whenIdle();
        return this.editor.readSharingSnapshot(() => executeJson<AiPromptSnapshot>(this.host, "ai-prompt-snapshot"));
      },
      onCapturePreviewPng: () => ({
        documentName: this.snapshot?.name ?? "scriptsaber-studio",
        image: this.preview.capturePng(),
      }),
      onLoadToml: async () => {
        await this.section2d.cancelActiveDrag();
        await this.simulation.whenIdle();
        return this.editor.readSharingSnapshot(async () => ({
          toml: await executeText(this.host, "dump"),
          documentName: this.snapshot?.name ?? "scriptsaber-studio",
        }));
      },
      onExportToml: nativeHost ? async (name) => {
        await this.section2d.cancelActiveDrag();
        await this.simulation.whenIdle();
        return this.editor.readSharingSnapshot(() => nativeHost.dumpSession(name));
      } : undefined,
      onApplySource: async (text) => {
        await this.section2d.cancelActiveDrag();
        await this.simulation.whenIdle();
        await this.editor.syncAfterEngineCommand(async () => {
          await executeJson(this.host, formatPasteSourceCommand(this.editor.getRevision(), text));
        });
      },
      onApplyCommands: async (commands) => {
        await this.section2d.cancelActiveDrag();
        await this.simulation.whenIdle();
        const previousName = this.snapshot?.name;
        try {
          await this.editor.syncAfterEngineCommand(async () => {
            await executeJson<PasteCommandsResponse>(this.host, formatPasteCommandsCommand(commands));
          });
        } finally {
          if (this.snapshot?.name !== previousName) {
            this.activeExample = null;
            this.updateExample();
          }
        }
      },
      onRestoreToml: async (toml) => {
        await this.restoreSession(toml);
      },
      onAppliedNotice: (message) => showNotice("success", message),
    });
  }

  async start() {
    if (this.nativeHost) {
      const { hasFile } = await executeJson<{ hasFile: boolean }>(this.host, "status");
      if (hasFile) this.activeExample = null;
      ui.openFile.hidden = false;
      ui.download.textContent = "Save source";
    }
    const { examples } = await executeJson<{ examples: string[] }>(this.host, "examples");
    for (const example of examples) ui.example.add(new Option(exampleTitle(example), example));
    this.updateExample();
    this.bindActions();
    await this.editor.useDocument();
    this.nativeHost?.setLiveUpdates({
      prepare: (token) => this.prepareLiveUpdate(token),
      apply: (token, change) => this.applyLiveUpdate(token, change),
      release: (token) => {
        if (this.liveUpdate?.token === token && !this.liveUpdate.applying) this.finishLiveUpdate();
      },
    });
  }

  private prepareLiveUpdate(token: number): boolean {
    if (!this.snapshot || !this.canEditSection() || this.sharing.isOpen() || this.simulation.isBusy()
      || this.section2d.hasActiveDrag() || this.preview.hasActiveDrag() || this.controls.hasActiveInput()) return false;
    const focused = document.activeElement;
    if (!this.editor.tryLockForLiveUpdate()) return false;
    this.liveUpdate = { token, focused, applying: false };
    this.preview.setInputLocked(true);
    this.updateStatus();
    return true;
  }

  private async applyLiveUpdate(token: number, change: LiveChange): Promise<boolean> {
    if (this.liveUpdate?.token !== token || this.liveUpdate.applying) return false;
    this.liveUpdate.applying = true;
    try {
      if (change.documentChanged) this.prepareOpenedDocument("live");
      if (change.cameraMode) this.cameraModeOnNextScene = change.cameraMode;
      if (change.documentChanged || change.example !== undefined) {
        this.activeExample = change.example ?? null;
        this.updateExample();
      }
      await this.editor.syncFromLive(change.documentChanged, change.cursorChanged);
      return this.previewError === null;
    } catch (error) {
      showNotice("error", errorMessage("Live Studio update could not be applied", error));
      return false;
    } finally {
      this.finishLiveUpdate();
    }
  }

  private finishLiveUpdate(): void {
    const focused = this.liveUpdate?.focused;
    this.liveUpdate = null;
    this.preview.setInputLocked(false);
    this.editor.unlockLiveUpdate();
    this.updateStatus();
    if (document.activeElement === document.body && focused instanceof HTMLElement && focused.isConnected) focused.focus();
  }

  private bindActions() {
    ui.example.addEventListener("change", () => {
      const example = ui.example.value;
      if (!example) return;
      const title = exampleTitle(example);
      void this.runAction(`Opening ${title}…`, "The example could not be opened", async () => {
        await this.openDocument(() => this.host.execute(`example ${example}`));
        this.activeExample = example;
      });
    });
    ui.undo.addEventListener("click", () => {
      void this.runAction("Applying undo…", "Undo could not be applied", () => this.editor.undo());
    });
    ui.redo.addEventListener("click", () => {
      void this.runAction("Applying redo…", "Redo could not be applied", () => this.editor.redo());
    });
    ui.openShare.addEventListener("click", () => {
      if (!this.snapshot || this.action || this.liveUpdate) return;
      void this.section2d.cancelActiveDrag().then(() => {
        if (!this.liveUpdate) return this.sharing.open("ai");
      });
    });
    ui.openFile.addEventListener("click", () => this.openNativeFile());
    ui.download.addEventListener("click", () => {
      const name = this.snapshot?.name;
      if (!name) return;
      const [message, failure] = this.nativeHost
        ? ["Saving source…", "The source could not be saved"]
        : ["Preparing download…", "The source could not be downloaded"];
      void this.runAction(message, failure, async () => {
        const result = await this.editor.saveFile(name);
        if (result === "downloaded") showNotice("success", `Download started for ${name}.`);
        if (result === "saved") {
          this.activeExample = null;
          showNotice("success", `Saved ${this.snapshot?.name ?? name}.`);
        }
      });
    });
    ui.canvas.addEventListener("webglcontextlost", () => {
      this.contextLost = true;
      this.setPreviewError("WebGL2 was interrupted. Reload Studio to restore the preview.");
      this.updateStatus();
    });

    document.addEventListener("dragenter", updateFileDrag, true);
    document.addEventListener("dragover", updateFileDrag, true);
    ui.dropZone.addEventListener("dragleave", (event) => {
      if (!isInsideDropZone(event.relatedTarget)) showDropIndicator(false);
    }, true);
    document.addEventListener("dragend", () => showDropIndicator(false), true);
    document.addEventListener("drop", (event) => {
      if (!isFileDrag(event.dataTransfer)) return;
      event.preventDefault();
      showDropIndicator(false);
      if (!isInsideDropZone(event.target)) return;
      event.stopPropagation();
      const files = event.dataTransfer?.files;
      const file = files?.item(0);
      if (files?.length !== 1 || !file) {
        showNotice("error", "Drop one .scriptsaber or .toml file at a time.");
        return;
      }
      if (!this.snapshot || this.action || this.liveUpdate) {
        showNotice("error", "Wait for the current Studio action to finish before opening a file.");
        return;
      }
      if (this.nativeHost) {
        this.openNativeFile(file);
        return;
      }
      if (isSessionTomlFile(file.name)) {
        void this.runAction(`Restoring ${file.name}…`, "The session could not be restored", async () => {
          const bytes = new Uint8Array(await file.arrayBuffer());
          let toml: string;
          try {
            toml = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
          } catch {
            throw new Error("The session TOML file must contain valid UTF-8 text.");
          }
          await this.restoreSession(toml);
          showNotice("success", `Restored session from ${file.name}.`);
        });
        return;
      }
      void this.runAction(`Opening ${file.name}…`, "The file could not be opened", async () => {
        await this.openDocument(() => this.host.openFile(file));
        this.activeExample = null;
        showNotice("success", `Opened ${file.name}.`);
      });
    }, true);
  }

  private openDocument(open: () => Promise<unknown>): Promise<void> {
    return this.editor.useDocument(async () => {
      await open();
      this.prepareOpenedDocument("source");
    });
  }

  private openNativeFile(file?: File) {
    const host = this.nativeHost;
    if (!host || !this.snapshot) return;
    const message = file ? `Opening ${file.name}…` : "Opening file…";
    void this.runAction(message, "The file could not be opened", async () => {
      let notice = "";
      await this.editor.useDocument(async () => {
        const opened = await host.openFile(file);
        if (!opened) return false;
        this.prepareOpenedDocument(opened.kind);
        this.activeExample = null;
        notice = opened.kind === "session" ? `Restored session from ${opened.name}.` : `Opened ${opened.name}.`;
      });
      showNotice("success", notice);
    });
  }

  private async restoreSession(toml: string): Promise<void> {
    await this.section2d.cancelActiveDrag();
    await this.simulation.whenIdle();
    await this.editor.useDocument(async () => {
      await this.host.restoreSession(toml);
      this.prepareOpenedDocument("session");
    });
    this.activeExample = null;
    this.updateExample();
  }

  private prepareOpenedDocument(kind: "source" | "session" | "live") {
    this.stopSwingLoop();
    this.initializeStopOnNextSnapshot = kind === "source";
    this.stepControls.setUserViewMode("auto");
    if (kind !== "source") {
      this.section2d.clearSelection();
      this.editor.setProvenanceHighlight([]);
      // Restored sessions may reuse the previous revision and stop for a different mesh.
      this.preview.clear();
    }
    if (this.nativeHost && kind === "session") this.cameraModeOnNextScene = "explicit";
  }

  private async runAction(message: string, failure: string, action: () => Promise<void>) {
    if (this.action || this.liveUpdate) return;
    const focused = document.activeElement;
    this.action = message;
    showNotice("success", "");
    this.updateStatus();
    try {
      await this.section2d.cancelActiveDrag();
      await this.simulation.whenIdle();
      await action();
    } catch (error) {
      showNotice("error", errorMessage(failure, error));
    } finally {
      this.action = null;
      this.updateExample();
      this.updateStatus();
      if (document.activeElement === document.body) {
        if (focused instanceof HTMLElement && (focused === ui.example || focused === ui.openFile || focused === ui.download)) focused.focus();
        if (focused === ui.undo || focused === ui.redo) this.editor.focus();
      }
    }
  }

  private updateExample() {
    const prompt = ui.example.querySelector<HTMLOptionElement>('option[value=""]');
    if (this.activeExample) {
      prompt?.remove();
      ui.example.value = this.activeExample;
      ui.app.dataset.example = this.activeExample;
    } else {
      if (!prompt) {
        const option = new Option("Choose an example", "");
        option.disabled = true;
        option.hidden = true;
        ui.example.prepend(option);
      }
      ui.example.value = "";
      delete ui.app.dataset.example;
    }
  }

  private async applySnapshot(snapshot: EditorSnapshot) {
    if (this.snapshot?.revision !== snapshot.revision || this.snapshot.name !== snapshot.name) {
      showNotice("success", "");
      this.section2d.clearSelection();
      this.editor.setProvenanceHighlight([]);
    }
    this.snapshot = snapshot;
    this.sourceIssue = null;
    ui.documentName.textContent = snapshot.name;
    ui.documentName.title = snapshot.name;
    ui.dirty.hidden = !snapshot.dirty;
    this.showDiagnostics(snapshot.diagnostics);

    try {
      if (!this.contextLost) await this.updatePreview(snapshot.revision);
    } catch (error) {
      this.setPreviewError(errorMessage("Preview unavailable", error));
    }
    ui.app.dataset.revision = String(snapshot.revision);
    this.updateStatus();
  }

  private queueSimulationCommand(control: PreviewControl, command: () => string): void {
    if (this.snapshot && this.action === null && !this.liveUpdate) this.simulation.set(control, command);
  }

  private setSwingEnabled(enabled: boolean) {
    if (!enabled) this.stopSwingLoop();
    this.queueSimulationCommand("swing", () => formatSwingEnabledCommand(enabled));
  }

  private toggleSwingPlayback() {
    if (this.swingPlaying) {
      this.pauseSwing();
      return;
    }
    const scene = this.latestScene;
    if (!scene?.swing.enabled) return;
    this.swingPlaying = true;
    this.swingStartTimeS = scene.swing.timeS;
    this.swingStartedAtMs = performance.now();
    this.swingAnchorEbpm = scene.swing.ebpm;
    this.controls.setPlaying(true);
    this.scheduleSwingFrame();
  }

  private pauseSwing() {
    if (!this.swingPlaying) return;
    const time = this.currentSwingTime(performance.now());
    this.stopSwingLoop();
    this.queueSimulationCommand("swing", () => formatSwingTimeCommand(time));
  }

  private stopSwingLoop() {
    this.swingPlaying = false;
    if (this.swingFrame !== null) {
      cancelAnimationFrame(this.swingFrame);
      this.swingFrame = null;
    }
    this.controls.setPlaying(false);
  }

  private currentSwingTime(nowMs: number): number {
    const elapsed = Math.max(0, (nowMs - this.swingStartedAtMs) / 1000);
    return swingTimeSeconds(this.swingStartTimeS, elapsed, this.swingAnchorEbpm);
  }

  private reanchorSwing(ebpm: number, nowMs: number) {
    this.swingStartTimeS = this.currentSwingTime(nowMs);
    this.swingStartedAtMs = nowMs;
    this.swingAnchorEbpm = ebpm;
  }

  private scheduleSwingFrame() {
    if (this.swingFrame !== null) return;
    this.swingFrame = requestAnimationFrame(this.stepSwing);
  }

  private readonly stepSwing = () => {
    this.swingFrame = null;
    if (!this.swingPlaying) return;
    const scene = this.latestScene;
    if (!scene?.swing.enabled) {
      this.stopSwingLoop();
      return;
    }
    const time = this.currentSwingTime(performance.now());
    if (!this.motionInFlight) void this.sendSwingMotion(time);
    this.scheduleSwingFrame();
  };

  private async sendSwingMotion(time: number) {
    const generation = this.sceneGeneration;
    this.motionInFlight = true;
    try {
      const motion = await executeJson<MotionResponse>(this.host, formatMotionCommand(time));
      if (!this.swingPlaying || generation !== this.sceneGeneration) return;
      this.preview.setDynamicFrame(extractMotionFrame(
        motion, this.preview.getViewState(), this.latestScene?.frameEnabled ?? false,
      ));
    } catch (error) {
      if (this.swingPlaying) {
        this.stopSwingLoop();
        showNotice("error", errorMessage("Swing playback stopped", error));
      }
    } finally {
      this.motionInFlight = false;
    }
  }

  private canEditSection(): boolean {
    return this.phase === "idle" && this.action === null && !this.liveUpdate && !this.selectingStop && !this.contextLost;
  }

  private async beginDrag(control: SectionControl, stop: number, isCurrent: () => boolean): Promise<number | null> {
    try {
      return await this.editor.updatePreview(async () => {
        if (!isCurrent() || !this.canEditSection()) return null;
        const scene = this.latestScene;
        const revision = this.editor.getRevision();
        if (!scene || scene.source.readOnly || scene.source.draftRevision !== null
          || scene.source.stop !== stop || scene.source.displayedRevision !== revision
          || control.revision !== revision || this.snapshot?.revision !== revision) return null;

        const response = await executeJson<BeginDragResponse>(
          this.host, formatBeginDragCommand(revision, revision, stop, control.step, control.role),
        );
        return response.editId;
      });
    } catch (error) {
      showNotice("error", errorMessage("Control drag could not start", error));
      return null;
    }
  }

  private async previewDrag(
    editId: number,
    sequence: number,
    xMm: number | null,
    yMm: number | null,
    isCurrent: () => boolean,
  ): Promise<{ committable: boolean } | null> {
    const canRender = () => isCurrent() && this.canEditSection();
    try {
      return await this.editor.updatePreview(async () => {
        if (!canRender()) return null;
        const response = await executeJson<PreviewDragResponse>(
          this.host, formatPreviewDragCommand(editId, sequence, xMm, yMm),
        );
        if (response.editId !== editId || response.sequence !== sequence) {
          throw new Error("The Engine returned an acknowledgement for another control preview.");
        }
        if (!canRender()) return null;
        await this.refreshCurrentPreview(canRender);
        return { committable: response.committable !== false };
      });
    } catch (error) {
      if (canRender()) showNotice("error", errorMessage("Control preview failed", error));
      return null;
    }
  }

  private async commitDrag(editId: number, sequence: number, revision: number): Promise<boolean> {
    if (!this.canEditSection()) return false;
    let committed = false;
    try {
      await this.editor.applyExternalEdit(async () => {
        if (this.editor.getRevision() !== revision) return { committed: false };
        await executeJson<CommitEditResponse>(this.host, formatCommitEditCommand(editId, sequence));
        committed = true;
        return { committed };
      });
    } catch (error) {
      showNotice("error", errorMessage("Control edit could not be committed", error));
    }
    return committed;
  }

  private async cancelDrag(editId: number) {
    try {
      await this.editor.updatePreview(async () => {
        try {
          await executeJson(this.host, formatCancelEditCommand(editId));
        } catch {
          // Source edits can already have discarded the Engine draft.
        }
        await this.refreshCurrentPreview();
      });
    } catch (error) {
      showNotice("error", errorMessage("Control preview could not be restored", error));
    }
  }

  private async selectStop(stop: number) {
    const snapshot = this.snapshot;
    if (!snapshot || !this.canEditSection()) return;
    const focused = document.activeElement;
    this.selectingStop = true;
    this.updateStatus();
    try {
      await this.section2d.cancelActiveDrag();
      await this.editor.updatePreview(async () => {
        if (this.phase !== "idle" || this.action !== null || this.snapshot !== snapshot) return;
        await executeJson(this.host, formatStepCommand(stop));
        await this.refreshCurrentPreview();
      });
    } catch (error) {
      showNotice("error", errorMessage("Step could not be selected", error));
    } finally {
      this.selectingStop = false;
      if (this.latestScene && this.latestSteps) this.stepControls.sync(this.latestScene, this.latestSteps);
      this.updateStatus();
      if (document.activeElement === document.body && focused instanceof HTMLElement) focused.focus();
    }
  }

  private async refreshCurrentPreview(canRender = () => true) {
    const revision = this.snapshot?.revision;
    if (revision === undefined || revision !== this.editor.getRevision() || this.contextLost) return;
    const [scene, steps] = await Promise.all([
      this.readScene(revision),
      executeJson<StepsResponse>(this.host, "steps"),
    ]);
    if (this.contextLost || !canRender()) return;
    this.renderScene(scene, steps);
    this.updateStatus();
  }

  private async updatePreview(revision: number) {
    let [scene, steps] = await Promise.all([
      this.readScene(revision),
      executeJson<StepsResponse>(this.host, "steps"),
    ]);
    if (this.initializeStopOnNextSnapshot) {
      this.initializeStopOnNextSnapshot = false;
      if (!scene.source.stale && scene.source.stop !== scene.source.totalSteps) {
        await this.host.execute(formatStepCommand(scene.source.totalSteps));
        [scene, steps] = await Promise.all([
          this.readScene(revision),
          executeJson<StepsResponse>(this.host, "steps"),
        ]);
      }
    }
    if (this.contextLost) return;
    this.renderScene(scene, steps);
  }

  private renderScene(scene: RenderScene, steps: StepsResponse) {
    this.sceneGeneration += 1;
    this.previewError = null;
    if (this.swingPlaying) {
      if (!scene.swing.enabled) this.stopSwingLoop();
      else if (scene.swing.ebpm !== this.swingAnchorEbpm) this.reanchorSwing(scene.swing.ebpm, performance.now());
    }
    if (this.latestScene?.source.stop !== scene.source.stop) {
      this.section2d.clearSelection();
      this.editor.setProvenanceHighlight([]);
    }
    if (this.nativeHost) {
      const cameraMode = this.cameraModeOnNextScene;
      if (cameraMode || (this.latestScene && !sameCamera(this.latestScene.camera, scene.camera))) {
        this.preview.setCamera(cameraMode === "auto" ? null : scene.camera);
        this.cameraModeOnNextScene = undefined;
      }
    }
    this.latestScene = scene;
    this.latestSteps = steps;
    ui.rendererMode.hidden = false;
    ui.app.dataset.stop = String(scene.source.stop);
    ui.app.dataset.displayedRevision = String(scene.source.displayedRevision);
    ui.app.dataset.stale = String(scene.source.stale);

    this.controls.sync(scene, (control) => this.simulation.hasPending(control), this.liveUpdate !== null);
    this.stepControls.sync(scene, steps);
    this.section2d.render(scene);
    this.editor.setStepHighlight(scene.highlight ? scene.highlight.callSpan : null);

    const stopped = scene.evaluationStopped;
    this.sourceIssue = stopped?.message ?? null;
    const { sabers, meshes, triangles } = this.preview.setScene(scene);
    ui.geometryStats.textContent = [quantity(sabers, "saber"), quantity(meshes, "mesh", "meshes"), quantity(triangles, "triangle")].join(" · ");
    if (triangles === 0) {
      showPreviewMessage(
        scene.section !== null
          ? "No 3D meshes at this stop."
          : stopped
            ? "The current source cannot produce saber geometry yet."
            : "No saber geometry to display.",
      );
    } else if (stopped && !scene.source.stale) {
      showPreviewMessage(`Partial preview · stopped at ${stopped.line}:${stopped.column}`, "partial");
    } else {
      showPreviewMessage("");
    }
  }

  private async readScene(revision: number): Promise<RenderScene> {
    const scene = await executeJson<RenderScene>(this.host, "scene");
    const validDisplayed = scene.source.stale ||
      scene.source.displayedRevision === revision ||
      (scene.source.draftRevision !== null && scene.source.displayedRevision === scene.source.draftRevision);
    if (scene.source.currentRevision !== revision || !validDisplayed) {
      throw new Error("The Engine returned a scene for another source revision.");
    }
    return scene;
  }

  private setPreviewError(message: string) {
    this.stopSwingLoop();
    this.preview.clear();
    this.previewError = message;
    ui.canvas.dataset.renderState = "error";
    ui.rendererMode.hidden = true;
    ui.geometryStats.textContent = "";
    showPreviewMessage(message);
  }

  private showDiagnostics(diagnostics: StudioDiagnostic[]) {
    this.diagnosticRows = [];
    ui.diagnosticCount.hidden = false;
    ui.diagnosticCount.textContent = numberFormat.format(diagnostics.length);
    if (diagnostics.length === 0) {
      showDiagnosticMessage("No diagnostics.");
      return;
    }

    const reports = document.createElement("ul");
    reports.className = "diagnostics-list";
    for (const diagnostic of diagnostics) {
      const report = document.createElement("li");
      const button = document.createElement("button");
      button.type = "button";
      button.dataset.testid = "diagnostic-row";
      const position = document.createElement("span");
      position.className = "diagnostic-position";
      position.textContent = `${diagnostic.line}:${diagnostic.column}`;
      button.append(position, ` ${diagnostic.message}`);
      button.addEventListener("click", () => this.editor.jumpTo(diagnostic));
      this.diagnosticRows.push(button);
      report.append(button);
      reports.append(report);
    }
    ui.reports.replaceChildren(reports);
  }

  private updateStatus() {
    const locked = !this.snapshot || this.action !== null || this.liveUpdate !== null;
    ui.example.disabled = locked;
    ui.openShare.disabled = locked || this.phase !== "idle";
    ui.openFile.disabled = locked;
    ui.download.disabled = locked;
    ui.undo.disabled = locked || !(this.snapshot?.canUndo || this.phase === "pending");
    ui.redo.disabled = locked || !this.snapshot?.canRedo || this.phase !== "idle";
    this.controls.setDisabled(locked);
    const sectionLocked = locked || !this.canEditSection();
    this.stepControls.setDisabled(sectionLocked);
    this.section2d.setDisabled(sectionLocked);
    for (const row of this.diagnosticRows) row.disabled = locked || this.phase !== "idle";

    const status = this.currentStatus();
    ui.app.dataset.ready = status.state === "loading" ? "loading" : status.state === "error" ? "error" : "true";
    setStatus(status);
  }

  private currentStatus(): Status {
    if (this.phase === "composing") return { state: "loading", message: "Composing text…" };
    if (this.action) return { state: "loading", message: this.action };
    if (this.liveUpdate) return { state: "loading", message: "Synchronizing live command…" };
    if (!this.snapshot) return { state: "loading", message: "Starting Studio Engine…" };
    if (this.phase === "pending") return { state: "loading", message: "Analyzing source…" };
    if (this.previewError) return { state: "error", message: "Preview unavailable" };
    if (this.sourceIssue) return { state: "issue", message: this.sourceIssue };
    if (this.snapshot.diagnostics.length > 0) return { state: "issue", message: "Source has diagnostics" };
    return { state: "ready", message: "Engine ready" };
  }
}

function sameCamera(first: CameraState, second: CameraState): boolean {
  return first.yawDeg === second.yawDeg && first.pitchDeg === second.pitchDeg && first.rollDeg === second.rollDeg
    && first.distanceM === second.distanceM && first.targetM.every((value, axis) => value === second.targetM[axis]);
}

void start().catch((error: unknown) => {
  ui.app.dataset.ready = "error";
  ui.canvas.dataset.renderState = "error";
  ui.canvas.hidden = true;
  ui.rendererMode.hidden = true;
  ui.geometryStats.textContent = "";
  ui.documentName.textContent = "Source unavailable";
  showPreviewMessage("Preview unavailable.");
  setStatus({ state: "error", message: errorMessage("Studio could not start", error) });
  showDiagnosticMessage("Diagnostics unavailable.");
});

async function start() {
  const host = await createStudioHost(initialExample);
  await executeJson(host, formatSpeedCommand("left", 0));
  await executeJson(host, formatSpeedCommand("right", 8));
  await executeJson(host, formatFrameCommand(true));
  const preview = new WebGlPreview(ui.canvas);
  await new Studio(host, preview).start();
}

function showSignature(signature: StudioSignature | null) {
  ui.signature.hidden = !signature;
  if (!signature) {
    ui.signature.replaceChildren();
    return;
  }
  const content = document.createDocumentFragment();
  content.append(`${signature.operation}(`);
  for (const [index, parameter] of signature.parameters.entries()) {
    if (index > 0) content.append(", ");
    const active = index === signature.activeParameter;
    const label = document.createElement(active ? "strong" : "span");
    if (active) {
      label.className = "active-argument";
      label.setAttribute("aria-current", "true");
    }
    const dimension = parameter.dimension ? ` (${parameter.dimension})` : "";
    label.textContent = `${parameter.name}${parameter.optional ? "?" : ""}: ${parameter.type}${dimension}`;
    content.append(label);
  }
  content.append(")");
  ui.signature.replaceChildren(content);
}

function showDiagnosticMessage(message: string) {
  const content = document.createElement("p");
  content.className = "diagnostics-empty";
  content.textContent = message;
  ui.reports.replaceChildren(content);
}

function showPreviewMessage(message: string, tone: "partial" | "standard" = "standard") {
  ui.previewMessage.dataset.tone = tone;
  ui.previewMessage.textContent = message;
  ui.previewMessage.hidden = message.length === 0;
}

function showNotice(state: "error" | "success", message: string) {
  ui.fileNotice.dataset.state = state;
  ui.fileNotice.textContent = message;
  ui.fileNotice.hidden = message.length === 0;
}

function setStatus({ state, message }: Status) {
  if (ui.status.dataset.state === state && ui.status.textContent === message) return;
  ui.status.dataset.state = state;
  ui.status.textContent = message;
}

function updateFileDrag(event: DragEvent) {
  if (!event.dataTransfer || !isFileDrag(event.dataTransfer)) return;
  event.preventDefault();
  event.stopPropagation();
  const inside = isInsideDropZone(event.target);
  event.dataTransfer.dropEffect = inside ? "copy" : "none";
  showDropIndicator(inside);
}

function isFileDrag(dataTransfer: DataTransfer | null): boolean {
  return dataTransfer !== null && (dataTransfer.types.includes("Files") || dataTransfer.files.length > 0);
}

function isInsideDropZone(target: EventTarget | null): boolean {
  return target instanceof Node && ui.dropZone.contains(target);
}

function showDropIndicator(visible: boolean) {
  ui.dropZone.dataset.dragging = String(visible);
  ui.dropIndicator.hidden = !visible;
}

function errorMessage(context: string, error: unknown): string {
  return error instanceof Error ? `${context}. ${error.message}` : `${context}.`;
}

function exampleTitle(example: string): string {
  return example.split("-").map((word, index) =>
    index > 0 && word === "and" ? word : word.charAt(0).toUpperCase() + word.slice(1),
  ).join(" ");
}

function quantity(amount: number, unit: string, plural = `${unit}s`): string {
  return `${numberFormat.format(amount)} ${amount === 1 ? unit : plural}`;
}

function element<T extends HTMLElement = HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}
