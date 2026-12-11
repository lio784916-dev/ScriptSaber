const referenceBase = [0.19, 0.12, 0.08];
const unit = vector => vector.map(component => component / Math.hypot(...vector));
const dot = (a, b) => a.reduce((sum, component, index) => sum + component * b[index], 0);
const lights = [
  { direction: unit([-0.35, 0.65, 0.75]), power: 2 },
  { direction: unit([0.65, -0.4, 0.15]), power: 0.55 },
];

// Double-precision reference for the documented BRDF, independent of the uniform packer.
function shade({ normal, optics: [metallic, roughness, reflectance], baseColor, unlit, emission }) {
  if (unlit) return baseColor.map(channel => channel * emission);
  const n = unit(normal);
  const [,, cosV] = n;
  const alphaSquared = Math.max(roughness ** 2, 0.0025) ** 2;
  const hemisphere = y => 0.32 + (0.62 - 0.32) * (0.5 + 0.5 * y);
  const reflectY = 2 * cosV * n[1];
  const environment = (1 - roughness) * hemisphere(reflectY) + roughness * ((0.62 + 0.32) / 2);
  const [rx, ry, rz, rw] = [1, 0.0425, 1.04, -0.04]
    .map((value, i) => value + roughness * [-1, -0.0275, -0.572, 0.022][i]);
  const a004 = Math.min(rx ** 2, 2 ** (-9.28 * Math.max(0, Math.min(1, cosV)))) * rx + ry;
  const a = rz - 1.04 * a004;
  const b = rw + 1.04 * a004;
  const f0 = baseColor.map(channel => (1 - metallic) * reflectance + metallic * channel);
  const result = baseColor.map((channel, i) => (1 - metallic) * channel * hemisphere(n[1])
    + environment * (f0[i] * a + b));
  for (const { direction, power } of lights) {
    const cosL = dot(n, direction);
    if (cosV <= 0 || cosL <= 0) continue;
    const half = unit([direction[0], direction[1], direction[2] + 1]);
    const cosH = Math.min(1, Math.max(0, dot(n, half)));
    const ggx = alphaSquared / (Math.PI * (1 + (alphaSquared - 1) * cosH ** 2) ** 2);
    const masking = cosL * Math.sqrt(alphaSquared + (1 - alphaSquared) * cosV ** 2)
      + cosV * Math.sqrt(alphaSquared + (1 - alphaSquared) * cosL ** 2);
    for (const [index, channel] of baseColor.entries()) {
      const f = f0[index] + (1 - f0[index]) * (1 - half[2]) ** 5;
      const diffuse = (1 - f) * (1 - metallic) * channel / Math.PI;
      result[index] += power * cosL * (diffuse + f * ggx / (2 * Math.max(1e-6, masking)));
    }
  }
  return result.map(channel => channel * emission);
}

const referenceVertex = `#version 300 es
uniform vec3 normal;
out vec3 vObjectPosition;
out vec3 vObjectNormal;
out vec2 vUv;

void main() {
  vObjectPosition = vec3(0.0);
  vObjectNormal = normal;
  vUv = vec2(0.0);
  vec2 corner = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(2.0 * corner - 1.0, 0.0, 1.0);
}`;

function referenceCases() {
  const samples = [];
  for (const normal of [[0, 0, 1], [-0.2, 0.3, 0.9], [0.6, -0.2, 0.8], [0, 0, -1]]) {
    for (const optics of [[0, 0.5, 0.04], [1, 0.7, 0.04], [0.35, 1, 0.2], [0.5, 0, 0]]) {
      samples.push({ normal, optics, baseColor: referenceBase, unlit: false, emission: 1, bloom: 0.25 });
    }
    const emission = normal[0] < 0 ? 0 : 1.2;
    samples.push({
      normal, optics: [0, 0.5, 0.04], unlit: true, emission, bloom: 0.6,
      baseColor: referenceBase,
    });
  }
  return samples;
}

export async function measureOptics(page, inputs = referenceCases()) {
  const samples = inputs.map(sample => ({ ...sample, rgb: shade(sample) }));
  return page.evaluate(async ({ vertex, samples }) => {
    const { surfaceFragment } = await import(new URL("src/shaders.js", window.location.href));
    const gl = new OffscreenCanvas(1, 1).getContext("webgl2");
    if (!gl?.getExtension("EXT_color_buffer_float")) throw new Error("Float readback unavailable");
    const program = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, surfaceFragment]]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    const location = name => gl.getUniformLocation(program, name);
    gl.uniformMatrix3fv(location("uNormalToUnityView"), false, [1, 0, 0, 0, 1, 0, 0, 0, 1]);
    gl.bindFramebuffer(gl.FRAMEBUFFER, gl.createFramebuffer());
    const attachments = [gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1];
    for (const attachment of attachments) {
      const texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, 1, 1);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, attachment, gl.TEXTURE_2D, texture, 0);
    }
    gl.drawBuffers(attachments);
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
      throw new Error("Float framebuffer incomplete");
    }

    let maxError = 0;
    const cases = samples.map(sample => {
      gl.uniform1i(location("uPackedSrgb"), 0);
      gl.uniform3fv(location("uBaseColorLinear"), sample.baseColor);
      gl.uniform3fv(location("normal"), sample.normal);
      gl.uniform3fv(location("uOptics"), sample.optics);
      gl.uniform1i(location("uUnlit"), Number(sample.unlit));
      gl.uniform1f(location("uEmission"), sample.emission);
      gl.uniform1f(location("uBloom"), sample.bloom);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      const read = attachment => {
        const pixel = new Float32Array(4);
        gl.readBuffer(attachment);
        gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.FLOAT, pixel);
        const error = gl.getError();
        if (error !== gl.NO_ERROR) throw new Error(`Cannot read mesh attachments (${error})`);
        return Array.from(pixel);
      };
      const scene = read(attachments[0]);
      const bloomScene = read(attachments[1]);
      gl.uniform1i(location("uPackedSrgb"), 1);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      const packedSrgb = read(attachments[0]).slice(0, 3);
      const sceneDelta = Math.max(...sample.rgb.map((channel, index) => Math.abs(channel - scene[index])));
      const bloomDelta = Math.max(...sample.rgb.map((channel, index) =>
        Math.abs(channel * sample.bloom - bloomScene[index])));
      maxError = Math.max(maxError, sceneDelta, bloomDelta);
      return { ...sample, scene, bloomScene, packedSrgb, sceneDelta, bloomDelta, sceneAlpha: scene[3] };
    });
    return { maxError, cases };
  }, { vertex: referenceVertex, samples });
}

export async function measurePcOptics(page, result) {
  const samples = result.frames?.flatMap(frame => frame.surfacePixels ?? []) ?? [];
  const expectedCount = 2 * (result.observed?.requirePixels?.length ?? 0);
  if (result.outcome !== "passed" || !result.assertions?.surfacePixelsMeasured ||
      samples.length === 0 || samples.length !== expectedCount) {
    throw new Error(`Missing FPFC surface measurements for run ${result.runId}`);
  }
  const { cases, maxError } = await measureOptics(page, samples);
  const frame = result.frames.at(-1);
  const parts = [...frame.left.parts, ...frame.right.parts];
  const compareDisplay = result.observed.expectedTrails?.length === 0
    && parts.every(part => part.surface?.observed?.bloom === 0);
  const maxDelta = (expected, actual) => Math.max(...expected.map((channel, i) => Math.abs(channel - actual[i])));
  // The PC sample re-derives its normal from the mesh and camera, so its error grows with intensity.
  const linearTolerance = sample => Math.max(0.003, 0.01 * Math.max(...sample.rgb));
  const pairs = cases.map(sample => {
    const linearError = maxDelta(sample.scene.slice(0, 3), sample.linear);
    const pcReferenceError = maxDelta(sample.rgb, sample.linear);
    const bloomWeightError = Math.abs(sample.bloom - sample.linear[3]);
    const srgbError = compareDisplay && sample.rgb.every(channel => channel < 1)
      ? maxDelta(sample.packedSrgb, sample.srgb)
      : null;
    return { ...sample, linearError, pcReferenceError, bloomWeightError, srgbError };
  });
  return {
    runId: result.runId, maxWebReferenceError: maxError, compareDisplay, pairs,
    passed: maxError <= 0.003 && (!compareDisplay || (pairs.some(sample => sample.unlit && sample.srgbError !== null)
      && pairs.some(sample => !sample.unlit && sample.srgbError !== null)))
      && pairs.every(sample => sample.linearError <= linearTolerance(sample) && sample.pcReferenceError <= linearTolerance(sample)
        && sample.bloomWeightError <= 0.003 && (sample.srgbError === null || sample.srgbError <= 2 / 255)),
  };
}
