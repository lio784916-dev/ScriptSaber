import { encode, utf8 } from "./abi.js";
import {
  ACTION_CHOOSE_FOLDER, ACTION_READ_SOURCE, ACTION_SAVE_STATE, ACTION_READ_CLIPBOARD,
  ACTION_WRITE_CLIPBOARD, ACTION_SAVE_SOURCE, ACTION_SAVE_ADJUSTED, ACTION_CAPTURE_PREVIEW,
  IO_CANCELED, IO_FAILED, IO_SUCCESS, MAX_CATALOG_ENTRIES, MAX_IO_BYTES, MAX_SOURCE_BYTES,
} from "./abi.generated.js";

const EMPTY = new Uint8Array();
const SETTINGS = "";
const SOURCE_NAME = /^[^/\\\p{Cc}]+\.scriptsaber$/iu;
const MAX_FILENAME_UNITS = 255;
const PARENT_ID = /^[0-9a-f]{64}$/u;
const ADJUSTED_NAME = /^adjusted\/([0-9a-f]{64})\.scriptsaber$/u;

function transaction(db, mode, operation) {
  return new Promise((resolve, reject) => {
    const tx = db.transaction("files", mode);
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? new Error("Browser storage transaction aborted"));
    const fail = error => {
      tx.abort();
      reject(error);
    };
    try {
      operation(tx.objectStore("files"), fail);
    } catch (error) {
      fail(error);
    }
  });
}

function catalogEntries(ids) {
  const entries = Array.from(ids, id => ({ id, name: id }));
  if (entries.length > MAX_CATALOG_ENTRIES) throw new Error("The browser catalog exceeds 4096 scripts");
  if (encode.encode(JSON.stringify(entries)).length > MAX_IO_BYTES) throw new Error("The browser catalog exceeds 2 MiB");
  return entries;
}

function importName(name, existing) {
  if (!existing.has(name)) return name;
  const dot = name.lastIndexOf(".");
  for (let n = 1; ; n++) {
    const suffix = ` (${n})${name.slice(dot)}`;
    let end = Math.min(dot, MAX_FILENAME_UNITS - suffix.length);
    if (name.codePointAt(end - 1) > 0xffff) end--;
    const candidate = name.slice(0, end) + suffix;
    if (!existing.has(candidate)) return candidate;
  }
}

function openDatabase() {
  return new Promise((resolve, reject) => {
    const scope = new URL("../", import.meta.url).pathname;
    const request = indexedDB.open(`ScriptSaber ${scope}`, 1);
    request.onupgradeneeded = () => request.result.createObjectStore("files");
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error("Browser storage is busy in another ScriptSaber tab"));
  });
}

function readAll(db) {
  const files = new Map();
  const adjusted = new Map();
  let settings;
  return transaction(db, "readonly", store => {
    const cursor = store.openCursor();
    cursor.onsuccess = () => {
      const row = cursor.result;
      if (!row) return;
      const parent = ADJUSTED_NAME.exec(row.key)?.[1];
      if (parent) adjusted.set(parent, row.value);
      else if (row.key === SETTINGS) settings = row.value;
      else if (SOURCE_NAME.test(row.key)) files.set(row.key, row.value);
      row.continue();
    };
  }).then(() => ({ files, adjusted, settings }));
}

function download(name, bytes) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
  // Give the browser time to consume the object URL after dispatching the click.
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

export class BrowserIo {
  constructor(runtime, fileInput, report, capturePreview) {
    this.runtime = runtime;
    this.fileInput = fileInput;
    this.report = report;
    this.capturePreview = capturePreview;
    this.files = new Map();
    this.busy = false;
  }

  async restore() {
    const db = await openDatabase();
    let settings;
    try {
      settings = await this.sync(db);
      if (settings) this.runtime.restore(settings);
    } catch (error) {
      db.close();
      throw error;
    }
    this.db = db;
    if (!settings) return null;
    try {
      const parsed = JSON.parse(utf8.decode(settings));
      return parsed.language === "ja" || parsed.language === "en" ? parsed.language : null;
    } catch {
      return null;
    }
  }

  async sync(db = this.db) {
    const { files, adjusted, settings } = await readAll(db);
    this.runtime.catalog(catalogEntries(files.keys()), [...adjusted.keys()]);
    for (const [id, bytes] of files) this.runtime.register(id, bytes);
    for (const [parent, bytes] of adjusted) this.runtime.register(parent, bytes, true);
    this.files = files;
    return settings;
  }

  // The in-memory catalog may be stale. Read the committed keys, write and check
  // the resulting catalog in one transaction so another tab cannot interleave.
  async write(operation) {
    if (!this.db) throw new Error("Browser storage is unavailable");
    await transaction(this.db, "readwrite", (store, fail) => {
      const keys = store.getAllKeys();
      keys.onsuccess = () => {
        try {
          const existing = new Set(keys.result.filter(key => SOURCE_NAME.test(key)));
          operation(store, existing);
          catalogEntries(existing);
        } catch (error) {
          fail(error);
        }
      };
    });
  }

  async saveSource({ id, source, intent }) {
    if (typeof id !== "string" || !SOURCE_NAME.test(id) || id.length > MAX_FILENAME_UNITS
        || typeof source !== "string" || (intent !== "create" && intent !== "update"))
      throw new Error("Invalid source save request");
    const data = encode.encode(source);
    if (data.length > MAX_SOURCE_BYTES) throw new Error("Source exceeds 64 KiB");
    await this.write((store, existing) => {
      if (intent === "create") {
        if (existing.has(id)) throw new Error("That file already exists. Choose another filename and try again.");
        existing.add(id);
        store.add(data, id);
      } else {
        if (!existing.has(id)) throw new Error("The original file is missing. Save under another filename.");
        store.put(data, id);
      }
    });
    this.files.set(id, data);
    download(id, data);
  }

  async import(files) {
    const sources = [];
    const warnings = [];
    for (const file of files) {
      if (!SOURCE_NAME.test(file.name) || file.name.length > MAX_FILENAME_UNITS || file.size > MAX_SOURCE_BYTES) {
        warnings.push(`Choose a .scriptsaber file up to 64 KiB (${file.name})`);
        continue;
      }
      if (sources.length >= MAX_CATALOG_ENTRIES) {
        warnings.push("The browser catalog already contains 4096 scripts");
        break;
      }
      sources.push([file.name, new Uint8Array(await file.arrayBuffer())]);
    }
    if (!sources.length && warnings.length) throw new Error(warnings[0]);
    if (!sources.length) return;
    let first;
    await this.write((store, existing) => {
      for (const [name, bytes] of sources) {
        if (existing.size >= MAX_CATALOG_ENTRIES) {
          warnings.push("The browser catalog already contains 4096 scripts");
          break;
        }
        const id = importName(name, existing);
        existing.add(id);
        first ??= id;
        store.add(bytes, id);
      }
    });
    if (first) {
      await this.sync();
      this.runtime.select(first);
    }
    if (!first && warnings.length) throw new Error(warnings[0]);
    if (warnings.length) this.report(warnings[0]);
  }

  chooseFiles() {
    const input = this.fileInput;
    return new Promise((resolve, reject) => {
      const done = files => {
        input.removeEventListener("change", change);
        input.removeEventListener("cancel", cancel);
        input.value = "";
        resolve(files);
      };
      const change = () => done([...input.files]);
      const cancel = () => done([]);
      input.addEventListener("change", change, { once: true });
      input.addEventListener("cancel", cancel, { once: true });
      try {
        if (input.showPicker) input.showPicker();
        else input.click();
      } catch (error) {
        input.removeEventListener("change", change);
        input.removeEventListener("cancel", cancel);
        reject(error);
      }
    });
  }

  async perform({ kind, bytes }, clipboard) {
    switch (kind) {
      case ACTION_CHOOSE_FOLDER: {
        const files = await this.chooseFiles();
        if (!files.length) return null;
        await this.import(files);
        return EMPTY;
      }
      case ACTION_READ_SOURCE: {
        const id = utf8.decode(bytes);
        const source = this.files.get(id);
        if (!source) throw new Error(`File not found in this browser (${id})`);
        return source;
      }
      case ACTION_SAVE_STATE:
        await this.write(store => store.put(bytes, SETTINGS));
        return EMPTY;
      case ACTION_READ_CLIPBOARD: {
        const text = clipboard?.type === "paste"
          ? clipboard.clipboardData.getData("text/plain")
          : await navigator.clipboard.readText();
        if (!text) return null;
        const data = encode.encode(text);
        if (data.length > MAX_IO_BYTES) throw new Error("Clipboard text exceeds 2 MiB");
        return data;
      }
      case ACTION_WRITE_CLIPBOARD: {
        const text = utf8.decode(bytes);
        if (clipboard?.type === "copy" || clipboard?.type === "cut") {
          clipboard.clipboardData.setData("text/plain", text);
        } else {
          await navigator.clipboard.writeText(text);
        }
        return EMPTY;
      }
      case ACTION_SAVE_SOURCE: {
        await this.saveSource(JSON.parse(utf8.decode(bytes)));
        return EMPTY;
      }
      case ACTION_SAVE_ADJUSTED: {
        const { parentContentId, source } = JSON.parse(utf8.decode(bytes));
        if (typeof parentContentId !== "string" || !PARENT_ID.test(parentContentId) || typeof source !== "string") {
          throw new Error("Invalid adjusted source");
        }
        const id = `adjusted/${parentContentId}.scriptsaber`;
        await this.write(store => source ? store.put(encode.encode(source), id) : store.delete(id));
        return EMPTY;
      }
      case ACTION_CAPTURE_PREVIEW: {
        if (typeof ClipboardItem === "undefined" || !navigator.clipboard?.write) {
          throw new Error("This browser does not support PNG clipboard writes");
        }
        const { rect, size } = JSON.parse(utf8.decode(bytes));
        const { blob, width, height } = this.capturePreview(rect, size);
        try {
          // Start the clipboard write before asynchronous PNG encoding finishes.
          await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
        } catch (error) {
          throw new Error(`Unable to copy the preview PNG (${error.message || String(error)})`);
        }
        return encode.encode(JSON.stringify({ width, height }));
      }
      default:
        throw new Error(`Unsupported ScriptSaber action (${kind})`);
    }
  }

  // Start the first pending action synchronously so file and clipboard calls retain user activation.
  async drain(clipboard, update) {
    if (this.busy) return;
    this.busy = true;
    try {
      for (let action; (action = this.runtime.action()); clipboard = undefined) {
        let data;
        try {
          data = await this.perform(action, clipboard);
        } catch (error) {
          this.runtime.complete(action.id, IO_FAILED, encode.encode(error.message || String(error)));
          update();
          continue;
        }
        this.runtime.complete(action.id, data === null ? IO_CANCELED : IO_SUCCESS, data ?? EMPTY);
        update();
      }
    } finally {
      this.busy = false;
    }
  }
}
