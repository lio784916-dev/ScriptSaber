const referenceBase = [0.19, 0.12, 0.08];

// Black and white meet in the center pixel. Reversing the intensity ramp catches
// early premultiplication, and the bright case catches saturation before blending.
async function measureTrailBlend(page) {
  return page.evaluate(async () => {
    const { trailVertex, trailFragment } = await import(new URL("src/shaders.js", location.href));
    const gl = new OffscreenCanvas(1, 1).getContext("webgl2");
    if (!gl.getExtension("EXT_color_buffer_float")) throw new Error("Float readback unavailable");
    const program = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, trailVertex], [gl.FRAGMENT_SHADER, trailFragment]]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    const uniform = name => gl.getUniformLocation(program, name);
    gl.uniformMatrix4fv(uniform("uViewProjection"), false, [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]);
    gl.bindFramebuffer(gl.FRAMEBUFFER, gl.createFramebuffer());
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    for (const [index, width, offset] of [[0, 3, 0], [1, 3, 3], [3, 1, 6]]) {
      gl.enableVertexAttribArray(index);
      gl.vertexAttribPointer(index, width, gl.FLOAT, false, 28, offset * 4);
    }
    gl.enable(gl.BLEND);
    const result = [];
    for (const packed of [false, true]) {
      const texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texStorage2D(gl.TEXTURE_2D, 1, packed ? gl.SRGB8_ALPHA8 : gl.RGBA16F, 1, 1);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
      for (const alpha of [true, false]) for (const emission of [1, 4]) {
        const intensity = emission === 1 ? 1 : 0.125;
        const points = [-1, 1].flatMap(y => [-1, 1].flatMap(x => {
          const v = (x + 1) / 2;
          return [x, y, 0, v, v, v, emission === 1 ? 1 : (1 - v) * 0.25];
        }));
        gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(points), gl.STATIC_DRAW);
        gl.uniform1i(uniform("uAlpha"), Number(alpha));
        gl.uniform1f(uniform("uEmission"), emission);
        gl.blendFunc(gl.ONE, alpha ? gl.ONE_MINUS_SRC_ALPHA : gl.ONE);
        gl.clearColor(0.1, 0.1, 0.1, 1);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        const pixels = packed ? new Uint8Array(4) : new Float32Array(4);
        gl.readPixels(0, 0, 1, 1, gl.RGBA, packed ? gl.UNSIGNED_BYTE : gl.FLOAT, pixels);
        if (gl.getError() !== gl.NO_ERROR) throw new Error("Trail test readback failed");
        const reference = 0.5 * emission * intensity + 0.1 * (alpha ? 1 - intensity : 1);
        const expected = packed ? 1.055 * reference ** (1 / 2.4) - 0.055 : reference;
        const actual = packed ? pixels[0] / 255 : pixels[0];
        result.push({ packed, alpha, emission, actual, expected, error: Math.abs(actual - expected) });
      }
    }
    return result;
  });
}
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
    const programs = [0, 4].map(features => {
      const program = gl.createProgram();
      for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, surfaceFragment(features)]]) {
        const shader = gl.createShader(kind);
        gl.shaderSource(shader, source);
        gl.compileShader(shader);
        if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
        gl.attachShader(program, shader);
      }
      gl.linkProgram(program);
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
      return program;
    });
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

    const packed = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, packed);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.SRGB8_ALPHA8, 1, 1);
    const sceneTexture = gl.getFramebufferAttachmentParameter(gl.FRAMEBUFFER, attachments[0], gl.FRAMEBUFFER_ATTACHMENT_OBJECT_NAME);
    let maxError = 0;
    const cases = samples.map(sample => {
      const program = programs[Number(sample.unlit)];
      gl.useProgram(program);
      const location = name => gl.getUniformLocation(program, name);
      gl.uniformMatrix3fv(location("uNormalToUnityView"), false, [1, 0, 0, 0, 1, 0, 0, 0, 1]);
      gl.uniform3fv(location("uBaseColorLinear"), sample.baseColor);
      gl.uniform3fv(location("normal"), sample.normal);
      gl.uniform3fv(location("uOptics"), sample.optics);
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
      gl.framebufferTexture2D(gl.FRAMEBUFFER, attachments[0], gl.TEXTURE_2D, packed, 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.readBuffer(attachments[0]);
      const bytes = new Uint8Array(4);
      gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
      const packedSrgb = Array.from(bytes.slice(0, 3), value => value / 255);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, attachments[0], gl.TEXTURE_2D, sceneTexture, 0);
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

async function measureFinalTrails(page) {
  return page.evaluate(async () => {
    const { Renderer } = await import(new URL("src/renderer.js", location.href));
    const { BLEND_ALPHA, BLEND_ADDITIVE, PreviewTrailVertex: vertex } =
      await import(new URL("src/abi.generated.js", location.href));
    const renderer = new Renderer(new OffscreenCanvas(16, 16));
    const gl = renderer.gl;
    const vertices = new ArrayBuffer(4 * vertex.size);
    const data = new DataView(vertices);
    const linear = byte => ((byte / 255 + 0.055) / 1.055) ** 2.4;
    const color = [170, 128, 96];
    const samples = [];
    for (const background of [[0, 0, 0], [64, 96, 128]]) {
      for (const [blend, intensity, bloom] of [
        [BLEND_ALPHA, 0.5, 0], [BLEND_ADDITIVE, 0.5, 0], [BLEND_ALPHA, 0, 0], [BLEND_ALPHA, 0.5, 1],
      ]) {
        for (let i = 0; i < 4; i++) {
          const base = i * vertex.size;
          data.setFloat32(base + vertex.position, i & 1 ? 2 : -2, true);
          data.setFloat32(base + vertex.position + 4, i & 2 ? 2 : -2, true);
          new Uint8Array(vertices, base + vertex.color, 4).set([...color, 255]);
          data.setFloat32(base + vertex.intensity, intensity, true);
          data.setFloat32(base + vertex.bloom_alpha, bloom, true);
        }
        renderer.updateScene({
          scene: () => ({ eyeM: [0, 0, 1], targetM: [0, 0, 0], up: [0, 1, 0],
            fov: 1, nearM: 0.1, farM: 10, meshes: 0, trails: 1 }),
          grid: () => [],
          trail: () => ({ vertices, indices: new Uint32Array([0, 1, 2, 2, 1, 3]), blend, emission: 1 }),
        });
        gl.clearColor(...background.map(byte => byte / 255), 1);
        gl.clear(gl.COLOR_BUFFER_BIT);
        renderer.drawPreview([0, 0, 16, 16]);
        const pixel = new Uint8Array(4);
        gl.readPixels(8, 8, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
        if (gl.getError() !== gl.NO_ERROR) throw new Error("Final trail readback failed");
        const expected = color.map((byte, i) => {
          const bg = background[i] ? linear(background[i]) : 0;
          const value = linear(byte) * intensity * (1 + bloom / 2)
            + bg * (blend === BLEND_ALPHA ? 1 - intensity : 1);
          return Math.round(255 * (value ? 1.055 * value ** (1 / 2.4) - 0.055 : 0));
        });
        samples.push({ background, blend, intensity, bloom, expected, actual: [...pixel.slice(0, 3)] });
      }
    }
    return samples;
  });
}

export async function measureChecker(page, png, clip, scale, origin = [0, 0]) {
  return page.evaluate(async ({ png, clip, scale, origin }) => {
    const image = new Image();
    image.src = `data:image/png;base64,${png}`;
    await image.decode();
    const ctx = new OffscreenCanvas(image.width, image.height).getContext("2d");
    ctx.drawImage(image, 0, 0);
    const [left, top, right, bottom] = clip;
    const column = Math.floor((right - left) / 24) - 1;
    const row = Math.floor((bottom - top) / 24) - 1;
    return [[0, 0], [1, 0], [0, 1], [1, 1], [column, 0], [0, row], [column, row]].map(([x, y]) => {
      const px = Math.floor((left + 12 + 24 * x) * scale) - Math.floor(origin[0] * scale);
      const py = Math.floor((top + 12 + 24 * y) * scale) - Math.floor(origin[1] * scale);
      const actual = [...ctx.getImageData(px, py, 1, 1).data];
      const shade = (x + y) % 2 ? 0x48 : 0x38;
      return { x, y, actual, matches: actual.every((byte, i) => byte === (i === 3 ? 255 : shade)) };
    });
  }, { png: png.toString("base64"), clip, scale, origin });
}

export async function checkTrailBlends({ page, check, wait, drop, selected, state, screenshot, swingButton, previewWidth, swingY }) {
  const toggleChecker = () => page.mouse.click(22 + 0.735 * (previewWidth() - 20), swingY);
  const grid = await state();
  await toggleChecker();
  await wait(() => scriptSaberTest.read().gridCount === 0);
  const checker = await state();
  check("checker-keeps-framing", checker.framing,
    JSON.stringify(checker.framing) === JSON.stringify(grid.framing));
  for (const blend of ["alpha", "additive"]) {
    const name = `trail-${blend}.scriptsaber`;
    await drop(name, Buffer.from(`blade { let body = box(52mm, 32mm, 700mm) }
grip {}
trail { let ribbon = plane(bottom = 0mm, top = 700mm, blend = ${blend}) }`));
    await selected(name);
    await page.evaluate(() => { scriptSaberTest.draws = {}; });
    await swingButton("play");
    await wait(() => scriptSaberTest.draws.alpha || scriptSaberTest.draws.additive);
    const png = await screenshot(`checker-${blend}.png`);
    const { draws, gridCount, clip } = await state();
    const pixels = await measureChecker(page, png, clip, 1.25);
    check(`checker-${blend}`, { gridCount, pixels }, gridCount === 0 && pixels.every(pixel => pixel.matches));
    check(`webgl2-trail-${blend}-only`, draws, !draws.invalid && draws.surface > 0
      && (blend === "alpha" ? draws.alpha > 0 && draws.alpha === draws.bloomOnly && !draws.additive
        : draws.additive > 0 && !draws.alpha && !draws.bloomOnly));
    await swingButton("play");
    await wait(() => scriptSaberTest.read().viewer.swingPlayback === null);
  }

  await toggleChecker();
  await wait(() => scriptSaberTest.read().gridCount > 0);
}

export async function checkTrails(page, check) {
  const trails = await measureTrailBlend(page);
  check("trail-linear-blend", trails, trails.length === 8 && trails.every(test => test.error <= 2 / 255));
  const finalTrails = await measureFinalTrails(page);
  check("trail-final-composite", finalTrails, finalTrails.every(({ actual, expected }) =>
    actual.every((byte, i) => Math.abs(byte - expected[i]) <= 2)));
}
