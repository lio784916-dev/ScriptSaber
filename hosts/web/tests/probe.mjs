// The probe is injected by Playwright. The production page exposes no test API.
export function installProbe(abi) {
  const { ActionInfo, InputEvent, MeshInfo, PreviewScene, OK, BUFFER_TOO_SMALL } = abi;
  const probe = window.scriptSaberTest = { escapes: 0, calls: {}, draws: {}, text: [], bufferSizes: [] };
  function instrument(result) {
    const exports = result.instance.exports;
    const wrapped = Object.fromEntries(Object.entries(exports).map(([name, original]) => {
      if (typeof original !== "function") return [name, original];
      const key = name.replace(/^scriptsaber_/, "").replace(/_v1$/, "");
      return [name, (...args) => {
        const parameters = abi.FUNCTIONS[name];
        if (args.length !== parameters.length) {
          throw new Error(`${name}(${parameters.join(", ")}) received ${args.length} arguments`);
        }
        const status = original(...args);
        const word = ptr => new Uint32Array(exports.memory.buffer, ptr, 1)[0];
        if (key === "create" && status === OK) probe.handle = word(args[1]);
        if (key === "push_input") {
          const kind = word(args[1] + InputEvent.kind);
          if (kind === abi.INPUT_KEY && word(args[1] + InputEvent.code) === abi.KEY_ESCAPE) probe.escapes++;
          if (kind === abi.INPUT_TEXT || kind === abi.INPUT_PREEDIT) {
            probe.text.push({ preedit: kind === abi.INPUT_PREEDIT, size: args[3] });
          }
        }
        if (key === "ui_atlas" && status === OK) probe.bufferSizes.push(args[3]);
        if (key === "poll_action" && status === OK && word(args[3] + ActionInfo.kind) === abi.ACTION_CAPTURE_PREVIEW) {
          const id = word(args[3] + ActionInfo.id), size = word(args[3] + ActionInfo.byte_count);
          const json = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, args[1], size));
          probe.previewCapture = { id, rect: JSON.parse(json).rect };
        }
        if (key === "complete_io" && args[1] === probe.previewCapture?.id) {
          const [, , result, ptr, length] = args;
          const text = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, ptr, length));
          probe.previewCapture.completion = { result, size: result === abi.IO_SUCCESS ? JSON.parse(text) : null };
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
  if (sessionStorage.getItem("forceRgba8")) {
    sessionStorage.removeItem("forceRgba8");
    const extension = gl.getExtension;
    gl.getExtension = function (name) {
      return name === "EXT_color_buffer_float" ? null : extension.call(this, name);
    };
    const storage = gl.texStorage2D;
    gl.texStorage2D = function (target, levels, format, width, height) {
      if (this.canvas instanceof HTMLCanvasElement && format === this.RGBA8) probe.rgba8 = true;
      return storage.call(this, target, levels, format, width, height);
    };
  }
  const draw = gl.drawElements;
  gl.drawElements = function (...args) {
    if (this.canvas instanceof HTMLCanvasElement && args[0] === this.LINES) {
      const depth = this.isEnabled(this.DEPTH_TEST) || this.getParameter(this.DEPTH_WRITEMASK);
      const key = depth ? "invalid" : "grid";
      probe.draws[key] = (probe.draws[key] ?? 0) + 1;
    } else if (this.canvas instanceof HTMLCanvasElement && this.isEnabled(this.DEPTH_TEST)) {
      const cull = this.isEnabled(this.CULL_FACE);
      const depth = this.getParameter(this.DEPTH_WRITEMASK);
      const blend = this.isEnabled(this.BLEND);
      const dst = this.getParameter(this.BLEND_DST_RGB);
      const color = this.getParameter(this.DRAW_BUFFER0) === this.COLOR_ATTACHMENT0;
      const bloom = this.getParameter(this.DRAW_BUFFER1) === this.COLOR_ATTACHMENT1;
      const trail = !cull && !depth && blend && this.getParameter(this.BLEND_SRC_RGB) === this.ONE
        && this.getParameter(this.BLEND_EQUATION_RGB) === this.FUNC_ADD;
      const key = cull && depth && !blend ? "surface"
        : trail && color && bloom && dst === this.ONE ? "additive"
        : trail && color && bloom && dst === this.ONE_MINUS_SRC_ALPHA ? "particles"
        : trail && color && !bloom && dst === this.ONE_MINUS_SRC_ALPHA ? "alpha"
        : trail && !color && bloom && dst === this.ONE ? "bloomOnly"
        : "invalid";
      probe.draws[key] = (probe.draws[key] ?? 0) + 1;
      if (key === "surface" && probe.hideSurface) return;
    }
    return draw.apply(this, args);
  };

  probe.previewColor = function (index) {
    const e = probe.exports;
    const info = e.scriptsaber_alloc_v1(MeshInfo.size);
    try {
      const status = e.scriptsaber_preview_mesh_v1(probe.handle, index, 0, 0, 0, 0, info);
      if (status !== BUFFER_TOO_SMALL) throw new Error(`Preview mesh probe returned ${status}`);
      return new Uint32Array(e.memory.buffer, info + MeshInfo.color, 1)[0];
    } finally {
      e.scriptsaber_free_v1(info, MeshInfo.size);
    }
  };

  probe.read = function () {
    const e = probe.exports;
    const alloc = e.scriptsaber_alloc_v1;
    const free = e.scriptsaber_free_v1;
    const u32 = (ptr, length) => new Uint32Array(e.memory.buffer, ptr, length);
    const f32 = (ptr, length) => new Float32Array(e.memory.buffer, ptr, length);
    const out = alloc(4);
    const scene = alloc(PreviewScene.size);
    const readJson = name => {
      const fetch = e[`scriptsaber_${name}_v1`];
      const status = fetch(probe.handle, 0, 0, out);
      if (status !== BUFFER_TOO_SMALL) throw new Error(`${name} probe returned ${status}`);
      const count = u32(out, 1)[0];
      const ptr = alloc(count);
      try {
        if (fetch(probe.handle, ptr, count, out) !== OK) throw new Error(`${name} probe read failed`);
        return JSON.parse(new TextDecoder().decode(new Uint8Array(e.memory.buffer, ptr, count)));
      } finally {
        free(ptr, count);
      }
    };
    try {
      if (e.scriptsaber_preview_scene_v1(probe.handle, scene) !== OK) throw new Error("Scene probe failed");
      return {
        viewer: readJson("viewer_state"),
        catalog: readJson("catalog_list"),
        clip: [...f32(scene + PreviewScene.clip_rect, 4)],
        framing: {
          eyeM: [...f32(scene + PreviewScene.eye_m, 3)],
          targetM: [...f32(scene + PreviewScene.target_m, 3)],
          up: [...f32(scene + PreviewScene.up, 3)],
          fov: f32(scene + PreviewScene.fov_y_radians, 1)[0],
          modelScale: f32(scene + PreviewScene.model_scale, 1)[0],
        },
        scene: { meshes: u32(scene + PreviewScene.mesh_count, 1)[0],
          visible: Boolean(u32(scene + PreviewScene.visible, 1)[0]) },
        gridCount: u32(scene + PreviewScene.grid_count, 1)[0],
        hand: u32(scene + PreviewScene.hand, 1)[0],
        speed: f32(scene + PreviewScene.speed_mps, 1)[0],
        calls: { ...probe.calls },
        draws: { ...probe.draws },
        bufferSizes: [...probe.bufferSizes],
        text: [...probe.text],
      };
    } finally {
      free(out, 4);
      free(scene, PreviewScene.size);
    }
  };
}

export async function measureScreenshot(page, png, clip, baseline, background) {
  return page.evaluate(async ({ png, clip, baseline, background }) => {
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
    const bare = background ? await read(background) : null;
    const ratio = image.width / innerWidth;
    const [left, top, right, bottom] = clip.map(point => Math.round(point * ratio));
    const count = { changed: 0, brighter: 0, halo: 0, fixed: 0 };
    for (let y = top; y < bottom; y++) {
      for (let x = left; x < right; x++) {
        const px = (y * image.width + x) * 4;
        const [r, g, b] = image.data.subarray(px, px + 3);
        if (Math.abs(r - 128) <= 1 && Math.abs(g - 64) <= 1 && Math.abs(b - 32) <= 1) count.fixed++;
        if (basis) {
          const difference = Math.max(...[r, g, b].map((v, i) => Math.abs(v - basis.data[px + i])));
          if (difference >= 3) count.changed++;
          if (r + g + b >= basis.data[px] + basis.data[px + 1] + basis.data[px + 2] + 12) {
            count.brighter++;
            if (bare && [0, 1, 2].every(i => basis.data[px + i] === bare.data[px + i])) count.halo++;
          }
        }
      }
    }
    return count;
  }, {
    png: png.toString("base64"), clip,
    baseline: baseline?.toString("base64"),
    background: background?.toString("base64"),
  });
}

export async function measureSphereSrgb(page, desktop, web) {
  return page.evaluate(async encoded => {
    const pixels = await Promise.all(encoded.map(async png => {
      const image = new Image();
      image.src = `data:image/png;base64,${png}`;
      await image.decode();
      if (image.width !== 512 || image.height !== 512) throw new Error("Expected a 512×512 sphere capture");
      const ctx = new OffscreenCanvas(512, 512).getContext("2d");
      ctx.drawImage(image, 0, 0);
      return ctx.getImageData(0, 0, 512, 512).data;
    }));
    const sums = [[0, 0, 0], [0, 0, 0]];
    let count = 0;
    // Measure a disk well inside the silhouette and exclude saturated highlights in either host.
    for (let y = 128; y < 384; y++) {
      for (let x = 128; x < 384; x++) {
        if ((x + 0.5 - 256) ** 2 + (y + 0.5 - 256) ** 2 >= 128 ** 2) continue;
        const index = (y * 512 + x) * 4;
        const colors = pixels.map(data => data.subarray(index, index + 3));
        if (colors.some(color => color.includes(255))) continue;
        colors.forEach((color, host) => color.forEach((value, channel) => sums[host][channel] += value));
        count++;
      }
    }
    const [desktopMean, webMean] = sums.map(rgb => rgb.map(value => value / (count * 255)));
    const delta = desktopMean.map((value, channel) => Math.abs(value - webMean[channel]));
    return { count, desktopMean, webMean, delta };
  }, [desktop, web].map(png => png.toString("base64")));
}

export async function checkStartupEscape(page, url, check) {
  let release;
  const pending = new Promise(resolve => { release = resolve; });
  await page.route("**/scriptsaber.wasm", async route => {
    await pending;
    await route.continue();
  }, { times: 1 });
  try {
    await page.goto(url, { waitUntil: "domcontentloaded" });
    await page.locator('[data-action="fullscreen"]').click();
    const active = () => page.locator(".studio-frame.is-fullscreen").count();
    const entered = await active();
    await page.keyboard.press("Escape");
    const remaining = await active();
    check("fullscreen-escape-before-wasm", { entered, remaining }, entered === 1 && remaining === 0);
  } finally {
    release();
  }
}
