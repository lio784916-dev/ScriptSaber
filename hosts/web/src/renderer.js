import { BLEND_ALPHA, ParticleVertex, MeshVertex, NO_ATLAS_PAGE, PreviewTrailVertex, UiVertex } from "./abi.generated.js";
import * as shader from "./shaders.js";


function program(gl, vertex, fragment) {
  const compiled = [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]].map(([type, source]) => {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
    return shader;
  });
  const handle = gl.createProgram();
  for (const shader of compiled) gl.attachShader(handle, shader);
  gl.linkProgram(handle);
  for (const shader of compiled) gl.deleteShader(shader);
  if (!gl.getProgramParameter(handle, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(handle));
  const uniforms = {};
  for (let i = 0; i < gl.getProgramParameter(handle, gl.ACTIVE_UNIFORMS); i++) {
    const { name } = gl.getActiveUniform(handle, i);
    uniforms[name] = gl.getUniformLocation(handle, name);
  }
  return { use: () => (gl.useProgram(handle), uniforms) };
}

function createGeometry(gl, stride, attributes) {
  const vao = gl.createVertexArray();
  const vertex = gl.createBuffer();
  const index = gl.createBuffer();
  gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, vertex);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, index);
  attributes.forEach(([size, type, offset], i) => {
    gl.enableVertexAttribArray(i);
    if (type === gl.UNSIGNED_INT) gl.vertexAttribIPointer(i, size, type, stride, offset);
    else gl.vertexAttribPointer(i, size, type, type === gl.UNSIGNED_BYTE, stride, offset);
  });
  return {
    count: 0,
    upload(data) {
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, vertex);
      gl.bufferData(gl.ARRAY_BUFFER, data.vertices, gl.DYNAMIC_DRAW);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, data.indices, gl.DYNAMIC_DRAW);
      this.count = data.indices.length;
    },
    draw(offset = 0, count = this.count, mode = gl.TRIANGLES) {
      gl.bindVertexArray(vao);
      gl.drawElements(mode, count, gl.UNSIGNED_INT, offset * 4);
    },
    dispose() {
      gl.deleteBuffer(index);
      gl.deleteBuffer(vertex);
      gl.deleteVertexArray(vao);
    },
  };
}

function texture(gl, filter) {
  const handle = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, handle);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return handle;
}

function viewportPixels(clip, width, height, scaleX, scaleY) {
  const [left, top, right, bottom] = clip;
  const x = Math.min(width, Math.max(0, Math.round(left * scaleX)));
  const y = Math.min(height, Math.max(0, Math.round(top * scaleY)));
  const x1 = Math.min(width, Math.max(x, Math.round(right * scaleX)));
  const y1 = Math.min(height, Math.max(y, Math.round(bottom * scaleY)));
  return [x, height - y1, x1 - x, y1 - y];
}

const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const normalize = v => {
  const length = Math.hypot(...v);
  return length > 0 ? Array.from(v, value => value / length) : [0, 0, 0];
};

function cameraBasis(scene) {
  const back = normalize(scene.eyeM.map((value, axis) => value - scene.targetM[axis]));
  const right = normalize(cross(scene.up, back));
  const up = cross(back, right);
  return { right, up, back };
}

function matrices(scene, aspect) {
  const { right, up, back } = cameraBasis(scene);
  const focal = 1 / Math.tan(scene.fov / 2);
  const a = (scene.farM + scene.nearM) / (scene.nearM - scene.farM);
  const b = (2 * scene.farM * scene.nearM) / (scene.nearM - scene.farM);
  const z = -dot(back, scene.eyeM);
  const axes = [0, 1, 2];
  return {
    normal: axes.flatMap(i => [right[i], up[i], back[i]]),
    projection: [...axes.flatMap(i => [right[i] * focal / aspect, up[i] * focal, a * back[i], -back[i]]),
      -dot(right, scene.eyeM) * focal / aspect, -dot(up, scene.eyeM) * focal, a * z + b, -z],
  };
}

function linearRgb(color) {
  return [0, 8, 16].map(shift => {
    const srgb = ((color >>> shift) & 255) / 255;
    return srgb <= 0.04045 ? srgb / 12.92 : ((srgb + 0.055) / 1.055) ** 2.4;
  });
}

class PreviewTarget {
  constructor(gl, width, height, float) {
    this.gl = gl;
    this.width = width;
    this.height = height;
    this.blurWidth = Math.ceil(width / 2);
    this.blurHeight = Math.ceil(height / 2);
    this.format = float ? gl.RGBA16F : gl.RGBA8;
    const sceneFormat = float ? this.format : gl.SRGB8_ALPHA8;
    this.textures = [];
    this.framebuffers = [];
    this.renderbuffers = [];

    this.background = texture(gl, gl.NEAREST);
    this.textures.push(this.background);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGB8, width, height);
    this.scene = this.framebuffer();
    this.color = this.attachTexture(gl.COLOR_ATTACHMENT0, width, height, gl.NEAREST, sceneFormat);
    this.bloom = this.attachTexture(gl.COLOR_ATTACHMENT1, width, height, gl.LINEAR);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    this.valid = this.complete();
    this.draw = this.scene;

    if (this.valid) {
      const colorSamples = gl.getInternalformatParameter(gl.RENDERBUFFER, sceneFormat, gl.SAMPLES);
      const bloomSamples = gl.getInternalformatParameter(gl.RENDERBUFFER, this.format, gl.SAMPLES);
      const depthSamples = gl.getInternalformatParameter(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, gl.SAMPLES);
      const samples = colorSamples.find(n => n > 1 && n <= 4 && depthSamples.includes(n) && bloomSamples.includes(n));
      if (samples) {
        this.draw = this.framebuffer();
        this.attachBuffer(gl.COLOR_ATTACHMENT0, sceneFormat, samples);
        this.attachBuffer(gl.COLOR_ATTACHMENT1, this.format, samples);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      }
      this.attachBuffer(gl.DEPTH_ATTACHMENT, gl.DEPTH_COMPONENT24, samples);
      this.valid = this.complete();
    }

    if (this.valid) {
      this.blur = [0, 1].map(() => {
        const framebuffer = this.framebuffer();
        const texture = this.attachTexture(gl.COLOR_ATTACHMENT0, this.blurWidth, this.blurHeight, gl.LINEAR);
        this.valid &&= this.complete();
        return { framebuffer, texture };
      });
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  framebuffer() {
    const gl = this.gl;
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    this.framebuffers.push(fb);
    return fb;
  }

  attachTexture(attachment, width, height, filter, format = this.format) {
    const gl = this.gl;
    const handle = texture(gl, filter);
    gl.texStorage2D(gl.TEXTURE_2D, 1, format, width, height);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, attachment, gl.TEXTURE_2D, handle, 0);
    this.textures.push(handle);
    return handle;
  }

  attachBuffer(attachment, format, samples) {
    const gl = this.gl;
    const buffer = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER, buffer);
    if (samples) gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, format, this.width, this.height);
    else gl.renderbufferStorage(gl.RENDERBUFFER, format, this.width, this.height);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, attachment, gl.RENDERBUFFER, buffer);
    this.renderbuffers.push(buffer);
  }

  complete() {
    const gl = this.gl;
    return gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
  }

  resolve() {
    const gl = this.gl;
    if (this.draw === this.scene) return;
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.draw);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.scene);
    const rect = [0, 0, this.width, this.height];
    gl.readBuffer(gl.COLOR_ATTACHMENT0);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.NONE]);
    gl.blitFramebuffer(...rect, ...rect, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    gl.readBuffer(gl.COLOR_ATTACHMENT1);
    gl.drawBuffers([gl.NONE, gl.COLOR_ATTACHMENT1]);
    gl.blitFramebuffer(...rect, ...rect, gl.COLOR_BUFFER_BIT, gl.NEAREST);
  }

  dispose() {
    const gl = this.gl;
    for (const handle of this.framebuffers) gl.deleteFramebuffer(handle);
    for (const handle of this.textures) gl.deleteTexture(handle);
    for (const handle of this.renderbuffers) gl.deleteRenderbuffer(handle);
  }
}

export class Renderer {
  constructor(canvas) {
    const gl = canvas.getContext("webgl2", { alpha: false, depth: false, antialias: true });
    if (!gl) throw new Error("ScriptSaber needs WebGL2");
    this.gl = gl;
    this.floatColor = Boolean(gl.getExtension("EXT_color_buffer_float"));
    this.ui = program(gl, shader.uiVertex, shader.uiFragment);
    this.surfaces = Array.from({ length: 6 }, (_, features) =>
      program(gl, shader.surfaceVertex, shader.surfaceFragment(features)));
    this.trail = program(gl, shader.trailVertex, shader.trailFragment);
    this.particle = program(gl, shader.particleVertex, shader.particleFragment);
    this.particles = createGeometry(gl, ParticleVertex.size, [
      [3, gl.FLOAT, ParticleVertex.position], [2, gl.FLOAT, ParticleVertex.uv],
      [3, gl.FLOAT, ParticleVertex.rgb], [1, gl.FLOAT, ParticleVertex.intensity],
      [1, gl.FLOAT, ParticleVertex.bloom], [1, gl.UNSIGNED_INT, ParticleVertex.shape],
    ]);
    this.blur = program(gl, shader.fullscreenVertex, shader.blurFragment);
    this.composite = program(gl, shader.fullscreenVertex, shader.compositeFragment);
    this.uiGeometry = createGeometry(gl, UiVertex.size, [
      [2, gl.FLOAT, UiVertex.pos], [2, gl.FLOAT, UiVertex.uv],
      [4, gl.UNSIGNED_BYTE, UiVertex.color], [1, gl.UNSIGNED_INT, UiVertex.kind],
      [2, gl.FLOAT, UiVertex.sdf_params], [4, gl.UNSIGNED_BYTE, UiVertex.border_color],
      [2, gl.FLOAT, UiVertex.corner_radius],
    ]);
    this.surfaceAttributes = [[3, gl.FLOAT, MeshVertex.position], [3, gl.FLOAT, MeshVertex.normal], [2, gl.FLOAT, MeshVertex.uv]];
    this.trailAttributes = [[3, gl.FLOAT, PreviewTrailVertex.position],
      [4, gl.UNSIGNED_BYTE, PreviewTrailVertex.color], [1, gl.FLOAT, PreviewTrailVertex.bloom_alpha],
      [1, gl.FLOAT, PreviewTrailVertex.intensity]];
    this.grid = createGeometry(gl, PreviewTrailVertex.size, this.trailAttributes);
    this.atlas = [];
    this.meshes = [];
    this.trails = [];
    this.generations = {};
    this.emptyVao = gl.createVertexArray();
    this.emptyAtlas = texture(gl, gl.LINEAR);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R8, 1, 1);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  }

  update(runtime, step) {
    const gl = this.gl;
    const changed = ["ui", "atlas", "scene"].some(key => step[key] !== this.generations[key]);
    if (step.ui !== this.generations.ui) {
      const data = runtime.uiMesh();
      this.uiGeometry.upload(data);
      this.batches = data.batches;
    }
    if (step.atlas !== this.generations.atlas) {
      for (let i = 0; i < step.pages; i++) {
        const page = runtime.atlasPage(i, this.atlas[i]?.generation);
        if (!page) continue;
        const handle = this.atlas[i]?.handle ?? texture(gl, gl.LINEAR);
        gl.bindTexture(gl.TEXTURE_2D, handle);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, page.width, page.height, 0, gl.RED, gl.UNSIGNED_BYTE, page.bytes);
        this.atlas[i] = { handle, generation: page.generation };
      }
    }
    if (step.scene !== this.generations.scene) this.updateScene(runtime);
    this.generations = step;
    return changed;
  }

  updateScene(runtime) {
    const gl = this.gl;
    const scene = this.scene = runtime.scene();
    if (scene.visible) {
      const { right, up, back } = cameraBasis(scene);
      const data = runtime.particles({ position: scene.eyeM, right, up, forward: back.map(x => -x) });
      this.particles.upload(data);
      this.particles.additive = data.additive;
    }
    const lines = runtime.grid(scene.gridCount).reverse();
    const gridVertices = new ArrayBuffer(lines.length * 2 * PreviewTrailVertex.size);
    const word = Uint32Array.BYTES_PER_ELEMENT;
    const stride = PreviewTrailVertex.size / word;
    const points = new Float32Array(gridVertices);
    const colors = new Uint32Array(gridVertices);
    for (const [index, line] of lines.entries()) {
      const first = index * 2 * stride;
      const position = first + PreviewTrailVertex.position / word;
      const color = first + PreviewTrailVertex.color / word;
      points.set(line.start, position);
      points.set(line.end, position + stride);
      colors[color] = colors[color + stride] = line.color;
      const intensity = first + PreviewTrailVertex.intensity / word;
      points[intensity] = points[intensity + stride] = (line.color >>> 24) / 255;
    }
    this.grid.upload({ vertices: gridVertices, indices: Uint32Array.from({ length: lines.length * 2 }, (_, i) => i) });
    for (let i = 0; i < scene.meshes; i++) {
      const mesh = this.meshes[i] ?? (this.meshes[i] = createGeometry(gl, MeshVertex.size, this.surfaceAttributes));
      const material = runtime.material(i);
      const data = runtime.mesh(i);
      mesh.upload(data);
      mesh.color = data.color;
      mesh.material = material;
    }
    while (this.meshes.length > scene.meshes) this.meshes.pop().dispose();

    for (let i = 0; i < scene.trails; i++) {
      const trail = this.trails[i] ?? (this.trails[i] = createGeometry(gl, PreviewTrailVertex.size, this.trailAttributes));
      const data = runtime.trail(i);
      trail.upload(data);
      trail.blend = data.blend;
      trail.emission = data.emission;
    }
    while (this.trails.length > scene.trails) this.trails.pop().dispose();
  }

  draw(width, height) {
    const gl = this.gl;
    const w = gl.drawingBufferWidth, h = gl.drawingBufferHeight;
    const clip = rect => viewportPixels(rect, w, h, w / width, h / height);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.disable(gl.SCISSOR_TEST);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    const u = this.ui.use();
    gl.uniform2f(u.uSize, width, height);
    gl.uniform1i(u.uAtlas, 0);
    gl.enable(gl.SCISSOR_TEST);
    for (const batch of this.batches) {
      const rect = clip(batch.clip);
      if (!rect[2] || !rect[3]) continue;
      gl.scissor(...rect);
      gl.bindTexture(gl.TEXTURE_2D, batch.page === NO_ATLAS_PAGE ? this.emptyAtlas : this.atlas[batch.page].handle);
      this.uiGeometry.draw(batch.offset, batch.count);
    }
    gl.disable(gl.SCISSOR_TEST);
    if (this.scene.visible) {
      const rect = clip(this.scene.clip);
      if (rect[2] && rect[3]) this.drawPreview(rect);
    }
  }

  drawPreview(rect) {
    const gl = this.gl;
    const [, , width, height] = rect;
    if (!this.target || this.target.width !== width || this.target.height !== height) {
      this.target?.dispose();
      this.target = new PreviewTarget(gl, width, height, this.floatColor);
      if (!this.target.valid && this.floatColor) {
        this.target.dispose();
        this.target = new PreviewTarget(gl, width, height, false);
      }
      if (!this.target.valid) throw new Error("Unable to allocate WebGL2 preview");
    }
    const target = this.target;
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.draw);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    gl.viewport(0, 0, width, height);
    gl.disable(gl.BLEND);
    gl.depthMask(true);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const scene = this.scene;
    const { normal, projection } = matrices(scene, width / height);
    const setCamera = u => gl.uniformMatrix4fv(u.uViewProjection, false, projection);
    if (this.grid.count) {
      gl.disable(gl.DEPTH_TEST);
      gl.depthMask(false);
      const grid = this.trail.use();
      setCamera(grid);
      gl.uniform1f(grid.uEmission, 1);
      gl.uniform1i(grid.uAlpha, 1);
      this.grid.draw(0, this.grid.count, gl.LINES);
      gl.depthMask(true);
    }
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.enable(gl.CULL_FACE);
    gl.frontFace(gl.CCW);
    for (const mesh of this.meshes) {
      const m = mesh.material;
      const features = (m.unlit ? 4 : m.normals[1] > 0 ? 2 : 0) + Number(m.noise[0] > 0);
      const u = this.surfaces[features].use();
      setCamera(u);
      if (!m.unlit) {
        gl.uniformMatrix3fv(u.uNormalToUnityView, false, normal);
        gl.uniform3fv(u.uOptics, m.optics);
      }
      if (features & 3) gl.uniformMatrix4fv(u.uInversePlacement, false, m.inverse);
      gl.uniform3fv(u.uBaseColorLinear, linearRgb(mesh.color));
      gl.uniform1f(u.uEmission, m.emission);
      gl.uniform1f(u.uBloom, m.bloom);
      gl.uniform2fv(u.uStripeParams, m.stripes);
      gl.uniform3fv(u.uStripeColorA, linearRgb(m.stripeA));
      gl.uniform3fv(u.uStripeColorB, linearRgb(m.stripeB));
      if (features & 1) {
        gl.uniform3fv(u.uNoiseColorParams, m.noise);
        gl.uniform1ui(u.uNoiseColorSeed, m.noiseSeed);
      }
      if (features & 2) {
        gl.uniform2fv(u.uNoiseNormalParams, m.normals);
        gl.uniform1ui(u.uNoiseNormalSeed, m.normalSeed);
      }
      mesh.draw();
    }
    gl.disable(gl.CULL_FACE);
    gl.enable(gl.BLEND);
    gl.depthMask(false);
    const t = this.trail.use();
    setCamera(t);
    for (const trail of this.trails) {
      if (!trail.count) continue;
      const alpha = trail.blend === BLEND_ALPHA;
      gl.uniform1f(t.uEmission, trail.emission);
      gl.uniform1i(t.uAlpha, Number(alpha));
      if (alpha) {
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.NONE]);
        gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        trail.draw();
        gl.drawBuffers([gl.NONE, gl.COLOR_ATTACHMENT1]);
      }
      gl.blendFunc(gl.ONE, gl.ONE);
      trail.draw();
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    }
    const { count, additive } = this.particles;
    if (count) {
      const p = this.particle.use();
      setCamera(p);
      // Bloom writes zero alpha, so ONE_MINUS_SRC_ALPHA preserves its destination.
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      if (additive) {
        gl.uniform1i(p.uAlpha, 0);
        this.particles.draw(0, additive);
      }
      if (count > additive) {
        gl.uniform1i(p.uAlpha, 1);
        this.particles.draw(additive, count - additive);
      }
    }
    gl.depthMask(true);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    target.resolve();

    const glow = count > 0 || this.meshes.some(mesh => mesh.material.bloom > 0) || this.trails.some(trail => trail.count > 0);
    gl.bindVertexArray(this.emptyVao);
    if (glow) {
      gl.viewport(0, 0, target.blurWidth, target.blurHeight);
      const b = this.blur.use();
      gl.uniform1i(b.uSource, 0);
      target.blur.forEach(({ framebuffer }, i) => {
        gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
        gl.bindTexture(gl.TEXTURE_2D, i ? target.blur[0].texture : target.bloom);
        gl.uniform2f(b.uStep, i ? 0 : 1 / target.blurWidth, i ? 1 / target.blurHeight : 0);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      });
    }

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(...rect);
    const c = this.composite.use();
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, target.background);
    gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, ...rect);
    gl.uniform1i(c.uBackground, 2);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, target.color);
    gl.uniform1i(c.uScene, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, target.blur[1].texture);
    gl.uniform1i(c.uBloom, 1);
    gl.uniform1i(c.uHasBloom, Number(glow));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
  }
}
