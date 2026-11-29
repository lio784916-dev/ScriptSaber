import { StudioEditor, type EditorSnapshot, type StudioDiagnostic, type StudioSignature } from "./editor";
import { createWasmHost, executeJson, type StudioHost } from "./host";
import { WebGlPreview } from "./preview";
import { PreviewCommands, type PreviewControl } from "./preview-commands";
import { PreviewControls } from "./preview-controls";
import {
  formatBeginDragCommand,
  formatCancelEditCommand,
  formatCommitEditCommand,
  formatFrameCommand,
  formatPoseSetCommand,
  formatPreviewDragCommand,
  formatSpeedCommand,
  formatStepCommand,
  type BeginDragResponse,
  type CommitEditResponse,
  type PreviewDragResponse,
  type RenderScene,
  type StepsResponse,
} from "./protocol";
import { Section2dView } from "./section2d";
import { StepControls } from "./step-controls";
import "./style.css";

const initialExample = "etched-saber";
const numberFormat = new Intl.NumberFormat("en");

const ui = {
  app: document.querySelector<HTMLElement>(".studio")!,
  example: element<HTMLSelectElement>("example-select"),
  undo: element<HTMLButtonElement>("undo"),
  redo: element<HTMLButtonElement>("redo"),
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
  private readonly editor: StudioEditor;
  private readonly controls: PreviewControls;
  private readonly stepControls: StepControls;
  private readonly section2d: Section2dView;
  private readonly simulation: PreviewCommands;
  private snapshot: EditorSnapshot | null = null;
  private latestScene: RenderScene | null = null;
  private latestSteps: StepsResponse | null = null;
  private initializeStopOnNextSnapshot = true;
  private phase: Phase = "idle";
  private action: string | null = null;
  private activeExample: string | null = initialExample;
  private previewError: string | null = null;
  private contextLost = false;
  private sourceIssue: string | null = null;
  private diagnosticRows: HTMLButtonElement[] = [];

  constructor(private readonly host: StudioHost, private readonly preview: WebGlPreview) {
    this.controls = new PreviewControls({
      onResetView: () => {
        this.preview.resetView();
      },
      onFrameEnabledChange: (enabled) => this.queueSimulationCommand("frame", () => formatFrameCommand(enabled)),
      onSpeedChange: (side, speedMps) => this.queueSimulationCommand(`speed ${side}`, () => formatSpeedCommand(side, speedMps)),
      onPoseChange: (side, pose) => this.queueSimulationCommand(`pose ${side}`, () => formatPoseSetCommand(side, pose)),
      onPoseReset: (side) => this.queueSimulationCommand(`pose ${side}`, () => `pose ${side} reset`),
    });
    this.stepControls = new StepControls({
      onSelectStop: (stop) => this.selectStop(stop),
      onChangeViewMode: () => {
        if (this.latestScene && this.latestSteps) {
          this.renderScene(this.latestScene, this.latestSteps);
        }
      },
    });
    this.section2d = new Section2dView({
      onSelectControl: (_control, ranges) => {
        this.editor.setProvenanceHighlight(ranges, false);
      },
      onJumpToRanges: (ranges) => {
        if (ranges.length > 0) this.editor.jumpToRange(ranges[0]);
      },
      onBeginDrag: async (control) => {
        if (!this.snapshot || this.action !== null) return null;
        let editId: number | null = null;
        try {
          await this.editor.updatePreview(async () => {
            const scene = this.latestScene;
            if (!scene || !this.snapshot) return;
            const response = await executeJson<BeginDragResponse>(
              this.host,
              formatBeginDragCommand(
                this.snapshot.revision,
                scene.source.displayedRevision,
                scene.source.stop,
                control.step,
                control.role,
              ),
            );
            editId = response.editId;
          });
        } catch (error) {
          showNotice("error", errorMessage("Control drag could not start", error));
          return null;
        }
        return editId;
      },
      onPreviewDrag: async (editId, sequence, xMm, yMm) => {
        if (!this.snapshot) return null;
        try {
          const response = await executeJson<PreviewDragResponse>(
            this.host,
            formatPreviewDragCommand(editId, sequence, xMm, yMm),
          );
          const scene = await this.readScene(this.snapshot.revision);
          if (!this.contextLost) this.renderScene(scene);
          return { committable: response.committable !== false };
        } catch (error) {
          showNotice("error", errorMessage("Control preview failed", error));
          return null;
        }
      },
      onCommitDrag: async (editId, sequence) => {
        try {
          await this.editor.applyExternalEdit(async () => {
            await executeJson<CommitEditResponse>(
              this.host,
              formatCommitEditCommand(editId, sequence),
            );
            return { committed: true };
          });
        } catch (error) {
          showNotice("error", errorMessage("Control edit could not be committed", error));
          await this.refreshCurrentPreview();
        }
      },
      onCancelDrag: async (editId) => {
        try {
          await this.editor.updatePreview(async () => {
            await executeJson<unknown>(this.host, formatCancelEditCommand(editId));
          });
          await this.refreshCurrentPreview();
        } catch {
          // Ignore cancel errors if document already changed.
        }
      },
    });
    this.editor = new StudioEditor({
      parent: ui.source,
      host,
      onState: (snapshot) => this.applySnapshot(snapshot),
      onPhase: (phase) => {
        this.phase = phase;
        this.updateStatus();
      },
      onSignature: showSignature,
      onError: (error) => showNotice("error", errorMessage("The editor could not finish the action", error)),
    });
    this.simulation = new PreviewCommands({
      schedule: (update) => this.editor.updatePreview(update),
      execute: (command) => executeJson<unknown>(this.host, command),
      refresh: async () => {
        if (!this.snapshot || this.contextLost) return;
        const [scene, steps] = await Promise.all([
          this.readScene(this.snapshot.revision),
          executeJson<StepsResponse>(this.host, "steps"),
        ]);
        if (this.contextLost) return;
        this.renderScene(scene, steps);
        this.updateStatus();
      },
      onError: (error) => showNotice("error", errorMessage("Preview control could not be applied", error)),
    });
  }

  async start() {
    const { examples } = await executeJson<{ examples: string[] }>(this.host, "examples");
    for (const example of examples) ui.example.add(new Option(exampleTitle(example), example));
    this.updateExample();
    this.bindActions();
    await this.editor.useDocument();
  }

  private bindActions() {
    ui.example.addEventListener("change", () => {
      const example = ui.example.value;
      if (!example) return;
      const title = exampleTitle(example);
      void this.runAction(`Opening ${title}…`, "The example could not be opened", async () => {
        this.initializeStopOnNextSnapshot = true;
        this.stepControls.setUserViewMode("auto");
        this.section2d.clearSelection();
        this.editor.setProvenanceHighlight([]);
        await this.editor.useDocument(() => this.host.execute(`example ${example}`));
        this.activeExample = example;
      });
    });
    ui.undo.addEventListener("click", () => {
      void this.runAction("Applying undo…", "Undo could not be applied", () => this.editor.undo());
    });
    ui.redo.addEventListener("click", () => {
      void this.runAction("Applying redo…", "Redo could not be applied", () => this.editor.redo());
    });
    ui.download.addEventListener("click", () => {
      const name = this.snapshot?.name;
      if (!name) return;
      void this.runAction("Preparing download…", "The source could not be downloaded", async () => {
        await this.editor.saveFile(name);
        showNotice("success", `Download started for ${name}.`);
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
        showNotice("error", "Drop one .scriptsaber file at a time.");
        return;
      }
      if (!this.snapshot || this.action) {
        showNotice("error", "Wait for the current Studio action to finish before opening a file.");
        return;
      }
      void this.runAction(`Opening ${file.name}…`, "The file could not be opened", async () => {
        this.initializeStopOnNextSnapshot = true;
        this.stepControls.setUserViewMode("auto");
        this.section2d.clearSelection();
        this.editor.setProvenanceHighlight([]);
        await this.editor.useDocument(() => this.host.openFile(file));
        this.activeExample = null;
        showNotice("success", `Opened ${file.name}.`);
      });
    }, true);
  }

  private async runAction(message: string, failure: string, action: () => Promise<void>) {
    if (this.action) return;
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
        if (focused instanceof HTMLElement && (focused === ui.example || focused === ui.download)) focused.focus();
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
    if (this.snapshot && this.action === null) this.simulation.set(control, command);
  }

  private async selectStop(stop: number) {
    const revision = this.snapshot?.revision;
    if (revision === undefined || this.action !== null) return;
    try {
      await this.section2d.cancelActiveDrag();
      await this.editor.updatePreview(async () => {
        await executeJson<unknown>(this.host, formatStepCommand(stop));
        const currentRevision = this.snapshot?.revision;
        if (currentRevision === undefined || this.contextLost) return;
        const [scene, steps] = await Promise.all([
          this.readScene(currentRevision),
          executeJson<StepsResponse>(this.host, "steps"),
        ]);
        if (this.contextLost) return;
        this.renderScene(scene, steps);
        this.updateStatus();
      });
    } catch (error) {
      showNotice("error", errorMessage("Step could not be selected", error));
    }
  }

  private async refreshCurrentPreview() {
    const revision = this.snapshot?.revision;
    if (revision === undefined || this.contextLost) return;
    const [scene, steps] = await Promise.all([
      this.readScene(revision),
      executeJson<StepsResponse>(this.host, "steps"),
    ]);
    if (this.contextLost) return;
    this.renderScene(scene, steps);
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

  private renderScene(scene: RenderScene, steps?: StepsResponse) {
    this.previewError = null;
    this.latestScene = scene;
    if (steps) this.latestSteps = steps;
    ui.rendererMode.hidden = false;
    ui.app.dataset.stop = String(scene.source.stop);
    ui.app.dataset.displayedRevision = String(scene.source.displayedRevision);
    ui.app.dataset.stale = String(scene.source.stale);

    this.controls.sync(scene, (control) => this.simulation.hasPending(control));
    if (this.latestSteps) this.stepControls.sync(scene, this.latestSteps);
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
    const locked = !this.snapshot || this.action !== null;
    ui.example.disabled = locked;
    ui.download.disabled = locked;
    ui.undo.disabled = locked || !(this.snapshot?.canUndo || this.phase === "pending");
    ui.redo.disabled = locked || !this.snapshot?.canRedo || this.phase !== "idle";
    this.controls.setDisabled(locked);
    this.stepControls.setDisabled(locked);
    this.section2d.setDisabled(locked);
    for (const row of this.diagnosticRows) row.disabled = locked || this.phase !== "idle";

    const status = this.currentStatus();
    ui.app.dataset.ready = status.state === "loading" ? "loading" : status.state === "error" ? "error" : "true";
    setStatus(status);
  }

  private currentStatus(): Status {
    if (this.phase === "composing") return { state: "loading", message: "Composing text…" };
    if (this.action) return { state: "loading", message: this.action };
    if (!this.snapshot) return { state: "loading", message: "Starting Studio Engine…" };
    if (this.phase === "pending") return { state: "loading", message: "Analyzing source…" };
    if (this.previewError) return { state: "error", message: "Preview unavailable" };
    if (this.sourceIssue) return { state: "issue", message: this.sourceIssue };
    if (this.snapshot.diagnostics.length > 0) return { state: "issue", message: "Source has diagnostics" };
    return { state: "ready", message: "Engine ready" };
  }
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
  const host = await createWasmHost(initialExample);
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
  return example.split("-").map((word) => word.charAt(0).toUpperCase() + word.slice(1)).join(" ");
}

function quantity(amount: number, unit: string, plural = `${unit}s`): string {
  return `${numberFormat.format(amount)} ${amount === 1 ? unit : plural}`;
}

function element<T extends HTMLElement = HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}
