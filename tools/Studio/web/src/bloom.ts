import { allocateBloomTargets, type BloomTargets } from "./bloom-targets";
import { LINEAR_TO_SRGB_GLSL, SRGB_TO_LINEAR_GLSL } from "./surface-shader";
import { createProgram, uniformLocation } from "./webgl-program";

const FULLSCREEN_VERTEX_SHADER = `#version 300 es
out vec2 vUv;

void main() {
  vUv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(vUv * 2.0 - 1.0, 0.0, 1.0);
}`;

const BLUR_FRAGMENT_SHADER = `#version 300 es
precision highp float;

in vec2 vUv;
uniform highp sampler2D uSource;
uniform vec2 uStep;
out vec4 fragment;

void main() {
  // Nine Gaussian taps, paired using the texture's linear filter.
  vec3 rgb = texture(uSource, vUv).rgb * 0.227027;
  rgb += (texture(uSource, vUv - uStep * 1.384615).rgb
        + texture(uSource, vUv + uStep * 1.384615).rgb) * 0.316216;
  rgb += (texture(uSource, vUv - uStep * 3.230769).rgb
        + texture(uSource, vUv + uStep * 3.230769).rgb) * 0.070270;
  fragment = vec4(rgb, 0.0);
}`;

const COMPOSITE_FRAGMENT_SHADER = `#version 300 es
precision highp float;

in vec2 vUv;
uniform highp sampler2D uScene;
uniform highp sampler2D uBloom;
uniform bool uHasBloom;
uniform bool uPackedSrgb;
out vec4 fragment;

${LINEAR_TO_SRGB_GLSL}
${SRGB_TO_LINEAR_GLSL}

void main() {
  vec4 scene = texelFetch(uScene, ivec2(gl_FragCoord.xy), 0);
  vec3 glow = uHasBloom ? texture(uBloom, vUv).rgb * 0.5 : vec3(0.0);
  float coverage = clamp(scene.a, 0.0, 1.0);
  vec3 surface = coverage > 0.0 ? scene.rgb / coverage : vec3(0.0);
  if (uPackedSrgb) {
    surface = srgbToLinear(surface);
  }
  vec3 backgroundGlow = glow;
  if (coverage <= 0.0) {
    backgroundGlow += uPackedSrgb ? srgbToLinear(scene.rgb) : scene.rgb;
  }
  vec3 litSurface = clamp(linearToSrgb(surface + glow), 0.0, 1.0);
  vec3 halo = clamp(linearToSrgb(backgroundGlow), 0.0, 1.0);
  float haloAlpha = max(halo.r, max(halo.g, halo.b));
  // Preserve opaque surfaces and transparent background in the premultiplied canvas.
  fragment = vec4(mix(halo, litSurface, coverage), mix(haloAlpha, 1.0, coverage));
}`;

export class BloomPipeline {
  private readonly vao: WebGLVertexArrayObject;
  private readonly blurProgram: WebGLProgram;
  private readonly blurSource: WebGLUniformLocation;
  private readonly blurStep: WebGLUniformLocation;
  private readonly compositeProgram: WebGLProgram;
  private readonly sceneSampler: WebGLUniformLocation;
  private readonly bloomSampler: WebGLUniformLocation;
  private readonly hasBloomUniform: WebGLUniformLocation;
  private readonly packedSrgb: WebGLUniformLocation;
  private targets: BloomTargets | null = null;

  constructor(private readonly gl: WebGL2RenderingContext) {
    const vao = gl.createVertexArray();
    if (!vao) throw new Error("WebGL2 could not allocate the post-processing vertex array.");
    let blur: WebGLProgram | null = null;
    let composite: WebGLProgram | null = null;
    try {
      blur = createProgram(gl, FULLSCREEN_VERTEX_SHADER, BLUR_FRAGMENT_SHADER);
      composite = createProgram(gl, FULLSCREEN_VERTEX_SHADER, COMPOSITE_FRAGMENT_SHADER);
      this.blurSource = uniformLocation(gl, blur, "uSource");
      this.blurStep = uniformLocation(gl, blur, "uStep");
      this.sceneSampler = uniformLocation(gl, composite, "uScene");
      this.bloomSampler = uniformLocation(gl, composite, "uBloom");
      this.hasBloomUniform = uniformLocation(gl, composite, "uHasBloom");
      this.packedSrgb = uniformLocation(gl, composite, "uPackedSrgb");
    } catch (error) {
      if (blur) gl.deleteProgram(blur);
      if (composite) gl.deleteProgram(composite);
      gl.deleteVertexArray(vao);
      throw error;
    }
    this.vao = vao;
    this.blurProgram = blur;
    this.compositeProgram = composite;
  }

  resize(width: number, height: number) {
    const targets = this.targets;
    if (targets && (targets.width !== width || targets.height !== height)) {
      targets.dispose();
      this.targets = null;
    }
  }

  beginScene(width: number, height: number): BloomTargets {
    const { gl } = this;
    const targets = this.targets ??= allocateBloomTargets(gl, width, height);
    gl.bindFramebuffer(gl.FRAMEBUFFER, targets.drawFramebuffer);
    gl.viewport(0, 0, width, height);
    gl.enable(gl.DEPTH_TEST);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    return targets;
  }

  finishScene(targets: BloomTargets, hasBloom: boolean) {
    const { gl } = this;
    if (targets.drawFramebuffer !== targets.scene.framebuffer) {
      this.resolveScene(targets);
    }

    gl.disable(gl.DEPTH_TEST);
    gl.bindVertexArray(this.vao);
    gl.activeTexture(gl.TEXTURE0);
    if (hasBloom) this.blur(targets);

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, targets.width, targets.height);
    gl.useProgram(this.compositeProgram);
    gl.bindTexture(gl.TEXTURE_2D, targets.scene.texture);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, targets.vertical.texture);
    gl.uniform1i(this.sceneSampler, 0);
    gl.uniform1i(this.bloomSampler, 1);
    gl.uniform1i(this.hasBloomUniform, Number(hasBloom));
    gl.uniform1i(this.packedSrgb, Number(targets.format === "rgba8"));
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.bindVertexArray(null);
  }

  dispose() {
    const { gl } = this;
    this.targets?.dispose();
    this.targets = null;
    gl.deleteVertexArray(this.vao);
    gl.deleteProgram(this.blurProgram);
    gl.deleteProgram(this.compositeProgram);
  }

  private resolveScene(targets: BloomTargets) {
    const { gl } = this;
    const { width, height } = targets;
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, targets.drawFramebuffer);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, targets.scene.framebuffer);
    gl.readBuffer(gl.COLOR_ATTACHMENT0);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.NONE]);
    gl.blitFramebuffer(0, 0, width, height, 0, 0, width, height, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    gl.readBuffer(gl.COLOR_ATTACHMENT1);
    gl.drawBuffers([gl.NONE, gl.COLOR_ATTACHMENT1]);
    gl.blitFramebuffer(0, 0, width, height, 0, 0, width, height, gl.COLOR_BUFFER_BIT, gl.NEAREST);
  }

  private blur(targets: BloomTargets) {
    const { gl } = this;
    const { blurWidth, blurHeight, bloomSource, horizontal, vertical } = targets;
    gl.viewport(0, 0, blurWidth, blurHeight);
    gl.useProgram(this.blurProgram);
    gl.uniform1i(this.blurSource, 0);

    gl.bindFramebuffer(gl.FRAMEBUFFER, horizontal.framebuffer);
    gl.bindTexture(gl.TEXTURE_2D, bloomSource);
    gl.uniform2f(this.blurStep, 1 / blurWidth, 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    gl.bindFramebuffer(gl.FRAMEBUFFER, vertical.framebuffer);
    gl.bindTexture(gl.TEXTURE_2D, horizontal.texture);
    gl.uniform2f(this.blurStep, 0, 1 / blurHeight);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
}
