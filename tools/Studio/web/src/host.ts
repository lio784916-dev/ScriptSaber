export type CommandResult =
  | { kind: "empty" }
  | { kind: "text"; text: string }
  | { kind: "json"; value: unknown };

export interface StudioFile {
  readonly name: string;
  arrayBuffer(): Promise<ArrayBuffer>;
}

/** Studio operations can also be backed by an asynchronous native host. */
export interface StudioHost {
  execute(command: string): Promise<CommandResult>;
  openFile(file: StudioFile): Promise<void>;
  restoreSession(toml: string): Promise<void>;
  saveFile(name: string): Promise<void>;
  dispose(): Promise<void>;
}

const abiErrors = {
  6: "invalid-session",
  7: "invalid-buffer",
  8: "invalid-utf8",
  9: "unknown-command",
  10: "command-error",
  11: "handle-limit",
} as const satisfies Record<number, string>;

type HostErrorCode =
  | (typeof abiErrors)[keyof typeof abiErrors]
  | "closed"
  | "resource-limit"
  | "invalid-response"
  | "unsupported-file"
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

  openFile(file: StudioFile): Promise<void> {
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

  saveFile(name: string): Promise<void> {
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

export async function createWasmHost(example = "etched-saber"): Promise<StudioHost> {
  const url = new URL("../generated/studio_wasm.wasm", import.meta.url);
  const response = await fetch(url);
  if (!response.ok) throw new StudioHostError("wasm-load", `Studio WASM download failed (${response.status}).`);
  return WasmHost.fromBytes(await response.arrayBuffer(), example);
}
