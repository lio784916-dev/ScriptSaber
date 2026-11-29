import { StudioEditor, type EditorSnapshot, type StudioDiagnostic, type StudioSignature } from "./editor";
import { createWasmHost, executeJson, type StudioHost } from "./host";
import { WebGlPreview } from "./preview";
import { PreviewCommands, type PreviewControl } from "./preview-commands";
import { PreviewControls } from "./preview-controls";
import {
  formatFrameCommand,
  formatPoseSetCommand,
  formatSpeedCommand,
  type RenderScene,
} from "./protocol";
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
  private readonly simulation: PreviewCommands;
  private snapshot: EditorSnapshot | null = null;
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
        const scene = await this.readScene(this.snapshot.revision);
        if (this.contextLost) return;
        this.renderScene(scene);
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

  private async updatePreview(revision: number) {
    let scene = await this.readScene(revision);
    if (!scene.source.stale && scene.source.stop !== scene.source.totalSteps) {
      await this.host.execute(`step ${scene.source.totalSteps}`);
      scene = await this.readScene(revision);
    }
    if (this.contextLost) return;
    this.renderScene(scene);
  }

  private renderScene(scene: RenderScene) {
    this.previewError = null;
    ui.rendererMode.hidden = false;
    this.controls.sync(scene, (control) => this.simulation.hasPending(control));
    const stopped = scene.evaluationStopped;
    this.sourceIssue = stopped?.message ?? null;
    if (scene.source.stale) {
      this.preview.clear();
      ui.geometryStats.textContent = "";
      showPreviewMessage("The current source cannot produce saber geometry yet.");
      return;
    }
    const { sabers, meshes, triangles } = this.preview.setScene(scene);
    ui.geometryStats.textContent = [quantity(sabers, "saber"), quantity(meshes, "mesh", "meshes"), quantity(triangles, "triangle")].join(" · ");
    if (triangles === 0) {
      showPreviewMessage(stopped ? "The current source cannot produce saber geometry yet." : "No saber geometry to display.");
    } else if (stopped) {
      showPreviewMessage(`Partial preview · stopped at ${stopped.line}:${stopped.column}`, "partial");
    } else {
      showPreviewMessage("");
    }
  }

  private async readScene(revision: number): Promise<RenderScene> {
    const scene = await executeJson<RenderScene>(this.host, "scene");
    if (scene.source.currentRevision !== revision || (!scene.source.stale && scene.source.displayedRevision !== revision)) {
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
