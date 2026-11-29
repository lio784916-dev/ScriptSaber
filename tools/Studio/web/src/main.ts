import { createWasmHost, executeJson, executeText, type StudioHost } from "./host";
import { WebGlPreview, type RenderScene } from "./preview";
import "./style.css";

interface Diagnostic {
  line: number;
  column: number;
  message: string;
}

const initialExample = "etched-saber";
const app = document.querySelector<HTMLElement>(".studio")!;
const exampleSelect = element<HTMLSelectElement>("example-select");
const canvas = element<HTMLCanvasElement>("preview-canvas");
const previewMessage = element("preview-message");
const geometryStats = element("geometry-stats");
const rendererMode = element("renderer-mode");
const documentName = element("document-name");
const sourceCode = element("source-code");
const lineNumbers = element("line-numbers");
const diagnosticCount = element("diagnostic-count");
const diagnosticReports = element("diagnostic-reports");
const statusBar = element("engine-status");
const numberFormat = new Intl.NumberFormat("en");

void start().catch((error: unknown) => {
  app.dataset.ready = "error";
  canvas.dataset.renderState = "error";
  canvas.hidden = true;
  rendererMode.hidden = true;
  geometryStats.textContent = "";
  documentName.textContent = "Source unavailable";
  showPreviewMessage("Preview unavailable.");
  setStatus("error", errorMessage("Studio could not start", error));
  showDiagnosticMessage("Diagnostics unavailable.");
});

async function start() {
  const host = await createWasmHost(initialExample);
  const { examples } = await executeJson<{ examples: string[] }>(host, "examples");
  for (const example of examples) exampleSelect.add(new Option(exampleTitle(example), example));
  exampleSelect.value = initialExample;

  const preview = new WebGlPreview(canvas);
  await showDocument(host, preview);
  app.dataset.example = initialExample;
  app.dataset.ready = canvas.dataset.renderState === "error" ? "error" : "true";
  exampleSelect.disabled = false;

  exampleSelect.addEventListener("change", () => {
    void switchExample(host, preview, exampleSelect.value);
  });
  canvas.addEventListener("webglcontextlost", () => {
    canvas.dataset.renderState = "error";
    app.dataset.ready = "error";
    rendererMode.hidden = true;
    geometryStats.textContent = "";
    showPreviewMessage("WebGL2 was interrupted. Reload Studio to restore the preview.");
  });
}

async function switchExample(host: StudioHost, preview: WebGlPreview, example: string) {
  const hadFocus = document.activeElement === exampleSelect;
  const previousExample = app.dataset.example ?? initialExample;
  const previousReady = app.dataset.ready ?? "error";
  exampleSelect.disabled = true;
  app.dataset.ready = "loading";
  setStatus("loading", `Opening ${exampleTitle(example)}…`);
  let didOpen = false;
  try {
    await host.execute(`example ${example}`);
    didOpen = true;
    await showDocument(host, preview);
    app.dataset.example = example;
    app.dataset.ready = canvas.dataset.renderState === "error" ? "error" : "true";
  } catch (error) {
    if (didOpen) {
      app.dataset.ready = "error";
      delete app.dataset.example;
      documentName.textContent = "Source unavailable";
      sourceCode.textContent = "";
      lineNumbers.textContent = "";
      diagnosticCount.hidden = true;
      showDiagnosticMessage("Diagnostics unavailable.");
      canvas.dataset.renderState = "error";
      canvas.hidden = true;
      rendererMode.hidden = true;
      geometryStats.textContent = "";
      showPreviewMessage("Preview unavailable.");
    } else {
      exampleSelect.value = previousExample;
      app.dataset.ready = previousReady;
    }
    setStatus("error", errorMessage("The example could not be displayed", error));
  } finally {
    exampleSelect.disabled = false;
    if (hadFocus && document.activeElement === document.body) exampleSelect.focus();
  }
}

async function showDocument(host: StudioHost, preview: WebGlPreview) {
  const { steps } = await executeJson<{ steps: unknown[] }>(host, "steps");
  await host.execute(`step ${steps.length}`);
  const [text, { name }, { diagnostics }, scene] = await Promise.all([
    executeText(host, "show"),
    executeJson<{ name: string }>(host, "status"),
    executeJson<{ diagnostics: Diagnostic[] }>(host, "diagnostics"),
    executeJson<RenderScene>(host, "scene"),
  ]);
  documentName.textContent = name;
  documentName.title = name;
  sourceCode.textContent = text;
  lineNumbers.textContent = text.split(/\r\n|\r|\n/).map((_, index) => index + 1).join("\n");
  sourceCode.parentElement?.scrollTo(0, 0);
  showDiagnostics(diagnostics);

  canvas.hidden = false;
  const { sabers, meshes, triangles } = preview.setScene(scene);
  const stopped = scene.evaluationStopped;
  if (canvas.dataset.renderState !== "error") {
    rendererMode.hidden = false;
    geometryStats.textContent = [quantity(sabers, "saber"), quantity(meshes, "mesh", "meshes"), quantity(triangles, "triangle")].join(" · ");
    const message = stopped
      ? `Evaluation stopped at ${stopped.line}:${stopped.column}.`
      : triangles === 0 ? "No saber geometry to display." : "";
    showPreviewMessage(message);
  }
  if (stopped) {
    setStatus("issue", stopped.message);
  } else if (diagnostics.length > 0) {
    setStatus("issue", "Source has diagnostics");
  } else {
    setStatus("ready", "Engine ready");
  }
}

function showDiagnostics(diagnostics: Diagnostic[]) {
  diagnosticCount.hidden = false;
  diagnosticCount.textContent = numberFormat.format(diagnostics.length);
  if (diagnostics.length === 0) {
    showDiagnosticMessage("No diagnostics.");
    return;
  }
  const reports = document.createElement("ul");
  reports.className = "diagnostics-list";
  for (const diagnostic of diagnostics) {
    const report = document.createElement("li");
    const position = document.createElement("span");
    position.className = "diagnostic-position";
    position.textContent = `${diagnostic.line}:${diagnostic.column}`;
    report.append(position, diagnostic.message);
    reports.append(report);
  }
  diagnosticReports.replaceChildren(reports);
}

function showDiagnosticMessage(message: string) {
  const content = document.createElement("p");
  content.className = "diagnostics-empty";
  content.textContent = message;
  diagnosticReports.replaceChildren(content);
}

function showPreviewMessage(message: string) {
  previewMessage.textContent = message;
  previewMessage.hidden = message.length === 0;
}

function setStatus(state: "loading" | "ready" | "issue" | "error", message: string) {
  statusBar.dataset.state = state;
  statusBar.textContent = message;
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
