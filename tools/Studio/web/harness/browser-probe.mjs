// Installed by Playwright before the production scripts run. No UI or engine
// calls originate here. A draw is sampled before Chromium discards its buffer.
export function installBrowserProbe() {
  const canvasContexts = new WeakMap();
  const observations = new WeakMap();
  const referenceFrames = new Map();
  const wasmInstances = [];
  const glPrototype = WebGL2RenderingContext.prototype;

  for (const method of ["instantiate", "instantiateStreaming"]) {
    const original = WebAssembly[method];
    WebAssembly[method] = async function (...args) {
      const result = await original.apply(this, args);
      const instance = result.instance ?? result;
      if (instance instanceof WebAssembly.Instance) wasmInstances.push(method);
      return result;
    };
  }

  const getContext = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (...args) {
    const gl = getContext.apply(this, args);
    if (gl instanceof WebGL2RenderingContext && !observations.has(gl)) {
      canvasContexts.set(this, gl);
      observations.set(gl, { links: [], errors: [], draws: 0, frame: null, scheduled: false });
    }
    return gl;
  };

  const linkProgram = glPrototype.linkProgram;
  glPrototype.linkProgram = function (program) {
    linkProgram.call(this, program);
    const observation = observations.get(this);
    if (!observation) return;
    const linked = this.getProgramParameter(program, this.LINK_STATUS) === true;
    observation.links.push({ linked, log: linked ? null : this.getProgramInfoLog(program) });
  };

  const getError = glPrototype.getError;
  glPrototype.getError = function () {
    const error = getError.call(this);
    if (error !== this.NO_ERROR) observations.get(this)?.errors.push(error);
    return error;
  };

  function sampleFrame(gl) {
    const width = gl.drawingBufferWidth;
    const height = gl.drawingBufferHeight;
    const clear = Array.from(gl.getParameter(gl.COLOR_CLEAR_VALUE), channel => Math.round(channel * 255));
    if (gl.getContextAttributes()?.alpha === false) clear[3] = 255;
    const pixels = new Uint8Array(width * height * 4);
    gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);

    let foregroundPixels = 0;
    let hash = 2166136261;
    for (let index = 0; index < pixels.length; index += 4) {
      const red = pixels[index];
      const green = pixels[index + 1];
      const blue = pixels[index + 2];
      const alpha = pixels[index + 3];
      const differsFromClear = Math.max(
        Math.abs(red - clear[0]), Math.abs(green - clear[1]),
        Math.abs(blue - clear[2]), Math.abs(alpha - clear[3]),
      ) > 2;
      if (differsFromClear && alpha > 2 && Math.max(red, green, blue) > 2) foregroundPixels += 1;
      hash = Math.imul(hash ^ (red | green << 8 | blue << 16 | alpha << 24), 16777619);
    }
    return {
      metrics: { width, height, clear, foregroundPixels, hash: (hash >>> 0).toString(16).padStart(8, "0") },
      pixels: new Uint32Array(pixels.buffer),
    };
  }

  function measureSilhouette(frame, start, end) {
    const { width, height } = frame.metrics;
    const pixels = new Uint8Array(frame.pixels.buffer);
    const rows = [];
    let redMinusBlue = 0;
    let count = 0;
    for (let y = 0; y < height; y++) {
      let left = end;
      let right = -1;
      for (let x = start; x < end; x++) {
        // readPixels starts at the bottom. Report positions from the top of the canvas.
        const index = ((height - 1 - y) * width + x) * 4;
        if (pixels[index + 3] <= 127) continue;
        left = Math.min(left, x);
        right = x;
        redMinusBlue += pixels[index] - pixels[index + 2];
        count++;
      }
      if (right >= left) rows.push({ y, left, right });
    }
    if (!count) return null;
    const top = rows[0].y;
    const bottom = rows.at(-1).y;
    function crossSection(fraction) {
      const y = Math.round(top + (bottom - top) * fraction);
      const row = rows.find(entry => entry.y === y);
      return row ? { y, centerX: (row.left + row.right) / 2, width: row.right - row.left + 1 } : null;
    }
    return {
      left: Math.min(...rows.map(row => row.left)), right: Math.max(...rows.map(row => row.right)),
      top, bottom, upper: crossSection(0.12), lower: crossSection(0.90),
      meanRedMinusBlue: redMinusBlue / count,
    };
  }

  function compareFrames(frame, reference, name) {
    if (!frame || !reference) return null;
    const sameSize = frame.metrics.width === reference.metrics.width && frame.metrics.height === reference.metrics.height;
    if (!sameSize) return { reference: name, sameSize, changedPixels: null };

    let changedPixels = 0;
    for (let index = 0; index < frame.pixels.length; index += 1) {
      if (frame.pixels[index] !== reference.pixels[index]) changedPixels += 1;
    }
    return { reference: name, sameSize, changedPixels };
  }

  for (const method of ["clear", "drawArrays", "drawElements"]) {
    const original = glPrototype[method];
    glPrototype[method] = function (...args) {
      original.apply(this, args);
      const observation = observations.get(this);
      if (!observation) return;
      if (method !== "clear") observation.draws += 1;
      if (observation.scheduled) return;
      observation.scheduled = true;
      queueMicrotask(() => {
        observation.scheduled = false;
        observation.frame = sampleFrame(this);
      });
    };
  }

  Object.defineProperty(globalThis, Symbol.for("ScriptSaber.WebHarness"), {
    value: {
      read(canvas, { saveAs, compareTo, measureSilhouettes } = {}) {
        const gl = canvasContexts.get(canvas);
        if (!gl) return { wasmInstances, gl: null };

        const { links, errors, draws, frame } = observations.get(gl);
        const version = gl.getParameter(gl.VERSION);
        const lost = gl.isContextLost();
        const error = gl.getError();
        const comparison = compareTo ? compareFrames(frame, referenceFrames.get(compareTo), compareTo) : null;
        if (saveAs && frame) referenceFrames.set(saveAs, frame);
        const width = frame?.metrics.width ?? 0;
        const middle = Math.floor(width / 2);
        const silhouettes = measureSilhouettes && frame ? [
          measureSilhouette(frame, 0, middle), measureSilhouette(frame, middle, width),
        ] : null;
        return {
          wasmInstances, silhouettes,
          gl: { version, lost, error, errors, links, draws, frame: frame?.metrics ?? null, comparison },
        };
      },
    },
  });
}

export async function readBrowserProbe(page, options) {
  return page.evaluate(options => globalThis[Symbol.for("ScriptSaber.WebHarness")]?.read(
    document.querySelector('[data-testid="preview-canvas"]'), options,
  ) ?? null, options);
}
