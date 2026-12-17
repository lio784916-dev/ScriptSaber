import {
  ParticleCamera, ParticleCounts, ParticleVertex, CONTENT_PREVIEW, HAND_LEFT, HAND_RIGHT,
  ActionInfo, AtlasInfo, InputEvent, MaterialInfo, MeshInfo, MeshVertex, PreviewGridLine,
  PreviewRigidTransform, PreviewScene, PreviewTrailInfo, PreviewTrailVertex, StepInfo, UiDrawBatch, UiMeshInfo, UiVertex,
  BUFFER_TOO_SMALL as SMALL, HOST_WEB, INVALID_SOURCE, NOT_FOUND, OK, PANE_MAIN,
  TEXTURE_NOISE, TEXTURE_STRIPES,
} from "./abi.generated.js";

export const encode = new TextEncoder();
export const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const WORD = Uint32Array.BYTES_PER_ELEMENT;
const word = offset => offset / WORD;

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
    const out = this.region("result", WORD);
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
    const count = this.region("result", WORD);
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

  catalog(entries, adjustedParents) {
    check(this.send("sync_catalog", encode.encode(JSON.stringify(entries))), "sync catalog");
    check(this.send("sync_adjusted", encode.encode(JSON.stringify(adjustedParents))), "sync adjusted sources");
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
    const ptr = this.region("inputEvent", InputEvent.size);
    const u = this.words(ptr, word(InputEvent.size));
    const f = this.floats(ptr, u.length);
    u[word(InputEvent.kind)] = kind;
    u[word(InputEvent.code)] = code;
    f[word(InputEvent.x)] = x;
    f[word(InputEvent.y)] = y;
    f[word(InputEvent.value)] = value;
    u[word(InputEvent.pane)] = PANE_MAIN;
    check(this.send("push_input", encode.encode(text), ptr), "input");
  }

  step(seconds) {
    const out = this.region("result", StepInfo.size);
    check(this.call("step", seconds, out), "step");
    const u = this.words(out, StepInfo.size / WORD);
    return {
      ui: u[word(StepInfo.mesh_generations) + PANE_MAIN],
      atlas: u[word(StepInfo.atlas_generation)], scene: u[word(StepInfo.scene_generation)],
      pages: u[word(StepInfo.atlas_pages)], pending: u[word(StepInfo.pending_actions)],
      focused: Boolean(u[word(StepInfo.text_focused)]),
    };
  }

  action() {
    const out = this.region("result", ActionInfo.size);
    const status = this.call("poll_action", 0, 0, out);
    if (status === NOT_FOUND) return null;
    check(status, "poll action", SMALL);
    const u = this.words(out, ActionInfo.size / WORD);
    const id = u[word(ActionInfo.id)], kind = u[word(ActionInfo.kind)], size = u[word(ActionInfo.byte_count)];
    const ptr = this.region("action", size);
    if (status === SMALL) check(this.call("poll_action", ptr, size, out), "read action");
    return { id, kind, bytes: this.bytes(ptr, size).slice() };
  }

  complete(id, result, bytes = new Uint8Array()) {
    check(this.send("complete_io", bytes, id, result), "complete I/O", INVALID_SOURCE);
  }

  uiMesh() {
    const out = this.region("result", UiMeshInfo.size);
    check(this.call("ui_mesh", PANE_MAIN, 0, 0, 0, 0, 0, 0, out), "query UI mesh", SMALL);
    const u = this.words(out, word(UiMeshInfo.size));
    const batchCount = u[word(UiMeshInfo.batch_count)], vertexCount = u[word(UiMeshInfo.vertex_count)];
    const indexCount = u[word(UiMeshInfo.index_count)];
    const batches = this.region("uiBatches", batchCount * UiDrawBatch.size);
    const vertices = this.region("uiVertices", vertexCount * UiVertex.size);
    const indices = this.region("uiIndices", indexCount * WORD);
    check(this.call("ui_mesh", PANE_MAIN, batches, batchCount, vertices, vertexCount, indices, indexCount, out), "read UI mesh");
    const batchWords = this.words(batches, batchCount * UiDrawBatch.size / WORD);
    const batchFloats = this.floats(batches, batchWords.length);
    return {
      batches: Array.from({ length: batchCount }, (_, i) => {
        const first = i * UiDrawBatch.size / WORD;
        const offset = batchWords[first + word(UiDrawBatch.index_offset)];
        const count = batchWords[first + word(UiDrawBatch.index_count)];
        const page = batchWords[first + word(UiDrawBatch.atlas_page)];
        const clip = first + word(UiDrawBatch.clip_rect);
        return { offset, count, page, clip: batchFloats.slice(clip, clip + 4) };
      }),
      vertices: this.bytes(vertices, vertexCount * UiVertex.size), indices: this.words(indices, indexCount),
    };
  }

  atlasPage(index, currentGeneration) {
    const out = this.region("result", AtlasInfo.size);
    check(this.call("ui_atlas", index, 0, 0, out), "query SDF atlas", SMALL);
    const u = this.words(out, word(AtlasInfo.size));
    const generation = u[word(AtlasInfo.generation)], width = u[word(AtlasInfo.width)];
    const height = u[word(AtlasInfo.height)], size = u[word(AtlasInfo.byte_count)];
    if (generation === currentGeneration) return null;
    const ptr = this.region("atlasPage", size);
    check(this.call("ui_atlas", index, ptr, size, out), "read SDF atlas");
    return { generation, width, height, bytes: this.bytes(ptr, size) };
  }

  scene() {
    const out = this.region("result", PreviewScene.size);
    check(this.call("preview_scene", out), "preview scene");
    const f = this.floats(out, PreviewScene.size / WORD);
    const u = this.words(out, f.length);
    const vector = (offset, length) => f.slice(word(offset), word(offset) + length);
    return {
      clip: vector(PreviewScene.clip_rect, 4), eyeM: vector(PreviewScene.eye_m, 3),
      targetM: vector(PreviewScene.target_m, 3), up: vector(PreviewScene.up, 3),
      fov: f[word(PreviewScene.fov_y_radians)], nearM: f[word(PreviewScene.near_m)], farM: f[word(PreviewScene.far_m)],
      meshes: u[word(PreviewScene.mesh_count)], visible: Boolean(u[word(PreviewScene.visible)]),
      trails: u[word(PreviewScene.trail_count)], gridCount: u[word(PreviewScene.grid_count)],
    };
  }

  grid(count) {
    if (!count) return [];
    const out = this.region("previewGrid", count * PreviewGridLine.size);
    const written = this.region("result", WORD);
    check(this.call("preview_grid_lines", out, count, written), "preview grid");
    if (this.words(written, 1)[0] !== count) throw new Error("Preview grid changed after reading the scene");
    const values = this.floats(out, count * PreviewGridLine.size / WORD);
    const words = this.words(out, values.length);
    return Array.from({ length: count }, (_, index) => {
      const offset = index * PreviewGridLine.size / WORD;
      const start = offset + word(PreviewGridLine.start_m), end = offset + word(PreviewGridLine.end_m);
      return { start: values.subarray(start, start + 3), end: values.subarray(end, end + 3),
        color: words[offset + word(PreviewGridLine.color)] };
    });
  }

  geometry(name, index, stride, layout) {
    const out = this.region("result", layout.size);
    check(this.call(name, index, 0, 0, 0, 0, out), "query " + name, SMALL);
    const u = this.words(out, word(layout.size));
    const vertexCount = u[word(layout.vertex_count)], indexCount = u[word(layout.index_count)];
    const info = layout === MeshInfo
      ? { color: u[word(MeshInfo.color)] }
      : { blend: u[word(PreviewTrailInfo.blend)], emission: this.floats(out, u.length)[word(PreviewTrailInfo.emission)] };
    const vertices = this.region("previewVertices", vertexCount * stride);
    const indices = this.region("previewIndices", indexCount * WORD);
    check(this.call(name, index, vertices, vertexCount, indices, indexCount, out), "read " + name);
    info.vertices = this.bytes(vertices, vertexCount * stride);
    info.indices = this.words(indices, indexCount);
    return info;
  }

  mesh(index) {
    return this.geometry("preview_mesh", index, MeshVertex.size, MeshInfo);
  }

  particles(camera) {
    const capacity = 256;
    const view = this.region("particleCamera", ParticleCamera.size);
    const counts = this.region("particleCounts", ParticleCounts.size);
    const vertices = this.region("particleVertices", 8 * capacity * ParticleVertex.size);
    const indices = this.region("particleIndices", 12 * capacity * WORD);
    for (const key of ["position", "right", "up", "forward"]) {
      this.floats(view + ParticleCamera[key], 3).set(camera[key]);
    }
    let total = 0, additive = 0;
    for (const hand of [HAND_LEFT, HAND_RIGHT]) {
      check(this.call("particle_geometry", CONTENT_PREVIEW, hand, 0, view, 0, 0,
        vertices + total * 4 * ParticleVertex.size, capacity * 4,
        indices + total * 6 * WORD, capacity * 6, counts), "preview particles");
      const add = this.words(counts + ParticleCounts.additive, 1)[0];
      const alpha = this.words(counts + ParticleCounts.alpha, 1)[0];
      const ids = this.words(indices, (total + add + alpha) * 6);
      for (let i = total * 6; i < ids.length; i++) ids[i] += total * 4;
      if (total > additive && add + alpha) {
        // Keep the left alpha run while moving right additive indices ahead of it.
        const left = this.leftAlpha ??= new Uint32Array(capacity * 6);
        left.set(ids.subarray(additive * 6, total * 6));
        let right = (total + add) * 6;
        ids.copyWithin(additive * 6, total * 6, right);
        const points = this.floats(vertices, word((total + add + alpha) * 4 * ParticleVertex.size));
        const distanceSq = id => {
          const start = word(id * ParticleVertex.size + ParticleVertex.position);
          let sum = 0;
          for (let i = start; i < start + 3; i++) {
            const d = (points[i] + points[i + word(2 * ParticleVertex.size)]) / 2 - camera.position[i - start];
            sum += d * d;
          }
          return sum;
        };
        for (let next = 0, dest = (additive + add) * 6; next < (total - additive) * 6; dest += 6) {
          if (right < ids.length && distanceSq(ids[right]) > distanceSq(left[next])) {
            ids.copyWithin(dest, right, right + 6);
            right += 6;
          } else {
            for (let j = 0; j < 6; j++) ids[dest + j] = left[next++];
          }
        }
      }
      additive += add;
      total += add + alpha;
    }
    return { vertices: this.bytes(vertices, total * 4 * ParticleVertex.size),
      indices: this.words(indices, total * 6), additive: additive * 6 };
  }

  trail(index) {
    return this.geometry("preview_trail_vertices", index, PreviewTrailVertex.size, PreviewTrailInfo);
  }

  material(index) {
    const matrix = PreviewRigidTransform;
    const address = this.region("result", matrix.size);
    check(this.call("preview_mesh_inverse", index, address), "inverse placement");
    const values = this.floats(address, word(matrix.size));
    const inverse = new Float32Array(16);
    [matrix.row_x, matrix.row_y, matrix.row_z].forEach((offset, row) => {
      for (let col = 0; col < 4; col++) inverse[col * 4 + row] = values[word(offset) + col];
    });
    inverse[15] = 1;
    const out = this.region("result", MaterialInfo.size);
    check(this.call("preview_material", index, out), "preview material");
    const f = this.floats(out, MaterialInfo.size / WORD);
    const u = this.words(out, f.length);
    const texture = u[word(MaterialInfo.texture)];
    const colors = word(MaterialInfo.stripe_colors), range = word(MaterialInfo.noise_range);
    return {
      inverse, emission: f[word(MaterialInfo.emission)],
      optics: Float32Array.of(f[word(MaterialInfo.metallic)], f[word(MaterialInfo.roughness)], f[word(MaterialInfo.fresnel)]),
      bloom: f[word(MaterialInfo.bloom)], unlit: u[word(MaterialInfo.unlit)],
      stripes: [texture === TEXTURE_STRIPES ? u[word(MaterialInfo.stripe_repeat)] : 0, u[word(MaterialInfo.stripe_axis)]],
      stripeA: u[colors], stripeB: u[colors + 1],
      noise: [texture === TEXTURE_NOISE ? f[word(MaterialInfo.noise_scale)] : 0, f[range], f[range + 1]],
      noiseSeed: u[word(MaterialInfo.noise_seed)],
      normals: [u[word(MaterialInfo.normal_map)] ? f[word(MaterialInfo.normal_scale)] : 0, f[word(MaterialInfo.normal_height)]],
      normalSeed: u[word(MaterialInfo.normal_seed)],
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
