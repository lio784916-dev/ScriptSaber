import { downloadBlob } from "./download";
import {
  buildAiPrompt,
  defaultExportFilename,
  extractPastedCommands,
  type AiPromptSnapshot,
  type AiReplyFormat,
} from "./sharing-format";

export type SharingTab = "ai" | "paste" | "toml";

export interface TomlSnapshot {
  toml: string;
  documentName: string;
}

export interface SharingPanelCallbacks {
  onLoadAiPromptSnapshot(): Promise<AiPromptSnapshot>;
  onCapturePreviewPng(): { documentName: string; image: Promise<Blob> };
  onLoadToml(): Promise<TomlSnapshot>;
  onExportToml?(name: string): Promise<boolean>;
  onApplySource(text: string): Promise<void>;
  onApplyCommands(commands: string): Promise<void>;
  onRestoreToml(toml: string): Promise<void>;
  onAppliedNotice(message: string): void;
}

export class SharingPanel {
  private readonly dialog = el<HTMLDialogElement>("share-dialog");
  private readonly closeButton = el<HTMLButtonElement>("share-close");
  private readonly notice = el<HTMLElement>("share-notice");
  private readonly tabs: Record<SharingTab, HTMLButtonElement> = {
    ai: el<HTMLButtonElement>("share-tab-ai"),
    paste: el<HTMLButtonElement>("share-tab-paste"),
    toml: el<HTMLButtonElement>("share-tab-toml"),
  };
  private readonly panels: Record<SharingTab, HTMLElement> = {
    ai: el<HTMLElement>("share-panel-ai"),
    paste: el<HTMLElement>("share-panel-paste"),
    toml: el<HTMLElement>("share-panel-toml"),
  };

  private readonly aiRequest = el<HTMLTextAreaElement>("ai-request-input");
  private readonly aiReplyFormat = el<HTMLSelectElement>("ai-reply-format");
  private readonly aiPromptOutput = el<HTMLTextAreaElement>("ai-prompt-output");
  private readonly copyAiButton = el<HTMLButtonElement>("copy-ai-prompt");
  private readonly downloadAiButton = el<HTMLButtonElement>("download-ai-prompt");
  private readonly refreshAiButton = el<HTMLButtonElement>("refresh-ai-prompt");
  private readonly savePreviewButton = el<HTMLButtonElement>("save-preview-png");
  private readonly copyPreviewButton = el<HTMLButtonElement>("copy-preview-image");

  private readonly pasteMode = el<HTMLSelectElement>("paste-mode");
  private readonly pasteInput = el<HTMLTextAreaElement>("paste-input");
  private readonly applyPasteButton = el<HTMLButtonElement>("apply-paste");
  private readonly clearPasteButton = el<HTMLButtonElement>("clear-paste");

  private readonly tomlExportOutput = el<HTMLTextAreaElement>("toml-export-output");
  private readonly copyTomlButton = el<HTMLButtonElement>("copy-toml");
  private readonly downloadTomlButton = el<HTMLButtonElement>("download-toml");
  private readonly tomlRestoreInput = el<HTMLTextAreaElement>("toml-restore-input");
  private readonly restoreTomlButton = el<HTMLButtonElement>("restore-toml");

  private cachedAi: AiPromptSnapshot | null = null;
  private aiPrompt = "";
  private cachedToml: TomlSnapshot | null = null;
  private busy = false;

  constructor(private readonly callbacks: SharingPanelCallbacks) {
    if (callbacks.onExportToml) this.downloadTomlButton.textContent = "Save .toml";
    this.bindEvents();
    this.setButtonsDisabled(false);
  }

  async open(tab: SharingTab = "ai") {
    this.clearNotice();
    this.selectTab(tab, false);
    if (!this.dialog.open) {
      this.dialog.showModal();
    }
    if (tab === "ai") await this.refreshAiPrompt();
    else if (tab === "toml") await this.refreshToml();
  }

  isOpen(): boolean {
    return this.dialog.open;
  }

  close() {
    if (this.dialog.open) this.dialog.close();
  }

  private bindEvents() {
    this.closeButton.addEventListener("click", () => this.close());
    this.dialog.addEventListener("click", (event) => {
      if (event.target === this.dialog && !this.busy) this.close();
    });

    this.dialog.addEventListener("cancel", (event) => {
      if (this.busy) event.preventDefault();
    });

    for (const tab of ["ai", "paste", "toml"] as const) {
      this.tabs[tab].addEventListener("click", () => {
        this.selectTab(tab, true);
      });
    }

    const rebuildPrompt = () => this.updateAiPromptPreview();
    this.aiRequest.addEventListener("input", rebuildPrompt);
    this.aiReplyFormat.addEventListener("change", rebuildPrompt);
    this.refreshAiButton.addEventListener("click", () => void this.refreshAiPrompt());
    this.copyAiButton.addEventListener("click", () => void this.copyText(this.aiPrompt, "AI prompt copied to clipboard."));
    this.downloadAiButton.addEventListener("click", () => {
      if (!this.aiPrompt) return;
      const name = defaultExportFilename(this.cachedAi?.documentName ?? "scriptsaber-studio", ".md");
      downloadTextFile(name, this.aiPrompt, "text/markdown;charset=utf-8");
      this.showNotice("success", `Downloaded ${name}.`);
    });
    this.savePreviewButton.addEventListener("click", () => void this.savePreviewPng());
    this.copyPreviewButton.addEventListener("click", () => void this.copyPreviewImage());

    this.clearPasteButton.addEventListener("click", () => {
      this.pasteInput.value = "";
      this.clearNotice();
      this.pasteInput.focus();
    });
    this.applyPasteButton.addEventListener("click", () => void this.handleApplyPaste());

    this.copyTomlButton.addEventListener("click", () => void this.copyText(this.cachedToml?.toml ?? "", "Session TOML copied to clipboard."));
    this.downloadTomlButton.addEventListener("click", () => void this.exportToml());
    this.restoreTomlButton.addEventListener("click", () => void this.handleRestoreToml());
  }

  private selectTab(tab: SharingTab, loadData: boolean) {
    this.clearNotice();
    for (const key of ["ai", "paste", "toml"] as const) {
      const selected = key === tab;
      this.tabs[key].setAttribute("aria-selected", String(selected));
      this.panels[key].hidden = !selected;
    }
    if (loadData) {
      if (tab === "ai") void this.refreshAiPrompt();
      else if (tab === "toml") void this.refreshToml();
    }
  }

  private async refreshAiPrompt() {
    await this.withBusy(async () => {
      this.cachedAi = null;
      this.updateAiPromptPreview();
      this.cachedAi = await this.callbacks.onLoadAiPromptSnapshot();
      this.updateAiPromptPreview();
    }, "Could not prepare AI prompt");
  }

  private updateAiPromptPreview() {
    if (!this.cachedAi) {
      this.aiPrompt = "";
      this.aiPromptOutput.value = "";
      return;
    }
    const format: AiReplyFormat = this.aiReplyFormat.value === "commands" ? "commands" : "source";
    // A textarea normalizes line endings. Keep the prompt built from the exact Engine source for export.
    this.aiPrompt = buildAiPrompt({
      snapshot: this.cachedAi,
      request: this.aiRequest.value,
      replyFormat: format,
    });
    this.aiPromptOutput.value = this.aiPrompt;
  }

  private async savePreviewPng() {
    await this.withBusy(async () => {
      const { documentName, image } = this.callbacks.onCapturePreviewPng();
      const name = defaultExportFilename(documentName, ".png");
      downloadBlob(name, await image);
      this.showNotice("success", `Download started for ${name}.`);
    }, "Could not save preview PNG");
  }

  private async copyPreviewImage() {
    await this.withBusy(async () => {
      const clipboard = navigator.clipboard;
      if (typeof clipboard?.write !== "function" || typeof ClipboardItem !== "function"
        || ClipboardItem.supports?.("image/png") === false) {
        this.showNotice("error", "Image clipboard is unavailable. Use Save PNG to attach the preview.");
        return;
      }
      // Start the write during the click so encoding can finish after user activation expires.
      const { image } = this.callbacks.onCapturePreviewPng();
      const write = async () => clipboard.write([new ClipboardItem({ "image/png": image })]);
      const [captured, copied] = await Promise.allSettled([image, write()]);
      if (captured.status === "rejected") throw captured.reason;
      if (copied.status === "rejected") {
        this.showNotice("error", "Image clipboard could not be written. Use Save PNG to attach the preview.");
        return;
      }
      this.showNotice("success", "3D preview image copied to clipboard.");
    }, "Could not copy preview image");
  }

  private async refreshToml() {
    await this.withBusy(async () => {
      this.cachedToml = null;
      this.tomlExportOutput.value = "";
      this.cachedToml = await this.callbacks.onLoadToml();
      this.tomlExportOutput.value = this.cachedToml.toml;
    }, "Could not export session TOML");
  }

  private async exportToml() {
    if (!this.cachedToml) return;
    const name = defaultExportFilename(this.cachedToml.documentName, ".toml");
    const exportNative = this.callbacks.onExportToml;
    if (exportNative) {
      await this.withBusy(async () => {
        if (await exportNative(name)) this.showNotice("success", "Session TOML saved.");
      }, "Could not save session TOML");
      return;
    }
    downloadTextFile(name, this.cachedToml.toml, "application/toml;charset=utf-8");
    this.showNotice("success", `Downloaded ${name}.`);
  }

  private async handleApplyPaste() {
    const raw = this.pasteInput.value;
    if (!raw.trim()) {
      this.showNotice("error", "Paste a .scriptsaber source or logical commands first.");
      return;
    }
    const mode = this.pasteMode.value === "commands" ? "commands" : "source";
    await this.withBusy(async () => {
      if (mode === "source") {
        await this.callbacks.onApplySource(raw);
        this.callbacks.onAppliedNotice("Applied pasted source.");
      } else {
        const commands = extractPastedCommands(raw);
        await this.callbacks.onApplyCommands(commands);
        this.callbacks.onAppliedNotice("Applied pasted logical commands.");
      }
      this.pasteInput.value = "";
      this.close();
    }, mode === "source" ? "Could not apply pasted source" : "Could not apply pasted commands");
  }

  private async handleRestoreToml() {
    const toml = this.tomlRestoreInput.value;
    if (!toml.trim()) {
      this.showNotice("error", "Paste a session TOML snapshot first.");
      return;
    }
    await this.withBusy(async () => {
      await this.callbacks.onRestoreToml(toml);
      this.tomlRestoreInput.value = "";
      this.callbacks.onAppliedNotice("Restored session from TOML.");
      this.close();
    }, "Could not restore session TOML");
  }

  private async copyText(text: string, successMessage: string) {
    if (!text) return;
    try {
      if (!navigator.clipboard?.writeText) {
        throw new Error("Clipboard API is unavailable in this browser context.");
      }
      await navigator.clipboard.writeText(text);
      this.showNotice("success", successMessage);
    } catch (error) {
      this.showNotice("error", formatError("Could not copy to clipboard", error));
    }
  }

  private async withBusy(action: () => Promise<void>, failureContext: string) {
    if (this.busy) return;
    this.busy = true;
    this.setButtonsDisabled(true);
    this.clearNotice();
    try {
      await action();
    } catch (error) {
      this.showNotice("error", formatError(failureContext, error));
    } finally {
      this.busy = false;
      this.setButtonsDisabled(false);
    }
  }

  private setButtonsDisabled(disabled: boolean) {
    this.closeButton.disabled = disabled;
    for (const tab of Object.values(this.tabs)) tab.disabled = disabled;
    this.clearPasteButton.disabled = disabled;
    this.pasteMode.disabled = disabled;
    this.pasteInput.readOnly = disabled;
    this.tomlRestoreInput.readOnly = disabled;
    this.copyAiButton.disabled = disabled || !this.cachedAi;
    this.downloadAiButton.disabled = disabled || !this.cachedAi;
    this.refreshAiButton.disabled = disabled;
    this.savePreviewButton.disabled = disabled;
    this.copyPreviewButton.disabled = disabled;
    this.applyPasteButton.disabled = disabled;
    this.copyTomlButton.disabled = disabled || !this.cachedToml;
    this.downloadTomlButton.disabled = disabled || !this.cachedToml;
    this.restoreTomlButton.disabled = disabled;
  }

  private showNotice(state: "success" | "error", message: string) {
    this.notice.dataset.state = state;
    this.notice.textContent = message;
    this.notice.hidden = message.length === 0;
  }

  private clearNotice() {
    this.notice.hidden = true;
    this.notice.textContent = "";
  }
}

function downloadTextFile(filename: string, content: string, mimeType: string) {
  downloadBlob(filename, new Blob([content], { type: mimeType }));
}

function formatError(context: string, error: unknown): string {
  return error instanceof Error ? `${context}. ${error.message}` : `${context}.`;
}

function el<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Missing sharing element #${id}.`);
  return found as T;
}
