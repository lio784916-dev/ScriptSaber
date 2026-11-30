import { autocompletion, closeCompletion, pickedCompletion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { defaultKeymap, indentWithTab } from "@codemirror/commands";
import { setDiagnostics, type Diagnostic } from "@codemirror/lint";
import { Annotation, ChangeSet, Compartment, EditorSelection, EditorState, Prec, StateEffect, StateField, Transaction, type Text } from "@codemirror/state";
import { Decoration, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers, type DecorationSet, type ViewUpdate } from "@codemirror/view";

import { EditorText, normalizeEditorText, scalarEditorChanges, type EditorChangeRange } from "./editor-text";
import { executeJson, executeText, type SaveFileResult, type StudioHost } from "./host";
import type { SourceRange } from "./protocol";

export interface StudioDiagnostic {
  start: number;
  end: number;
  line: number;
  column: number;
  message: string;
}

export interface EditorSnapshot {
  name: string;
  revision: number;
  source: string;
  diagnostics: StudioDiagnostic[];
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
}

export interface StudioSignature {
  operation: string;
  activeParameter: number | null;
  parameters: {
    name: string;
    type: string;
    dimension: string | null;
    optional: boolean;
  }[];
}

export type EditorPhase = "idle" | "pending" | "composing";

interface EditorOptions {
  parent: HTMLElement;
  host: StudioHost;
  onState(snapshot: EditorSnapshot): void | Promise<void>;
  onError(error: unknown): void;
  onPhase?(phase: EditorPhase): void;
  onSignature?(signature: StudioSignature | null): void;
}

interface EngineStatus {
  name: string;
  revision: number;
  dirty: boolean;
  cursor: { line: number; column: number };
  canUndo: boolean;
  canRedo: boolean;
}

interface EngineCompletion {
  revision: number;
  offset: number;
  candidates: {
    label: string;
    insertText: string;
    replacement: { start: number; end: number };
    kind: string;
  }[];
  signature: StudioSignature | null;
}

interface PendingEdit {
  changes: ChangeSet;
  doc: Text;
}

const appliedByHost = Annotation.define<boolean>();
const setStepHighlightEffect = StateEffect.define<{ from: number; to: number } | null>();
const setProvenanceHighlightEffect = StateEffect.define<readonly { from: number; to: number }[]>();

const stepHighlightDeco = Decoration.mark({ class: "cm-step-highlight" });
const provenanceHighlightDeco = Decoration.mark({ class: "cm-provenance-highlight" });

const stepHighlightField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(decorations, transaction) {
    if (transaction.docChanged) decorations = Decoration.none;
    for (const effect of transaction.effects) {
      if (effect.is(setStepHighlightEffect)) {
        if (!effect.value || effect.value.from >= effect.value.to) return Decoration.none;
        return Decoration.set([stepHighlightDeco.range(effect.value.from, effect.value.to)]);
      }
    }
    return decorations;
  },
  provide: field => EditorView.decorations.from(field),
});

const provenanceHighlightField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(decorations, transaction) {
    if (transaction.docChanged) decorations = Decoration.none;
    for (const effect of transaction.effects) {
      if (effect.is(setProvenanceHighlightEffect)) {
        const ranges = effect.value
          .filter(range => range.from < range.to)
          .map(range => provenanceHighlightDeco.range(range.from, range.to));
        return ranges.length > 0 ? Decoration.set(ranges, true) : Decoration.none;
      }
    }
    return decorations;
  },
  provide: field => EditorView.decorations.from(field),
});

/** CodeMirror displays and collects edits. Studio Engine owns the document and history. */
export class StudioEditor {
  private readonly options: EditorOptions;
  private readonly view: EditorView;
  private readonly access = new Compartment();
  private source = new EditorText("");
  private documentName = "";
  private revision = 0;
  private engineCursor: EngineStatus["cursor"] | undefined;
  private canUndo = false;
  private canRedo = false;
  private pending = ChangeSet.empty(0);
  private readonly batches: PendingEdit[] = [];
  private editRejected = false;
  private queue: Promise<void> = Promise.resolve();
  private queuedOperations = 0;
  private scheduled = false;
  private committing = false;
  private unpublished = false;
  private locks = 0;
  private liveLocked = false;
  private composing = false;
  private compositionEnd: ReturnType<typeof setTimeout> | undefined;
  private editContext: EventTarget | null = null;
  private phase: EditorPhase | undefined;
  private diagnostics: StudioDiagnostic[] = [];
  private disposed = false;
  private query: { doc: Text; position: number; result: Promise<EngineCompletion | null> } | null = null;

  constructor(options: EditorOptions) {
    this.options = options;
    this.view = new EditorView({
      parent: options.parent,
      state: EditorState.create({
        extensions: [
          this.access.of(editable(false)),
          EditorView.contentAttributes.of({ "aria-label": "Source code", spellcheck: "false", autocapitalize: "off" }),
          lineNumbers(),
          highlightActiveLine(),
          highlightActiveLineGutter(),
          stepHighlightField,
          provenanceHighlightField,
          EditorView.theme({}, { dark: true }),
          keymap.of([...defaultKeymap, indentWithTab]),
          Prec.highest(keymap.of([
            { key: "Mod-z", run: () => this.historyInput("undo"), shift: () => this.historyInput("redo") },
            { key: "Mod-y", run: () => this.historyInput("redo") },
          ])),
          autocompletion({ override: [context => this.complete(context)] }),
          EditorView.domEventObservers({ compositionstart: this.startIme, compositionend: this.finishIme }),
          EditorView.domEventHandlers({ beforeinput: event => {
            if (event.inputType === "historyUndo") return this.historyInput("undo");
            if (event.inputType === "historyRedo") return this.historyInput("redo");
            return false;
          } }),
          EditorView.updateListener.of(update => this.onUpdate(update)),
        ],
      }),
    });
  }

  useDocument(action?: () => Promise<boolean | void>): Promise<void> {
    return this.exclusive(async () => {
      if (action) {
        if (await action() === false) return;
        this.revision = 0;
      }
      const [source, status] = await Promise.all([
        executeText(this.options.host, "show"),
        this.status(),
      ]);
      this.loadSource(source, status);
      this.view.scrollDOM.scrollTo(0, 0);
      await this.publish(status);
    });
  }

  updatePreview<T>(update: () => Promise<T>): Promise<T> {
    // A scene read and its view commands must observe one source revision.
    return this.enqueue(() => {
      this.requireNoLiveUpdate();
      return update();
    });
  }

  readSharingSnapshot<T>(read: () => Promise<T>): Promise<T> {
    return this.enqueue(async () => {
      this.requireNoLiveUpdate();
      await this.syncCursor();
      return read();
    });
  }

  tryLockForLiveUpdate(): boolean {
    if (this.disposed || this.revision === 0 || this.liveLocked || this.locks > 0 || this.queuedOperations > 0
      || this.composing || this.view.compositionStarted || this.unpublished || this.hasPendingEdits()) return false;
    this.liveLocked = true;
    this.query = null;
    closeCompletion(this.view);
    this.options.onSignature?.(null);
    this.syncAccess();
    return true;
  }

  syncFromLive(documentChanged: boolean, cursorChanged: boolean): Promise<void> {
    return this.enqueue(async () => {
      if (!this.liveLocked || this.hasPendingEdits()) throw new Error("Studio has unfinished editor input.");
      const [source, status] = await Promise.all([executeText(this.options.host, "show"), this.status()]);
      if (documentChanged || status.revision !== this.revision || source !== this.source.source) {
        this.loadSource(source, status);
      } else if (cursorChanged || this.engineCursor?.line !== status.cursor.line
        || this.engineCursor.column !== status.cursor.column) {
        this.applyEngineCursor(status.cursor, true);
      }
      this.documentName = status.name;
      await this.publish(status);
    });
  }

  unlockLiveUpdate(): void {
    this.liveLocked = false;
    this.syncAccess();
    this.requestSignature();
  }

  undo(): Promise<void> { return this.history("undo"); }
  redo(): Promise<void> { return this.history("redo"); }

  async flush(): Promise<void> {
    if (this.compositionEnd !== undefined) await this.waitForFinalInput();
    this.requireFinishedComposition();
    await this.enqueue(() => {
      this.requireNoLiveUpdate();
      this.requireFinishedComposition();
      return this.commitPending();
    });
  }

  saveFile(name: string): Promise<SaveFileResult> {
    return this.exclusive(async () => {
      this.requireDocument();
      const result = await this.options.host.saveFile(name);
      if (result === "saved") {
        const status = await this.status();
        this.documentName = status.name;
        await this.publish(status);
      }
      return result;
    });
  }

  jumpTo(diagnostic: StudioDiagnostic): void {
    if (!this.diagnostics.includes(diagnostic) || this.phase !== "idle" || this.liveLocked) return;
    const anchor = this.source.editorAt(diagnostic.start, -1);
    if (anchor === undefined) return;
    this.view.dispatch({ selection: { anchor }, effects: EditorView.scrollIntoView(anchor, { y: "center" }) });
    this.focus();
  }

  getRevision(): number { return this.revision; }

  setStepHighlight(range: SourceRange | null): void {
    const mapped = range ? this.mapSourceRange(range) : null;
    this.view.dispatch({
      effects: setStepHighlightEffect.of(mapped),
      annotations: appliedByHost.of(true),
    });
  }

  setProvenanceHighlight(ranges: readonly SourceRange[], scrollToFirst = false): void {
    const mapped = ranges.flatMap(range => {
      const editorRange = this.mapSourceRange(range);
      return editorRange ? [editorRange] : [];
    });
    const effects: StateEffect<unknown>[] = [setProvenanceHighlightEffect.of(mapped)];
    if (scrollToFirst && mapped.length > 0) {
      effects.push(EditorView.scrollIntoView(mapped[0].from, { y: "center" }));
    }
    this.view.dispatch({
      effects,
      annotations: appliedByHost.of(true),
    });
  }

  jumpToRange(range: SourceRange): void {
    if (this.liveLocked) return;
    const mapped = this.mapSourceRange(range);
    if (!mapped) return;
    this.view.dispatch({
      selection: { anchor: mapped.from },
      effects: [
        setProvenanceHighlightEffect.of([mapped]),
        EditorView.scrollIntoView(mapped.from, { y: "center" }),
      ],
      annotations: appliedByHost.of(true),
    });
    this.focus();
  }

  applyExternalEdit(operation: () => Promise<{ committed: boolean }>): Promise<void> {
    return this.exclusive(async () => {
      this.requireDocument();
      const selectionHead = this.view.state.selection.main.head;
      const { committed } = await operation();
      if (!committed) return;
      const [source, status] = await Promise.all([executeText(this.options.host, "show"), this.status()]);
      this.loadSource(source, status, true, selectionHead);
      await this.publish(status);
    });
  }

  syncAfterEngineCommand(operation: () => Promise<void>): Promise<void> {
    return this.exclusive(async () => {
      this.requireDocument();
      await this.syncCursor();
      try {
        await operation();
      } finally {
        // A command batch can fail after applying its first edits.
        const [source, status] = await Promise.all([executeText(this.options.host, "show"), this.status()]);
        if (status.revision !== this.revision || status.name !== this.documentName || source !== this.source.source) {
          this.loadSource(source, status);
        } else {
          this.applyEngineCursor(status.cursor);
        }
        await this.publish(status);
      }
    });
  }

  focus(): void { this.view.focus(); }

  destroy(): void {
    this.disposed = true;
    clearTimeout(this.compositionEnd);
    this.observeEditContext(null);
    this.view.destroy();
  }

  private onUpdate(update: ViewUpdate): void {
    if (update.transactions.some(transaction => transaction.annotation(appliedByHost))) return;
    if (update.docChanged) {
      this.pending = this.pending.compose(update.changes);
      this.diagnostics = [];
      this.unpublished = true;
      this.scheduleEdit();
      this.setPhase();
    }
    if (update.docChanged || update.selectionSet || update.focusChanged) this.requestSignature();
  }

  private readonly startIme = (): void => {
    if (this.locks > 0 || this.liveLocked || this.revision === 0 || this.disposed) return;
    clearTimeout(this.compositionEnd);
    this.compositionEnd = undefined;
    if (!this.composing) this.sealPendingEdit();
    this.composing = true;
    this.options.onSignature?.(null);
    this.setPhase();
  };

  private readonly finishIme = (): void => {
    if (!this.composing) return;
    clearTimeout(this.compositionEnd);
    // Let CodeMirror consume the final DOM input from the composition event.
    this.compositionEnd = setTimeout(() => {
      this.compositionEnd = undefined;
      this.sealPendingEdit();
      this.composing = false;
      this.query = null;
      this.scheduleEdit();
      this.setPhase();
      this.requestSignature();
    }, 0);
  };

  private observeEditContext(context: EventTarget | null): void {
    if (context === this.editContext) return;
    this.editContext?.removeEventListener("compositionstart", this.startIme);
    this.editContext?.removeEventListener("compositionend", this.finishIme);
    this.editContext = context;
    context?.addEventListener("compositionstart", this.startIme);
    context?.addEventListener("compositionend", this.finishIme);
  }

  private requireFinishedComposition(): void {
    if (this.composing || this.view.compositionStarted) throw new Error("Finish text composition first.");
  }

  private requireNoLiveUpdate(): void {
    if (this.liveLocked) throw new Error("A live Studio command is in progress.");
  }

  private waitForFinalInput(): Promise<void> {
    return new Promise(resolve => setTimeout(resolve, 0));
  }

  private requireDocument(): void {
    if (this.revision === 0) throw new Error("Open a Studio document first.");
  }

  private setPhase(): void {
    if (this.disposed) return;
    const phase = this.composing ? "composing"
      : this.locks > 0 || this.scheduled || this.committing || this.hasPendingEdits() ? "pending" : "idle";
    if (this.phase !== phase) {
      this.phase = phase;
      this.options.onPhase?.(phase);
    }
  }

  private syncAccess(): void {
    if (this.disposed) return;
    const enabled = this.revision !== 0 && this.locks === 0 && !this.liveLocked;
    if (this.view.state.facet(EditorView.editable) !== enabled) this.view.dispatch({ effects: this.access.reconfigure(editable(enabled)) });
    this.observeEditContext((this.view.contentDOM as HTMLElement & { editContext?: EventTarget | null }).editContext ?? null);
    this.setPhase();
  }

  private enqueue<T>(operation: () => T | Promise<T>): Promise<T> {
    this.queuedOperations++;
    const result = this.queue.then(operation).finally(() => { this.queuedOperations--; });
    this.queue = result.then(() => undefined, () => undefined);
    return result;
  }

  private async exclusive<T>(operation: () => Promise<T>): Promise<T> {
    if (this.compositionEnd !== undefined) await this.waitForFinalInput();
    this.requireNoLiveUpdate();
    this.requireFinishedComposition();
    const wasFocused = this.view.hasFocus;
    this.locks++;
    this.query = null;
    closeCompletion(this.view);
    this.options.onSignature?.(null);
    this.syncAccess();
    try {
      return await this.enqueue(async () => {
        await this.commitPending();
        return operation();
      });
    } finally {
      this.locks--;
      this.syncAccess();
      const document = this.view.dom.ownerDocument;
      if (!this.disposed && this.locks === 0 && wasFocused && document.activeElement === document.body) this.focus();
    }
  }

  private scheduleEdit(): void {
    const committable = !this.composing || this.batches.length > (this.editRejected ? 1 : 0);
    if (this.disposed || this.scheduled || !this.unpublished || !committable) return;
    this.scheduled = true;
    void this.enqueue(async () => {
      this.scheduled = false;
      await this.commitPending();
    }).catch(error => this.options.onError(error)).finally(() => this.setPhase());
  }

  private async commitPending(): Promise<void> {
    if (this.disposed || !this.unpublished) return;
    if (!this.composing) this.sealPendingEdit();
    this.committing = true;
    this.setPhase();
    try {
      while (this.batches.length > 0) {
        this.combineRejectedEdit();
        try {
          await this.commitEdit(this.batches[0]);
        } catch (error) {
          this.editRejected = true;
          throw error;
        }
        this.editRejected = false;
        this.batches.shift();
      }
      if (!this.hasPendingEdits() && !this.composing) await this.publish(await this.status());
    } finally {
      this.committing = false;
      this.setPhase();
    }
  }

  private hasPendingEdits(): boolean {
    return this.batches.length > 0 || !this.pending.empty;
  }

  private sealPendingEdit(): void {
    if (this.pending.empty) return;
    const doc = this.view.state.doc;
    this.batches.push({ changes: this.pending, doc });
    this.pending = ChangeSet.empty(doc.length);
  }

  private combineRejectedEdit(): void {
    if (!this.editRejected || this.batches.length < 2) return;
    // Keep the local draft on rejection. Further input can repair it before a retry.
    const [first, ...later] = this.batches;
    const combined = later.reduce((edit, next) => ({
      changes: edit.changes.compose(next.changes), doc: next.doc,
    }), first);
    this.batches.splice(0, this.batches.length, combined);
  }

  private async commitEdit(edit: PendingEdit): Promise<void> {
    const document = edit.doc.toString();
    if (document === this.source.editor) return;

    const ranges: EditorChangeRange[] = [];
    edit.changes.iterChanges((fromA, toA, fromB, toB) => ranges.push({ fromA, toA, fromB, toB }));
    const next = this.source.apply(scalarEditorChanges(this.source.editor, document, ranges));
    if (next.source.editor !== document) throw new Error("The editor and Studio source diverged.");

    const previous = this.revision;
    const stop = await executeJson<{ revision: number; currentRevision?: number }>(
      this.options.host, `replace-text ${previous} ${JSON.stringify(next.replacements)}`,
    );
    this.revision = stop.currentRevision ?? stop.revision;
    this.source = next.source;
  }

  private historyInput(direction: "undo" | "redo"): boolean {
    if (this.liveLocked) return true;
    if ((this.composing && this.compositionEnd === undefined) || this.view.compositionStarted) return false;
    void this.history(direction).catch(error => this.options.onError(error));
    return true;
  }

  private async syncCursor(): Promise<void> {
    const position = this.view.state.selection.main.head;
    const line = this.view.state.doc.lineAt(position);
    const prefix = line.text.slice(0, position - line.from);
    const column = Array.from(line.number === 1 ? prefix.replace(/^\ufeff/, "") : prefix).length + 1;
    await this.options.host.execute(`cursor ${line.number} ${column}`);
    this.engineCursor = { line: line.number, column };
  }

  private history(direction: "undo" | "redo"): Promise<void> {
    return this.exclusive(async () => {
      this.requireDocument();
      if (direction === "undo" ? !this.canUndo : !this.canRedo) return;
      await this.syncCursor();
      await executeJson(this.options.host, `${direction} ${this.revision}`);
      this.revision = 0;
      const [source, status] = await Promise.all([executeText(this.options.host, "show"), this.status()]);
      this.loadSource(source, status);
      await this.publish(status);
    });
  }

  private loadSource(source: string, status: EngineStatus, preserveSelection = false, previousHead?: number): void {
    if (this.disposed) return;
    this.source = new EditorText(source);
    this.documentName = status.name;
    this.revision = status.revision;
    this.batches.length = 0;
    this.editRejected = false;
    this.pending = ChangeSet.empty(this.source.editor.length);
    this.query = null;
    this.diagnostics = [];
    const doc = this.view.state.toText(this.source.editor);
    const anchor = preserveSelection && previousHead !== undefined
      ? Math.min(previousHead, doc.length) : cursorPosition(doc, status.cursor);
    this.view.dispatch({
      changes: { from: 0, to: this.view.state.doc.length, insert: doc },
      selection: { anchor },
      annotations: appliedByHost.of(true),
      scrollIntoView: !preserveSelection,
    });
  }

  private applyEngineCursor(cursor: EngineStatus["cursor"], collapseSelection = false): void {
    const anchor = cursorPosition(this.view.state.doc, cursor);
    const selection = this.view.state.selection.main;
    if (anchor === selection.head && (!collapseSelection || selection.empty)) return;
    this.view.dispatch({ selection: { anchor }, scrollIntoView: true, annotations: appliedByHost.of(true) });
  }

  private mapSourceRange(range: SourceRange): { from: number; to: number } | null {
    if (this.disposed || this.composing || this.view.compositionStarted
      || range.revision !== this.revision || this.hasPendingEdits()) return null;
    const from = this.source.editorAt(range.start, -1);
    const to = this.source.editorAt(range.end, 1);
    if (from === undefined || to === undefined || from >= to) return null;
    return { from, to };
  }

  private status(): Promise<EngineStatus> {
    return executeJson(this.options.host, "status");
  }

  private async publish(status: EngineStatus): Promise<void> {
    const doc = this.view.state.doc;
    const response = await executeJson<{ revision: number; diagnostics: StudioDiagnostic[] }>(this.options.host, "diagnostics");
    if (this.disposed || this.composing || this.hasPendingEdits() || doc !== this.view.state.doc) return;
    if (response.revision !== status.revision) throw new Error("Studio diagnostics belong to a different source revision.");
    this.diagnostics = response.diagnostics;
    this.engineCursor = status.cursor;
    this.unpublished = false;
    const marks = this.diagnostics.flatMap(diagnostic => this.diagnosticMark(diagnostic) ?? []);
    this.view.dispatch(setDiagnostics(this.view.state, marks));
    this.canUndo = status.canUndo;
    this.canRedo = status.canRedo;
    await this.options.onState({ name: status.name, revision: status.revision, dirty: status.dirty,
      source: this.source.source, diagnostics: this.diagnostics, canUndo: this.canUndo, canRedo: this.canRedo });
  }

  private diagnosticMark(diagnostic: StudioDiagnostic): Diagnostic | undefined {
    let from = this.source.editorAt(diagnostic.start, -1);
    let to = this.source.editorAt(diagnostic.end, 1);
    if (from === undefined || to === undefined) return undefined;
    if (from === to) {
      const line = this.view.state.doc.lineAt(from);
      if (to < line.to) to = this.view.moveByChar(EditorSelection.cursor(to), true).head;
      else if (from > line.from) from = this.view.moveByChar(EditorSelection.cursor(from), false).head;
    }
    return { from, to, severity: "error", message: diagnostic.message };
  }

  private requestSignature(): void {
    if (!this.options.onSignature) return;
    this.options.onSignature(null);
    const { state, hasFocus } = this.view;
    const selection = state.selection.main;
    if (!hasFocus || !selection.empty) return;
    void this.completionAt(state.doc, selection.head).then(result => {
      if (result && this.view.hasFocus && this.matches(state.doc, selection.head)) {
        this.options.onSignature?.(result.signature);
      }
    }).catch(error => this.options.onError(error));
  }

  private async complete(context: CompletionContext): Promise<CompletionResult | null> {
    const { doc } = context.state;
    const response = await this.completionAt(doc, context.pos);
    if (!response || context.aborted || !this.matches(doc, context.pos)) return null;
    const options = response.candidates.flatMap(candidate => {
      const from = this.source.editorAt(candidate.replacement.start);
      const to = this.source.editorAt(candidate.replacement.end);
      if (from === undefined || to === undefined) return [];
      return [{
        label: candidate.label,
        type: candidate.kind,
        apply: (view: EditorView, completion: CompletionResult["options"][number]) => {
          if (!this.matches(doc, context.pos)) return;
          const insert = normalizeEditorText(candidate.insertText);
          view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + insert.length },
            annotations: [pickedCompletion.of(completion), Transaction.userEvent.of("input.complete")],
            scrollIntoView: true });
        },
      }];
    });
    return options.length > 0 ? { from: context.pos, options, filter: false } : null;
  }

  private matches(doc: Text, position: number): boolean {
    const selection = this.view.state.selection.main;
    return !this.disposed && !this.composing && !this.liveLocked && this.locks === 0 && this.view.state.doc === doc
      && selection.empty && selection.head === position;
  }

  private completionAt(doc: Text, position: number): Promise<EngineCompletion | null> {
    if (!this.matches(doc, position) || this.revision === 0) return Promise.resolve(null);
    if (this.query?.doc === doc && this.query.position === position) return this.query.result;
    const result = this.readCompletion(doc, position);
    this.query = { doc, position, result };
    return result;
  }

  private async readCompletion(doc: Text, position: number): Promise<EngineCompletion | null> {
    await this.queue;
    if (!this.matches(doc, position) || this.hasPendingEdits()) return null;
    const byte = this.source.byteAt(position);
    if (byte === undefined) return null;
    const revision = this.revision;
    const result = await executeJson<EngineCompletion>(this.options.host, `complete ${byte}`);
    return result.revision === revision && result.offset === byte && this.matches(doc, position) ? result : null;
  }
}

function cursorPosition(doc: Text, cursor: EngineStatus["cursor"]): number {
  const line = doc.line(cursor.line);
  const bom = line.number === 1 && line.text.startsWith("\ufeff") ? 1 : 0;
  const prefix = Array.from(line.text.slice(bom)).slice(0, cursor.column - 1).join("");
  return line.from + bom + prefix.length;
}

function editable(enabled: boolean) {
  return [EditorState.readOnly.of(!enabled), EditorView.editable.of(enabled)];
}
