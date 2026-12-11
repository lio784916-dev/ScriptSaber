export const encode = new TextEncoder();
export const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
export const MAX_SOURCE_BYTES = 65_536;

// These layouts are defined by crates/ffi/include/scriptsaber.h. Offsets below are words.
const INPUT = 24;
const STEP = 56;
const ACTION = 12;
const UI_BATCH = 32;
export const UI_VERTEX = 48;
const PREVIEW_SCENE = 128;
const GRID_LINE = 32;
const MESH_VERTEX = 32;
const MATERIAL = 84;
const TRAIL_VERTEX = 20;

const OK = 0;
const SMALL = 1;
const INVALID_SOURCE = 2;
const NOT_FOUND = 6;
const HOST_WEB = 2;
const PANE_MAIN = 0;

function check(status, name, allowed = OK) {
  if (status !== OK && status !== allowed) throw new Error(`ScriptSaber ${name} (${status})`);
  return status;
}

export class Runtime {
  static async open(url) {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`Unable to load ScriptSaber WASM (HTTP ${response.status})`);
    const { instance } = response.headers.get("Content-Type")?.split(";")[0] === "application/wasm"
      ? await WebAssembly.instantiateStreaming(response)
      : await WebAssembly.instantiate(await response.arrayBuffer());
    return new Runtime(instance.exports);
  }

  constructor(exports) {
    this.exports = exports;
    this.memory = exports.memory;
    this.regions = new Map();
    const out = this.region("result", 96);
    check(exports.scriptsaber_create_v1(HOST_WEB, out), "create");
    this.handle = this.words(out, 1)[0];
  }

  call(name, ...args) {
    return this.exports[`scriptsaber_${name}_v1`](this.handle, ...args);
  }

  region(name, length) {
    if (!length) return 0;
    let region = this.regions.get(name);
    if (!region || region.length < length) {
      if (region) {
        check(this.exports.scriptsaber_free_v1(region.ptr, region.length), "free");
        this.regions.delete(name);
      }
      const capacity = Math.max(length, (region?.length ?? 0) * 2);
      const ptr = this.exports.scriptsaber_alloc_v1(capacity) >>> 0;
      if (!ptr) throw new Error("ScriptSaber WASM memory allocation failed");
      region = { ptr, length: capacity };
      this.regions.set(name, region);
    }
    return region.ptr;
  }

  bytes(ptr, length) {
    return new Uint8Array(this.memory.buffer, ptr, length);
  }

  words(ptr, length) {
    return new Uint32Array(this.memory.buffer, ptr, length);
  }

  floats(ptr, length) {
    return new Float32Array(this.memory.buffer, ptr, length);
  }

  // Recreate all views after any call that could grow WASM memory.
  send(name, bytes, ...before) {
    const ptr = this.region("inputBytes", bytes.length);
    this.bytes(ptr, bytes.length).set(bytes);
    return this.call(name, ...before, ptr, bytes.length);
  }

  viewport(width, height, dpi) {
    check(this.call("set_viewport", PANE_MAIN, width, height, dpi), "viewport");
  }

  studioCommand(command, source = "") {
    const name = encode.encode(command);
    const payload = encode.encode(source);
    const namePtr = this.region("studioCommand", name.length);
    const payloadPtr = this.region("studioSource", payload.length);
    const count = this.region("result", 4);
    this.bytes(namePtr, name.length).set(name);
    this.bytes(payloadPtr, payload.length).set(payload);
    const args = [namePtr, name.length, payloadPtr, payload.length];
    check(this.call("studio_command", ...args, 0, 0, count), "size Studio reply", SMALL);
    const length = this.words(count, 1)[0];
    const replyPtr = this.region("studioReply", length);
    check(this.call("studio_command", ...args, replyPtr, length, count), "read Studio reply");
    const reply = JSON.parse(utf8.decode(this.bytes(replyPtr, this.words(count, 1)[0])));
    if (!reply.ok) throw new Error(reply.error);
    return reply.result;
  }

  catalog(entries) {
    check(this.send("sync_catalog", encode.encode(JSON.stringify(entries))), "sync catalog");
  }

  register(id, bytes, adjusted = false) {
    const key = encode.encode(id);
    const ptr = this.region("sourceId", key.length);
    this.bytes(ptr, key.length).set(key);
    const operation = adjusted ? "register_adjusted_source" : "register_catalog_source";
    return check(this.send(operation, bytes, ptr, key.length), operation, INVALID_SOURCE);
  }

  select(id) {
    check(this.send("select_source", encode.encode(id)), "select source");
  }

  restore(bytes) {
    check(this.send("load_state", bytes), "load state");
  }

  input(kind, code = 0, x = 0, y = 0, value = 0, text = "") {
    const ptr = this.region("inputEvent", INPUT);
    this.words(ptr, 6).set([kind, code, 0, 0, 0, PANE_MAIN]);
    this.floats(ptr, 6).set([x, y, value], 2);
    check(this.send("push_input", encode.encode(text), ptr), "input");
  }

  step(seconds) {
    const out = this.region("result", STEP);
    check(this.call("step", seconds, out), "step");
    const [, ui, , , atlas, scene, pages, pending, focused, previewContent] = this.words(out, STEP / 4);
    return { ui, atlas, scene, pages, pending, previewContent, focused: Boolean(focused) };
  }

  action() {
    const out = this.region("result", ACTION);
    const status = this.call("poll_action", 0, 0, out);
    if (status === NOT_FOUND) return null;
    check(status, "poll action", SMALL);
    const [id, kind, size] = this.words(out, ACTION / 4);
    const ptr = this.region("action", size);
    if (status === SMALL) check(this.call("poll_action", ptr, size, out), "read action");
    return { id, kind, bytes: this.bytes(ptr, size).slice() };
  }

  complete(id, result, bytes = new Uint8Array()) {
    check(this.send("complete_io", bytes, id, result), "complete I/O", INVALID_SOURCE);
  }

  uiMesh() {
    const out = this.region("result", 12);
    check(this.call("ui_mesh", PANE_MAIN, 0, 0, 0, 0, 0, 0, out), "query UI mesh", SMALL);
    const [batchCount, vertexCount, indexCount] = this.words(out, 3);
    const batches = this.region("uiBatches", batchCount * UI_BATCH);
    const vertices = this.region("uiVertices", vertexCount * UI_VERTEX);
    const indices = this.region("uiIndices", indexCount * 4);
    check(this.call("ui_mesh", PANE_MAIN, batches, batchCount, vertices, vertexCount, indices, indexCount, out), "read UI mesh");
    const batchWords = this.words(batches, batchCount * UI_BATCH / 4);
    const batchFloats = this.floats(batches, batchWords.length);
    return {
      batches: Array.from({ length: batchCount }, (_, i) => {
        const first = i * UI_BATCH / 4;
        const [offset, count, page] = batchWords.subarray(first, first + 3);
        return { offset, count, page, clip: batchFloats.slice(first + 4, first + 8) };
      }),
      vertices: this.bytes(vertices, vertexCount * UI_VERTEX), indices: this.words(indices, indexCount),
    };
  }

  atlasPage(index, currentGeneration) {
    const out = this.region("result", 16);
    check(this.call("ui_atlas", index, 0, 0, out), "query SDF atlas", SMALL);
    const [generation, width, height, size] = this.words(out, 4);
    if (generation === currentGeneration) return null;
    const ptr = this.region("atlasPage", size);
    check(this.call("ui_atlas", index, ptr, size, out), "read SDF atlas");
    return { generation, width, height, bytes: this.bytes(ptr, size) };
  }

  scene() {
    const out = this.region("result", PREVIEW_SCENE);
    check(this.call("preview_scene", out), "preview scene");
    const f = this.floats(out, PREVIEW_SCENE / 4);
    const u = this.words(out, f.length);
    return {
      clip: f.slice(0, 4), eyeM: f.slice(4, 7), targetM: f.slice(7, 10), up: f.slice(10, 13),
      fov: f[13], nearM: f[14], farM: f[15],
      meshes: u[25], visible: Boolean(u[26]), speed: f[27], studio: Boolean(u[28]), trails: u[29],
      gridCount: u[30], hand: u[31],
    };
  }

  grid(count) {
    if (!count) return [];
    const out = this.region("previewGrid", count * GRID_LINE);
    check(this.call("preview_grid", out, count), "preview grid");
    const values = this.floats(out, count * GRID_LINE / 4);
    const words = this.words(out, values.length);
    return Array.from({ length: count }, (_, index) => {
      const offset = index * GRID_LINE / 4;
      return { start: values.subarray(offset, offset + 3), end: values.subarray(offset + 3, offset + 6),
        color: words[offset + 6] };
    });
  }

  geometry(name, index, stride) {
    const out = this.region("result", 16);
    check(this.call(name, index, 0, 0, 0, 0, out), "query " + name, SMALL);
    const [vertexCount, indexCount, mode, color] = this.words(out, 4);
    const emission = this.floats(out, 4)[3];
    const vertices = this.region("previewVertices", vertexCount * stride);
    const indices = this.region("previewIndices", indexCount * 4);
    check(this.call(name, index, vertices, vertexCount, indices, indexCount, out), "read " + name);
    return {
      vertices: this.bytes(vertices, vertexCount * stride), indices: this.words(indices, indexCount),
      color, blend: mode, emission,
    };
  }

  mesh(index) {
    return this.geometry("preview_mesh", index, MESH_VERTEX);
  }

  trail(index) {
    return this.geometry("preview_trail", index, TRAIL_VERTEX);
  }

  material(index) {
    const out = this.region("result", MATERIAL);
    check(this.call("preview_material", index, out), "preview material");
    const f = this.floats(out, MATERIAL / 4);
    const u = this.words(out, f.length);
    return {
      color: u[1], emission: f[2], optics: f.slice(3, 6), bloom: f[6], unlit: u[7],
      stripes: [u[8] === 1 ? u[10] : 0, u[9]], stripeA: u[11], stripeB: u[12],
      noise: [u[8] === 2 ? f[13] : 0, f[15], f[16]], noiseSeed: u[14],
      normals: [u[17] ? f[18] : 0, f[20]], normalSeed: u[19],
    };
  }

  dispose() {
    check(this.call("destroy"), "destroy");
    for (const { ptr, length } of this.regions.values()) {
      check(this.exports.scriptsaber_free_v1(ptr, length), "free");
    }
    this.regions.clear();
  }
}
