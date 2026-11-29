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
      observations.set(gl, {
        links: [], errors: [], draws: 0, frames: 0, frame: null, scheduled: false,
        uploads: { vertex: 0, index: 0 }, models: [], modelLocation: null,
      });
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

  for (const method of ["bufferData", "bufferSubData"]) {
    const original = glPrototype[method];
    glPrototype[method] = function (target, ...args) {
      original.call(this, target, ...args);
      const uploads = observations.get(this)?.uploads;
      if (uploads && target === this.ARRAY_BUFFER) uploads.vertex += 1;
      if (uploads && target === this.ELEMENT_ARRAY_BUFFER) uploads.index += 1;
    };
  }

  const getUniformLocation = glPrototype.getUniformLocation;
  glPrototype.getUniformLocation = function (program, name) {
    const location = getUniformLocation.call(this, program, name);
    const observation = observations.get(this);
    if (observation && name === "uModelToView") observation.modelLocation = location;
    return location;
  };

  const uniformMatrix4fv = glPrototype.uniformMatrix4fv;
  glPrototype.uniformMatrix4fv = function (location, transpose, values, ...args) {
    uniformMatrix4fv.call(this, location, transpose, values, ...args);
    const observation = observations.get(this);
    if (observation && location !== null && location === observation.modelLocation) {
      observation.models.push(Array.from(values));
    }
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

  function compareFrames(frame, reference, name, regions, measureBladeColor) {
    if (!frame || !reference) return null;
    const sameSize = frame.metrics.width === reference.metrics.width && frame.metrics.height === reference.metrics.height;
    if (!sameSize) return { reference: name, sameSize, changedPixels: null };

    let changedPixels = 0;
    for (let index = 0; index < frame.pixels.length; index += 1) {
      if (frame.pixels[index] !== reference.pixels[index]) changedPixels += 1;
    }
    const result = { reference: name, sameSize, changedPixels };
    if (regions) {
      result.regions = Object.fromEntries(Object.entries(regions).map(([key, rect]) =>
        [key, compareRegion(frame, reference, rect, measureBladeColor)]));
    }
    return result;
  }

  function compareRegion(frame, reference, [x0, y0, x1, y1], measureBladeColor) {
    const { width, height } = frame.metrics;
    const current = new Uint8Array(frame.pixels.buffer);
    const saved = new Uint8Array(reference.pixels.buffer);
    const beginningX = Math.max(0, Math.floor(x0));
    const endingX = Math.min(width, Math.ceil(x1));
    const beginningY = Math.max(0, Math.floor(y0));
    const endingY = Math.min(height, Math.ceil(y1));
    let foreground = 0;
    let referenceForeground = 0;
    let foregroundOverlap = 0;
    let blackForeground = 0;
    let referenceBlackForeground = 0;
    let changedPixels = 0;
    let significantPixels = 0;
    let maxChannelDelta = 0;
    let darkerBands = 0;
    let wasDarker = false;
    const channelDelta = [0, 0, 0];
    let darkBlueToBrightCyan = 0;

    for (let y = beginningY; y < endingY; y += 1) {
      let rowLumaDelta = 0;
      let rowOverlap = 0;
      for (let x = beginningX; x < endingX; x += 1) {
        const pixel = (height - 1 - y) * width + x;
        const index = pixel * 4;
        if (frame.pixels[pixel] !== reference.pixels[pixel]) changedPixels += 1;
        const isForeground = current[index + 3] > 127;
        const wasForeground = saved[index + 3] > 127;
        foreground += Number(isForeground);
        referenceForeground += Number(wasForeground);
        if (isForeground && (current[index] | current[index + 1] | current[index + 2]) === 0) blackForeground += 1;
        if (wasForeground && (saved[index] | saved[index + 1] | saved[index + 2]) === 0) referenceBlackForeground += 1;
        if (!isForeground || !wasForeground) continue;
        foregroundOverlap += 1;
        rowOverlap += 1;
        const red = current[index] - saved[index];
        const green = current[index + 1] - saved[index + 1];
        const blue = current[index + 2] - saved[index + 2];
        channelDelta[0] += red;
        channelDelta[1] += green;
        channelDelta[2] += blue;
        const lumaDelta = luma(red, green, blue);
        rowLumaDelta += lumaDelta;
        const delta = Math.max(Math.abs(red), Math.abs(green), Math.abs(blue));
        maxChannelDelta = Math.max(maxChannelDelta, delta);
        significantPixels += Number(delta >= 3);
        if (measureBladeColor && lumaDelta >= 40 &&
            isDarkBlue(saved[index], saved[index + 1], saved[index + 2]) &&
            isBrightCyan(current[index], current[index + 1], current[index + 2])) {
          darkBlueToBrightCyan += 1;
        }
      }
      const darker = rowOverlap > 0 && rowLumaDelta / rowOverlap <= -6;
      if (darker && !wasDarker) darkerBands += 1;
      wasDarker = darker;
    }
    return {
      foreground, referenceForeground, foregroundOverlap, blackForeground, referenceBlackForeground,
      changedPixels, significantPixels, maxChannelDelta, channelDelta, darkerBands,
      ...(measureBladeColor ? { darkBlueToBrightCyan } : {}),
    };
  }

  function luma(red, green, blue) {
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
  }

  function isDarkBlue(red, green, blue) {
    return luma(red, green, blue) <= 100 && blue - red >= 20 && blue - green >= 12;
  }

  function isBrightCyan(red, green, blue) {
    return green >= 125 && blue >= 140 && green - red >= 40 && blue - red >= 50 &&
      green - blue <= 18 && blue - green <= 45;
  }

  for (const method of ["clear", "drawArrays", "drawElements"]) {
    const original = glPrototype[method];
    glPrototype[method] = function (...args) {
      original.apply(this, args);
      const observation = observations.get(this);
      if (!observation) return;
      if (method === "clear") observation.models = [];
      else observation.draws += 1;
      if (observation.scheduled) return;
      observation.scheduled = true;
      queueMicrotask(() => {
        observation.scheduled = false;
        observation.frame = sampleFrame(this);
        observation.frames += 1;
      });
    };
  }

  Object.defineProperty(globalThis, Symbol.for("ScriptSaber.WebHarness"), {
    value: {
      read(canvas, { saveAs, compareTo, measureSilhouettes, measureProjection, regions, measureBladeColor } = {}) {
        const gl = canvasContexts.get(canvas);
        if (!gl) return { wasmInstances, gl: null };

        const { links, errors, draws, frames, frame, uploads, models } = observations.get(gl);
        const version = gl.getParameter(gl.VERSION);
        const lost = gl.isContextLost();
        const error = gl.getError();
        const comparison = compareTo ?
          compareFrames(frame, referenceFrames.get(compareTo), compareTo, regions, measureBladeColor) : null;
        if (saveAs && frame) referenceFrames.set(saveAs, frame);
        const width = frame?.metrics.width ?? 0;
        const middle = Math.floor(width / 2);
        const silhouettes = measureSilhouettes && frame ? [
          measureSilhouette(frame, 0, middle), measureSilhouette(frame, middle, width),
        ] : null;
        const program = measureProjection && gl.getParameter(gl.CURRENT_PROGRAM);
        function uniform(name) {
          const location = getUniformLocation.call(gl, program, name);
          const value = location && gl.getUniform(program, location);
          return ArrayBuffer.isView(value) ? Array.from(value) : value;
        }
        const projection = program ? {
          scale: uniform("uFrameScale"), fit: uniform("uFit"), zoom: uniform("uZoom"), models,
        } : null;
        return {
          wasmInstances, silhouettes,
          gl: { version, lost, error, errors, links, draws, frames, frame: frame?.metrics ?? null,
            comparison, uploads, projection },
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
