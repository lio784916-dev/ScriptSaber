// The probe is injected by Playwright. The production page exposes no test API.
export function installProbe() {
  const probe = window.scriptSaberTest = { calls: {}, draws: {}, text: [], bufferSizes: [] };
  function instrument(result) {
    const exports = result.instance.exports;
    const wrapped = Object.fromEntries(Object.entries(exports).map(([name, original]) => {
      if (typeof original !== "function") return [name, original];
      const key = name.replace(/^scriptsaber_/, "").replace(/_v1$/, "");
      return [name, (...args) => {
        const status = original(...args);
        const word = ptr => new Uint32Array(exports.memory.buffer, ptr, 1)[0];
        if (key === "create" && status === 0) probe.handle = word(args[1]);
        if (key === "push_input") {
          const kind = word(args[1]);
          if (kind === 5 || kind === 6) probe.text.push({ kind, size: args[3] });
        }
        if (key === "ui_atlas" && status === 0) probe.bufferSizes.push(args[3]);
        if (key === "poll_action" && status === 0 && word(args[3] + 4) === 8) {
          const [id, , size] = new Uint32Array(exports.memory.buffer, args[3], 3);
          const json = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, args[1], size));
          probe.previewCapture = { id, rect: JSON.parse(json).rect };
        }
        if (key === "complete_io" && args[1] === probe.previewCapture?.id) {
          const [, , result, ptr, length] = args;
          const text = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, ptr, length));
          probe.previewCapture.completion = { result, size: result === 0 ? JSON.parse(text) : null };
        }
        probe.calls[key] = (probe.calls[key] ?? 0) + 1;
        return status;
      }];
    }));
    probe.exports = exports;
    return { module: result.module, instance: { exports: wrapped } };
  }
  for (const key of ["instantiate", "instantiateStreaming"]) {
    const original = WebAssembly[key];
    WebAssembly[key] = async (...args) => instrument(await original(...args));
  }

  const gl = WebGL2RenderingContext.prototype;
  const draw = gl.drawElements;
  gl.drawElements = function (...args) {
    if (this.canvas instanceof HTMLCanvasElement && this.isEnabled(this.DEPTH_TEST)) {
      const cull = this.isEnabled(this.CULL_FACE);
      const depth = this.getParameter(this.DEPTH_WRITEMASK);
      const blend = this.isEnabled(this.BLEND);
      const dst = this.getParameter(this.BLEND_DST_RGB);
      const key = cull && depth && !blend ? "surface"
        : !cull && !depth && blend && dst === this.ONE ? "additive"
        : !cull && !depth && blend && dst === this.ONE_MINUS_SRC_ALPHA ? "alpha"
        : "invalid";
      probe.draws[key] = (probe.draws[key] ?? 0) + 1;
    }
    return draw.apply(this, args);
  };

  probe.previewColor = function (index) {
    const e = probe.exports;
    const info = e.scriptsaber_alloc_v1(16);
    try {
      const status = e.scriptsaber_preview_mesh_v1(probe.handle, index, 0, 0, 0, 0, info);
      if (status !== 1) throw new Error(`Preview mesh probe returned ${status}`);
      return new Uint32Array(e.memory.buffer, info, 4)[3];
    } finally {
      e.scriptsaber_free_v1(info, 16);
    }
  };

  probe.read = function () {
    const e = probe.exports;
    const alloc = e.scriptsaber_alloc_v1;
    const free = e.scriptsaber_free_v1;
    const u32 = (ptr, length) => new Uint32Array(e.memory.buffer, ptr, length);
    const f32 = (ptr, length) => new Float32Array(e.memory.buffer, ptr, length);
    const out = alloc(4);
    const scene = alloc(88);
    const readJson = name => {
      const fetch = e[`scriptsaber_${name}_v1`];
      const status = fetch(probe.handle, 0, 0, out);
      if (status !== 1) throw new Error(`${name} probe returned ${status}`);
      const count = u32(out, 1)[0];
      const ptr = alloc(count);
      try {
        if (fetch(probe.handle, ptr, count, out) !== 0) throw new Error(`${name} probe read failed`);
        return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer, ptr, count)));
      } finally {
        free(ptr, count);
      }
    };
    try {
      if (e.scriptsaber_preview_scene_v1(probe.handle, scene) !== 0) throw new Error("Scene probe failed");
      return {
        viewer: readJson("viewer_state"),
        catalog: readJson("catalog_list"),
        clip: [...f32(scene, 4)],
        framing: [...f32(scene + 16, 13)],
        scene: [...u32(scene + 68, 5)],
        speed: f32(scene + 76, 1)[0],
        calls: { ...probe.calls },
        draws: { ...probe.draws },
        bufferSizes: [...probe.bufferSizes],
        text: [...probe.text],
      };
    } finally {
      free(out, 4);
      free(scene, 88);
    }
  };
}

export async function measureScreenshot(page, png, clip, baseline) {
  return page.evaluate(async ({ png, clip, baseline }) => {
    const read = async encoded => {
      const image = new Image();
      image.src = `data:image/png;base64,${encoded}`;
      await image.decode();
      const canvas = new OffscreenCanvas(image.width, image.height);
      const ctx = canvas.getContext("2d");
      ctx.drawImage(image, 0, 0);
      return ctx.getImageData(0, 0, image.width, image.height);
    };
    const image = await read(png);
    const basis = baseline ? await read(baseline) : null;
    const ratio = image.width / innerWidth;
    const [left, top, right, bottom] = clip.map(point => Math.round(point * ratio));
    const count = { painted: 0, changed: 0, brighter: 0, halo: 0, fixed: 0, warm: 0, green: 0, blue: 0, white: 0, shades: 0 };
    const colors = new Set();
    for (let y = top; y < bottom; y++) {
      for (let x = left; x < right; x++) {
        const px = (y * image.width + x) * 4;
        const [r, g, b] = image.data.subarray(px, px + 3);
        if (Math.max(r, g, b) > 48) {
          count.painted++;
          colors.add(r * 65_536 + g * 256 + b);
        }
        if (Math.abs(r - 128) <= 1 && Math.abs(g - 64) <= 1 && Math.abs(b - 32) <= 1) count.fixed++;
        if (r > g + 25 && g > b + 10) count.warm++;
        if (g > Math.max(r, b) + 12) count.green++;
        if (b > Math.max(r, g) + 12) count.blue++;
        if (Math.min(r, g, b) > 200) count.white++;
        if (basis) {
          const difference = Math.max(...[r, g, b].map((v, i) => Math.abs(v - basis.data[px + i])));
          if (difference >= 3) count.changed++;
          if (r + g + b >= basis.data[px] + basis.data[px + 1] + basis.data[px + 2] + 12) {
            count.brighter++;
            // Halo: brightened pixels that were bare preview background (`THEME.palette.preview_bg`).
            if (basis.data[px] === 0x3a && basis.data[px + 1] === 0x3f && basis.data[px + 2] === 0x46) count.halo++;
          }
        }
      }
    }
    count.shades = colors.size;
    return count;
  }, {
    png: png.toString("base64"), clip,
    baseline: baseline?.toString("base64"),
  });
}
