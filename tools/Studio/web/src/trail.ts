import type { RenderTrail, Vector3 } from "./protocol";
import { LINEAR_TO_SRGB_GLSL, applyEmissionLinear } from "./surface-shader.ts";
import { createProgram, uniformLocation } from "./webgl-program.ts";

const FLOATS_PER_VERTEX = 8;

export interface TrailMesh {
  /** Interleaved position, intensity, linear color, and Bloom alpha. */
  vertices: Float32Array;
  indices: Uint32Array;
  indexCount: number;
}

function dot(a: Vector3, b: Vector3): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function cross(a: Vector3, b: Vector3): Vector3 {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

/**
 * Expands each line sample to a pair of edge points. The fallback directions
 * match the CPU renderer when the tangent or the view cross product degenerates.
 */
export function lineRibbonEdges(
  centerM: readonly Vector3[],
  widthM: number,
  viewDirection: Vector3,
): [Vector3, Vector3][] {
  const count = centerM.length;
  const edges: [Vector3, Vector3][] = [];
  for (let index = 0; index < count; index += 1) {
    const point = centerM[index];
    const before = index > 0 ? centerM[index - 1] : point;
    const after = index + 1 < count ? centerM[index + 1] : point;
    let direction: Vector3 = [after[0] - before[0], after[1] - before[1], after[2] - before[2]];
    if (dot(direction, direction) <= 1e-10) direction = [0, 0, 1];
    let side = cross(direction, viewDirection);
    if (dot(side, side) <= 1e-10) side = cross(direction, [0, 0, 1]);
    if (dot(side, side) <= 1e-10) side = [1, 0, 0];
    const scale = (widthM * 0.5) / Math.sqrt(dot(side, side));
    const offset: Vector3 = [side[0] * scale, side[1] * scale, side[2] * scale];
    edges.push([
      [point[0] - offset[0], point[1] - offset[1], point[2] - offset[2]],
      [point[0] + offset[0], point[1] + offset[1], point[2] + offset[2]],
    ]);
  }
  return edges;
}

/** Builds a triangle list in preview space. Sample poses are already applied. */
export function buildTrailMesh(trail: RenderTrail, viewDirection: Vector3): TrailMesh | null {
  const vertices: number[] = [];
  const indices: number[] = [];
  const push = (point: Vector3, intensity: number, sample: number) => {
    const color = applyEmissionLinear(trail.colorsSrgb[sample], trail.emission);
    vertices.push(
      point[0],
      point[1],
      point[2],
      intensity,
      color[0],
      color[1],
      color[2],
      trail.bloomAlphas[sample],
    );
  };

  let count: number;
  if (trail.kind === "line") {
    count = Math.min(
      trail.centerM.length,
      trail.intensity.length,
      trail.colorsSrgb.length,
      trail.bloomAlphas.length,
    );
    if (count < 2) return null;
    const edges = lineRibbonEdges(trail.centerM.slice(0, count), trail.widthM, viewDirection);
    for (let index = 0; index < count; index += 1) {
      const [first, second] = edges[index];
      push(first, trail.intensity[index], index);
      push(second, trail.intensity[index], index);
    }
  } else {
    count = Math.min(
      trail.bottomM.length,
      trail.topM.length,
      trail.intensity.length,
      trail.colorsSrgb.length,
      trail.bloomAlphas.length,
    );
    if (count < 2) return null;
    for (let index = 0; index < count; index += 1) {
      push(trail.bottomM[index], trail.intensity[index], index);
      push(trail.topM[index], trail.intensity[index], index);
    }
  }

  for (let index = 0; index < count - 1; index += 1) {
    const base = index * 2;
    indices.push(base, base + 1, base + 2, base + 2, base + 1, base + 3);
  }
  return {
    vertices: new Float32Array(vertices),
    indices: new Uint32Array(indices),
    indexCount: indices.length,
  };
}

export interface TrailDrawOptions {
  modelToView: Float32Array;
  frameScale: number;
  fit: readonly [number, number];
  zoom: number;
  depthToClip: Float32Array;
  viewDirection: Vector3;
  packedSrgb: boolean;
}

const VERTEX_SHADER = `#version 300 es
layout(location = 0) in vec3 aPosition;
layout(location = 1) in float aIntensity;
layout(location = 2) in vec3 aColor;
layout(location = 3) in float aBloomAlpha;

uniform mat4 uWorldToView;
uniform float uFrameScale;
uniform vec2 uFit;
uniform float uZoom;
uniform vec4 uDepthToClip;

out float vIntensity;
out vec3 vColor;
out float vBloomAlpha;

void main() {
  vec4 objectPosition = vec4(aPosition, 1.0);
  vec2 viewPos = (uWorldToView * objectPosition).xy;
  vec2 ndcXy = (viewPos / uFrameScale) * uFit * uZoom;
  float ndcZ = dot(uDepthToClip, objectPosition);
  gl_Position = vec4(ndcXy, ndcZ, 1.0);
  vIntensity = aIntensity;
  vColor = aColor;
  vBloomAlpha = aBloomAlpha;
}`;

const FRAGMENT_SHADER = `#version 300 es
precision highp float;

in float vIntensity;
in vec3 vColor;
in float vBloomAlpha;

uniform bool uPackedSrgb;
uniform int uPass;

layout(location = 0) out vec4 sceneColor;
layout(location = 1) out vec4 bloomColor;

${LINEAR_TO_SRGB_GLSL}

void main() {
  vec3 rgb = vColor * max(vIntensity, 0.0);
  if (uPass == 0) {
    sceneColor = vec4(uPackedSrgb ? linearToSrgb(rgb) : rgb, 0.0);
    bloomColor = vec4(rgb * vBloomAlpha, 0.0);
  } else if (uPass == 1) {
    sceneColor = vec4(uPackedSrgb ? linearToSrgb(rgb) : rgb, max(vIntensity, 0.0));
    bloomColor = vec4(0.0);
  } else {
    sceneColor = vec4(0.0);
    bloomColor = vec4(rgb * vBloomAlpha, 0.0);
  }
}`;

export class TrailRenderer {
  private readonly gl: WebGL2RenderingContext;
  private readonly vao: WebGLVertexArrayObject;
  private readonly vbo: WebGLBuffer;
  private readonly ibo: WebGLBuffer;
  private readonly program: WebGLProgram;
  private readonly modelToView: WebGLUniformLocation;
  private readonly frameScale: WebGLUniformLocation;
  private readonly fit: WebGLUniformLocation;
  private readonly zoom: WebGLUniformLocation;
  private readonly depthToClip: WebGLUniformLocation;
  private readonly packedSrgb: WebGLUniformLocation;
  private readonly pass: WebGLUniformLocation;

  constructor(gl: WebGL2RenderingContext) {
    this.gl = gl;
    const vao = gl.createVertexArray();
    const vbo = gl.createBuffer();
    const ibo = gl.createBuffer();
    if (!vao || !vbo || !ibo) {
      if (vao) gl.deleteVertexArray(vao);
      if (vbo) gl.deleteBuffer(vbo);
      if (ibo) gl.deleteBuffer(ibo);
      throw new Error("WebGL2 could not allocate trail buffers.");
    }
    let program: WebGLProgram | null = null;
    try {
      program = createProgram(gl, VERTEX_SHADER, FRAGMENT_SHADER);
      this.modelToView = uniformLocation(gl, program, "uWorldToView");
      this.frameScale = uniformLocation(gl, program, "uFrameScale");
      this.fit = uniformLocation(gl, program, "uFit");
      this.zoom = uniformLocation(gl, program, "uZoom");
      this.depthToClip = uniformLocation(gl, program, "uDepthToClip");
      this.packedSrgb = uniformLocation(gl, program, "uPackedSrgb");
      this.pass = uniformLocation(gl, program, "uPass");
    } catch (error) {
      if (program) gl.deleteProgram(program);
      gl.deleteVertexArray(vao);
      gl.deleteBuffer(vbo);
      gl.deleteBuffer(ibo);
      throw error;
    }

    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    const stride = FLOATS_PER_VERTEX * Float32Array.BYTES_PER_ELEMENT;
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, stride, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 1, gl.FLOAT, false, stride, 12);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 3, gl.FLOAT, false, stride, 16);
    gl.enableVertexAttribArray(3);
    gl.vertexAttribPointer(3, 1, gl.FLOAT, false, stride, 28);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);

    this.vao = vao;
    this.vbo = vbo;
    this.ibo = ibo;
    this.program = program;
  }

  /** Draws visible trails in Engine order and reports whether any contributes to Bloom. */
  draw(trails: readonly RenderTrail[], options: TrailDrawOptions): boolean {
    if (trails.length === 0) return false;
    const { gl } = this;
    gl.useProgram(this.program);
    gl.uniformMatrix4fv(this.modelToView, false, options.modelToView);
    gl.uniform1f(this.frameScale, options.frameScale);
    gl.uniform2f(this.fit, options.fit[0], options.fit[1]);
    gl.uniform1f(this.zoom, options.zoom);
    gl.uniform4fv(this.depthToClip, options.depthToClip);
    gl.uniform1i(this.packedSrgb, Number(options.packedSrgb));

    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(false);
    gl.disable(gl.CULL_FACE);
    gl.enable(gl.BLEND);
    gl.bindVertexArray(this.vao);

    let blooms = false;
    const ordered = [...trails].sort((first, second) => first.order - second.order);
    for (const trail of ordered) {
      const mesh = buildTrailMesh(trail, options.viewDirection);
      if (!mesh) continue;
      blooms ||= trail.bloomAlphas.some((alpha) => alpha > 0);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
      gl.bufferData(gl.ARRAY_BUFFER, mesh.vertices, gl.DYNAMIC_DRAW);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.ibo);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mesh.indices, gl.DYNAMIC_DRAW);
      if (trail.blend === "alpha") {
        // Keep the Bloom attachment untouched while the premultiplied color pass runs.
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.NONE]);
        gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        gl.uniform1i(this.pass, 1);
        gl.drawElements(gl.TRIANGLES, mesh.indexCount, gl.UNSIGNED_INT, 0);
        gl.drawBuffers([gl.NONE, gl.COLOR_ATTACHMENT1]);
        gl.blendFunc(gl.ONE, gl.ONE);
        gl.uniform1i(this.pass, 2);
        gl.drawElements(gl.TRIANGLES, mesh.indexCount, gl.UNSIGNED_INT, 0);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      } else {
        gl.blendFunc(gl.ONE, gl.ONE);
        gl.uniform1i(this.pass, 0);
        gl.drawElements(gl.TRIANGLES, mesh.indexCount, gl.UNSIGNED_INT, 0);
      }
    }

    gl.bindVertexArray(null);
    gl.disable(gl.BLEND);
    gl.depthMask(true);
    gl.disable(gl.CULL_FACE);
    return blooms;
  }

  dispose() {
    const { gl } = this;
    gl.deleteVertexArray(this.vao);
    gl.deleteBuffer(this.vbo);
    gl.deleteBuffer(this.ibo);
    gl.deleteProgram(this.program);
  }
}
