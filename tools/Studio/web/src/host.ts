export type CommandResult =
  | { kind: "empty" }
  | { kind: "text"; text: string }
  | { kind: "json"; value: unknown };

export interface StudioFile {
  readonly name: string;
  arrayBuffer(): Promise<ArrayBuffer>;
}

export type SaveFileResult = "downloaded" | "saved" | "cancelled";

/** Studio operations can also be backed by an asynchronous native host. */
export interface StudioHost {
  execute(command: string): Promise<CommandResult>;
  openFile(file: StudioFile): Promise<OpenedFile | null>;
  restoreSession(toml: string): Promise<void>;
  saveFile(name: string): Promise<SaveFileResult>;
  dispose(): Promise<void>;
}

export interface OpenedFile {
  name: string;
  kind: "source" | "session";
}

const abiErrors = {
  6: "invalid-session",
  7: "invalid-buffer",
  8: "invalid-utf8",
  9: "unknown-command",
  10: "command-error",
  11: "handle-limit",
} as const satisfies Record<number, string>;

const nativeErrorCodes = ["invalid-request", "unknown-command", "command-error", "file-error", "unsupported-file", "live-busy"] as const;

type HostErrorCode =
  | (typeof abiErrors)[keyof typeof abiErrors]
  | (typeof nativeErrorCodes)[number]
  | "closed"
  | "resource-limit"
  | "invalid-response"
  | "native-unavailable"
  | "wasm-load";

export class StudioHostError extends Error {
  readonly code: HostErrorCode;

  constructor(code: HostErrorCode, message: string) {
    super(message);
    this.name = "StudioHostError";
    this.code = code;
  }
}

export async function executeJson<T>(host: StudioHost, command: string): Promise<T> {
  const response = await host.execute(command);
  expectResponse(response.kind === "json", `JSON response for ${command}`);
  return response.value as T;
}

export async function executeText(host: StudioHost, command: string): Promise<string> {
  const response = await host.execute(command);
  expectResponse(response.kind === "text", `text response for ${command}`);
  return response.text;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const sourceExtension = ".scriptsaber";
const responseKind = { empty: 2, text: 3, json: 4, session: 5 } as const;

interface WasmExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  studio_alloc_v1(length: number): number;
  studio_free_v1(buffer: number): number;
  studio_buffer_ptr_v1(buffer: number): number;
  studio_buffer_len_v1(buffer: number): number;
  studio_buffer_kind_v1(buffer: number): number;
  studio_session_example_v1(name: number): number;
  studio_session_open_v1(session: number, name: number, source: number): number;
  studio_session_restore_v1(toml: number): number;
  studio_session_drop_v1(session: number): number;
  studio_execute_v1(session: number, command: number): number;
}

function expectResponse(condition: boolean, expected: string): asserts condition {
  if (!condition) throw new StudioHostError("invalid-response", `Expected ${expected}.`);
}

function hasSourceExtension(name: string): boolean {
  return name.toLowerCase().endsWith(sourceExtension);
}

/** ScriptSaber Studio's host implementation for browsers. */
export class WasmHost implements StudioHost {
  private readonly wasm: WasmExports;
  private session: number;
  private pending = Promise.resolve();

  private constructor(wasm: WasmExports, example: string) {
    this.wasm = wasm;
    const handle = this.withInput(encoder.encode(example), name => wasm.studio_session_example_v1(name));
    this.session = this.readSession(handle);
  }

  static async fromBytes(bytes: BufferSource, example = "etched-saber"): Promise<WasmHost> {
    const module = await WebAssembly.instantiate(bytes);
    return new WasmHost(module.instance.exports as WasmExports, example);
  }

  execute(command: string): Promise<CommandResult> {
    return this.enqueue(() => this.run(command, (kind, bytes) => {
      switch (kind) {
        case responseKind.empty: return { kind: "empty" };
        case responseKind.text: return { kind: "text", text: decoder.decode(bytes) };
        case responseKind.json: return { kind: "json", value: JSON.parse(decoder.decode(bytes)) };
        default: throw new StudioHostError("invalid-response", `Unexpected command response kind ${kind}.`);
      }
    }));
  }

  openFile(file: StudioFile): Promise<OpenedFile> {
    return this.enqueue(async () => {
      const session = this.activeSession();
      if (!hasSourceExtension(file.name)) {
        throw new StudioHostError("unsupported-file", "Select a .scriptsaber file.");
      }
      const bytes = new Uint8Array(await file.arrayBuffer());
      const handle = this.withInput(encoder.encode(file.name), name =>
        this.withInput(bytes, source => this.wasm.studio_session_open_v1(session, name, source)));
      this.readResponse(handle, kind => {
        expectResponse(kind === responseKind.empty, "an empty response after opening the file");
      });
      return { name: file.name, kind: "source" };
    });
  }

  restoreSession(toml: string): Promise<void> {
    return this.enqueue(() => {
      const previous = this.activeSession();
      const handle = this.withInput(encoder.encode(toml), snapshot => this.wasm.studio_session_restore_v1(snapshot));
      const next = this.readSession(handle);
      this.session = next;
      this.dropSession(previous);
    });
  }

  saveFile(name: string): Promise<"downloaded"> {
    return this.enqueue(() => {
      const blob = this.run("show", (kind, bytes) => {
        expectResponse(kind === responseKind.text, "current source");
        return new Blob([bytes], { type: "application/octet-stream" });
      });
      const link = document.createElement("a");
      const url = URL.createObjectURL(blob);
      link.href = url;
      link.download = hasSourceExtension(name) ? name : `${name}${sourceExtension}`;
      link.hidden = true;
      document.body.append(link);
      try {
        link.click();
      } finally {
        link.remove();
        setTimeout(() => URL.revokeObjectURL(url), 0);
      }
      return "downloaded";
    });
  }

  dispose(): Promise<void> {
    return this.enqueue(() => {
      if (this.session !== 0) {
        this.dropSession(this.session);
        this.session = 0;
      }
    });
  }

  private enqueue<T>(operation: () => T | Promise<T>): Promise<T> {
    // Keep commands and asynchronous file reads in the order the UI requests them.
    const result = this.pending.then(operation);
    this.pending = result.then(() => undefined, () => undefined);
    return result;
  }

  private activeSession(): number {
    if (this.session === 0) throw new StudioHostError("closed", "The Studio session is closed.");
    return this.session;
  }

  private dropSession(session: number): void {
    this.readResponse(this.wasm.studio_session_drop_v1(session), kind => {
      expectResponse(kind === responseKind.empty, "an empty response after closing the session");
    });
  }

  private readSession(handle: number): number {
    return this.readResponse(handle, (kind, bytes) => {
      expectResponse(kind === responseKind.session, "a session handle");
      const session = Number(decoder.decode(bytes));
      expectResponse(Number.isInteger(session) && session > 0 && session <= 0xffffffff, "a valid session handle");
      return session;
    });
  }

  private run<T>(command: string, read: (kind: number, bytes: Uint8Array<ArrayBuffer>) => T): T {
    const session = this.activeSession();
    const handle = this.withInput(encoder.encode(command), input => this.wasm.studio_execute_v1(session, input));
    return this.readResponse(handle, read);
  }

  private withInput<T>(bytes: Uint8Array, use: (handle: number) => T): T {
    if (bytes.byteLength > 0xffffffff) {
      throw new StudioHostError("resource-limit", "Studio input exceeds the WASM address space.");
    }
    const handle = this.wasm.studio_alloc_v1(bytes.byteLength) >>> 0;
    if (!handle) throw new StudioHostError("resource-limit", "Could not allocate a Studio input buffer.");
    try {
      this.view(handle).set(bytes);
      return use(handle);
    } finally {
      this.wasm.studio_free_v1(handle);
    }
  }

  private readResponse<T>(handle: number, read: (kind: number, bytes: Uint8Array<ArrayBuffer>) => T): T {
    handle >>>= 0;
    if (!handle) throw new StudioHostError("resource-limit", "Could not allocate a Studio response buffer.");
    try {
      const kind = this.wasm.studio_buffer_kind_v1(handle);
      const bytes = this.view(handle);
      const error = abiErrors[kind as keyof typeof abiErrors];
      if (error) throw new StudioHostError(error, decoder.decode(bytes));
      return read(kind, bytes);
    } finally {
      this.wasm.studio_free_v1(handle);
    }
  }

  private view(handle: number): Uint8Array<ArrayBuffer> {
    const address = this.wasm.studio_buffer_ptr_v1(handle) >>> 0;
    const length = this.wasm.studio_buffer_len_v1(handle) >>> 0;
    return new Uint8Array(this.wasm.memory.buffer, address, length);
  }
}

interface NativeRequest {
  id: number;
  method: string;
  params?: Record<string, string>;
}

type LiveReply =
  | { method: "liveReady" }
  | { method: "livePrepared"; token: number; ready: boolean }
  | { method: "liveApplied"; token: number; ok: boolean };

export interface LiveChange {
  documentChanged: boolean;
  cursorChanged: boolean;
  cameraMode?: "explicit" | "auto";
  example?: string | null;
}

interface LiveUpdates {
  prepare(token: number): boolean;
  apply(token: number, change: LiveChange): Promise<boolean>;
  release(token: number): void;
}

type NativeMessage = (event: MessageEvent<unknown>) => void;

interface WebViewChannel {
  postMessage(request: NativeRequest | LiveReply): void;
  postMessageWithAdditionalObjects?(request: NativeRequest, files: File[]): void;
  addEventListener(type: "message", receive: NativeMessage): void;
  removeEventListener(type: "message", receive: NativeMessage): void;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

/** Studio commands and file operations over the embedded WebView2 message channel. */
export class NativeHost implements StudioHost {
  private readonly channel: WebViewChannel;
  private pending = Promise.resolve();
  private nextId = 1;
  private receive: NativeMessage | null = null;
  private liveUpdates: LiveUpdates | null = null;
  private closed = false;

  constructor(channel: WebViewChannel) {
    this.channel = channel;
    channel.addEventListener("message", this.onMessage);
  }

  async execute(command: string): Promise<CommandResult> {
    const result = await this.request("execute", { command });
    expectResponse(isRecord(result), "a command result");
    if (result.kind === "empty") return { kind: "empty" };
    if (result.kind === "text" && typeof result.text === "string") return { kind: "text", text: result.text };
    expectResponse(result.kind === "json" && "value" in result, "an empty, text, or JSON command result");
    return { kind: "json", value: result.value };
  }

  async openFile(file?: StudioFile): Promise<OpenedFile | null> {
    if (file !== undefined && !(file instanceof File)) {
      throw new StudioHostError("unsupported-file", "Drop a local .scriptsaber or .toml file.");
    }
    const result = await this.request("openFile", undefined, file);
    if (result === null) return null;
    expectResponse(isRecord(result) && typeof result.name === "string"
      && (result.kind === "source" || result.kind === "session"), "the opened file's name and type");
    return { name: result.name, kind: result.kind };
  }

  async restoreSession(toml: string): Promise<void> {
    expectResponse(await this.request("restoreSession", { toml }) === null, "a session restore acknowledgement");
  }

  async saveFile(name: string): Promise<"saved" | "cancelled"> {
    const saved = await this.request("saveFile", { name });
    expectResponse(typeof saved === "boolean", "a save acknowledgement");
    return saved ? "saved" : "cancelled";
  }

  async dumpSession(name: string): Promise<boolean> {
    const saved = await this.request("dumpSession", { name });
    expectResponse(typeof saved === "boolean", "a session export acknowledgement");
    return saved;
  }

  setLiveUpdates(updates: LiveUpdates): void {
    this.liveUpdates = updates;
    this.channel.postMessage({ method: "liveReady" });
  }

  dispose(): Promise<void> {
    return this.enqueue(() => {
      if (this.closed) return;
      this.closed = true;
      this.channel.removeEventListener("message", this.onMessage);
    });
  }

  private readonly onMessage: NativeMessage = event => {
    const { data } = event;
    if (!isRecord(data) || typeof data.token !== "number" || !Number.isSafeInteger(data.token) || data.token <= 0) {
      this.receive?.(event);
      return;
    }
    const { token } = data;
    switch (data.event) {
      case "livePrepare": {
        const ready = this.liveUpdates?.prepare(token) ?? false;
        this.channel.postMessage({ method: "livePrepared", token, ready });
        break;
      }
      case "liveChanged": {
        const change: LiveChange = {
          documentChanged: data.documentChanged === true,
          cursorChanged: data.cursorChanged === true,
          cameraMode: data.cameraMode === "explicit" || data.cameraMode === "auto" ? data.cameraMode : undefined,
          example: typeof data.example === "string" || data.example === null ? data.example : undefined,
        };
        const reply = (ok: boolean) => this.channel.postMessage({ method: "liveApplied", token, ok });
        const applied = this.liveUpdates?.apply(token, change);
        if (applied) void applied.then(reply, () => reply(false));
        else reply(false);
        break;
      }
      case "liveRelease":
        this.liveUpdates?.release(token);
        break;
      default:
        this.receive?.(event);
    }
  };

  private enqueue<T>(operation: () => T | Promise<T>): Promise<T> {
    const result = this.pending.then(operation);
    this.pending = result.then(() => undefined, () => undefined);
    return result;
  }

  private request(method: string, params?: Record<string, string>, file?: File): Promise<unknown> {
    return this.enqueue(() => {
      if (this.closed) throw new StudioHostError("closed", "The Studio session is closed.");
      const id = this.nextId++;
      const request = params === undefined ? { id, method } : { id, method, params };
      return new Promise((resolve, reject) => {
        this.receive = ({ data }) => {
          if (!isRecord(data) || data.id !== id) return;
          this.receive = null;
          if (data.ok === true && "result" in data) {
            resolve(data.result);
          } else if (data.ok === false && isRecord(data.error)) {
            const error = data.error;
            const code = nativeErrorCodes.find(value => value === error.code);
            reject(new StudioHostError(code ?? "invalid-response",
              typeof error.message === "string" ? error.message : "Invalid Studio error response."));
          } else {
            reject(new StudioHostError("invalid-response", "Invalid Studio response."));
          }
        };
        try {
          if (file === undefined) {
            this.channel.postMessage(request);
          } else if (this.channel.postMessageWithAdditionalObjects) {
            this.channel.postMessageWithAdditionalObjects(request, [file]);
          } else {
            throw new StudioHostError("native-unavailable", "Open the local file with the Open button.");
          }
        } catch (error) {
          this.receive = null;
          reject(error);
        }
      });
    });
  }
}

export async function createStudioHost(example: string): Promise<StudioHost> {
  const page = window as Window & { chrome?: { webview?: WebViewChannel } };
  if (page.location.origin !== "https://scriptsaber.studio.invalid") return createWasmHost(example);
  const channel = page.chrome?.webview;
  if (!channel) throw new StudioHostError("native-unavailable", "Studio's native connection is unavailable.");
  return new NativeHost(channel);
}

export async function createWasmHost(example = "etched-saber"): Promise<StudioHost> {
  const url = new URL("../generated/studio_wasm.wasm", import.meta.url);
  const response = await fetch(url);
  if (!response.ok) throw new StudioHostError("wasm-load", `Studio WASM download failed (${response.status}).`);
  return WasmHost.fromBytes(await response.arrayBuffer(), example);
}
