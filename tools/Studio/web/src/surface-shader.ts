import type { MeshSurface, RgbSrgb, SceneMesh } from "./protocol";

export interface SurfaceUniformPack {
  baseColorSrgb: readonly [number, number, number];
  baseColorLinear: readonly [number, number, number];
  emission: number;
  hasSurface: boolean;
  stripeParams: readonly [number, number, number, number];
  stripeColorALinear: readonly [number, number, number];
  stripeColorBLinear: readonly [number, number, number];
  noiseColorParams: readonly [number, number, number, number];
  noiseColorSeed: number;
  noiseNormalParams: readonly [number, number, number, number];
  noiseNormalSeed: number;
  matcapEnabled: boolean;
  matcapColorLinear: readonly [number, number, number];
  matcapLight0: readonly [number, number, number, number];
  matcapLight0ColorLinear: readonly [number, number, number];
  matcapLight1: readonly [number, number, number, number];
  matcapLight1ColorLinear: readonly [number, number, number];
  matcapLightIntensities: readonly [number, number, number, number];
}

export function srgbByteToLinear(byte: number): number {
  const value = Math.min(1, Math.max(0, byte / 255));
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

export function srgbToLinearRgb(srgb: RgbSrgb): [number, number, number] {
  return [
    srgbByteToLinear(srgb[0]),
    srgbByteToLinear(srgb[1]),
    srgbByteToLinear(srgb[2]),
  ];
}

export function applyEmissionLinear(
  srgb: RgbSrgb,
  emission: number,
): [number, number, number] {
  const [r, g, b] = srgbToLinearRgb(srgb);
  return [r * emission, g * emission, b * emission];
}

export function bloomAlpha(
  baseColorSource: SceneMesh["baseColorSource"],
  frameColorSrgb: RgbSrgb | null,
  emission: number,
): number {
  return baseColorSource === "playerColor" && frameColorSrgb === null
    ? Math.min(1, Math.max(0, emission)) : 0;
}

export function unpackSeed16(seed: number): [number, number] {
  const u32 = seed >>> 0;
  return [u32 & 0xffff, u32 >>> 16];
}

export function packSurfaceUniforms(
  colorSrgb: RgbSrgb,
  emission: number,
  surface: MeshSurface | null,
): SurfaceUniformPack {
  const baseColorSrgb: [number, number, number] = [
    colorSrgb[0] / 255,
    colorSrgb[1] / 255,
    colorSrgb[2] / 255,
  ];
  const baseColorLinear = applyEmissionLinear(colorSrgb, emission);

  let stripeParams: [number, number, number, number] = [0, 0, 0, 0];
  let stripeColorALinear: [number, number, number] = [1, 1, 1];
  let stripeColorBLinear: [number, number, number] = [1, 1, 1];
  let noiseColorParams: [number, number, number, number] = [0, 1, 1, 0];
  let noiseColorSeed = 0;

  if (surface?.texture?.kind === "stripes") {
    const { repeat, axis, colorsSrgb } = surface.texture;
    stripeParams = [repeat, axis === "v" ? 1 : 0, 0, 0];
    stripeColorALinear = srgbToLinearRgb(colorsSrgb[0]);
    stripeColorBLinear = srgbToLinearRgb(colorsSrgb[1]);
  } else if (surface?.texture?.kind === "noise") {
    const { scaleM, seed, range } = surface.texture;
    noiseColorParams = [scaleM, range[0], range[1], 0];
    noiseColorSeed = seed >>> 0;
  }

  const noiseNormalParams: [number, number, number, number] = surface?.normalMap
    ? [surface.normalMap.scaleM, surface.normalMap.heightM, 0, 0]
    : [0, 0, 0, 0];
  const noiseNormalSeed = surface?.normalMap ? surface.normalMap.seed >>> 0 : 0;

  const matcap = surface?.matcap ?? null;
  const matcapEnabled = matcap !== null;
  const matcapColorLinear = matcap ? srgbToLinearRgb(matcap.colorSrgb) : ([1, 1, 1] as const);
  const light0 = matcap?.lights[0];
  const light1 = matcap?.lights[1];
  const matcapLight0: [number, number, number, number] = light0
    ? [light0.direction[0], light0.direction[1], light0.direction[2], light0.cosWidth]
    : [0, 0, 1, 0];
  const matcapLight0ColorLinear = light0 ? srgbToLinearRgb(light0.colorSrgb) : ([1, 1, 1] as const);
  const matcapLight1: [number, number, number, number] = light1
    ? [light1.direction[0], light1.direction[1], light1.direction[2], light1.cosWidth]
    : [0, 0, 1, 0];
  const matcapLight1ColorLinear = light1 ? srgbToLinearRgb(light1.colorSrgb) : ([1, 1, 1] as const);
  const matcapLightIntensities: [number, number, number, number] = [
    light0?.intensity ?? 0,
    light1?.intensity ?? 0,
    0,
    0,
  ];

  const hasSurface = Boolean(surface && (surface.texture || surface.normalMap || surface.matcap));

  return {
    baseColorSrgb,
    baseColorLinear,
    emission,
    hasSurface,
    stripeParams,
    stripeColorALinear,
    stripeColorBLinear,
    noiseColorParams,
    noiseColorSeed,
    noiseNormalParams,
    noiseNormalSeed,
    matcapEnabled,
    matcapColorLinear,
    matcapLight0,
    matcapLight0ColorLinear,
    matcapLight1,
    matcapLight1ColorLinear,
    matcapLightIntensities,
  };
}

export const SURFACE_VERTEX_SHADER = `#version 300 es
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec2 aUv;

uniform mat4 uModelToView;
uniform float uFrameScale;
uniform vec2 uFit;
uniform float uZoom;
uniform vec4 uDepthToClip;

out vec3 vObjectPosition;
out vec3 vObjectNormal;
out vec2 vUv;

void main() {
  vec4 objectPosition = vec4(aPosition, 1.0);
  vec2 viewPos = (uModelToView * objectPosition).xy;
  vec2 ndcXy = (viewPos / uFrameScale) * uFit * uZoom;
  float ndcZ = dot(uDepthToClip, objectPosition);
  gl_Position = vec4(ndcXy, ndcZ, 1.0);
  vObjectPosition = aPosition;
  vObjectNormal = aNormal;
  vUv = aUv;
}`;

export const LINEAR_TO_SRGB_GLSL = `
vec3 linearToSrgb(vec3 linearRgb) {
  vec3 rgb = max(linearRgb, vec3(0.0));
  return mix(
    1.055 * pow(rgb, vec3(1.0 / 2.4)) - 0.055,
    12.92 * rgb,
    lessThanEqual(rgb, vec3(0.0031308))
  );
}`;

export const SRGB_TO_LINEAR_GLSL = `
vec3 srgbToLinear(vec3 rgb) {
  return mix(
    pow((rgb + 0.055) / 1.055, vec3(2.4)),
    rgb / 12.92,
    lessThanEqual(rgb, vec3(0.04045))
  );
}`;

// Keep the surface branch in sync with mod/ScriptSaber/Shaders/Surface.shader.
export const SURFACE_FRAGMENT_SHADER = `#version 300 es
precision highp float;
precision highp int;

in vec3 vObjectPosition;
in vec3 vObjectNormal;
in vec2 vUv;

uniform mat3 uNormalToUnityView;
uniform vec3 uBaseColorLinear;
uniform vec3 uBaseColorSrgb;
uniform float uEmission;
uniform float uBloomAlpha;
uniform bool uPackedSrgb;
uniform bool uHasSurface;
uniform vec4 uStripeParams;
uniform vec3 uStripeColorA;
uniform vec3 uStripeColorB;
uniform vec4 uNoiseColorParams;
uniform uint uNoiseColorSeed;
uniform vec4 uNoiseNormalParams;
uniform uint uNoiseNormalSeed;
uniform bool uMatCapEnabled;
uniform vec3 uMatCapColor;
uniform vec4 uMatCapLight0;
uniform vec3 uMatCapLight0Color;
uniform vec4 uMatCapLight1;
uniform vec3 uMatCapLight1Color;
uniform vec4 uMatCapLightIntensities;

layout(location = 0) out vec4 sceneColor;
layout(location = 1) out vec4 bloomColor;

${LINEAR_TO_SRGB_GLSL}
${SRGB_TO_LINEAR_GLSL}

// Integral of the second stripe's coverage over a unit-period square wave.
float stripeIntegral(float phase) {
  return 0.5 * floor(phase) + max(fract(phase) - 0.5, 0.0);
}

vec3 stripeColor(vec2 uv) {
  float repeat = uStripeParams.x;
  float coordinate = uStripeParams.y < 0.5 ? uv.x : uv.y;
  float phase = coordinate * repeat;
  float footprint = fwidth(coordinate) * repeat;
  float coverage = 0.5;
  if (footprint < 1024.0 && abs(phase) < 4194304.0) {
    // Work near zero to retain an accurate pixel width at large repeats.
    phase = fract(phase);
    float width = max(footprint, 0.001);
    float halfWidth = 0.5 * width;
    coverage = clamp((stripeIntegral(phase + halfWidth) - stripeIntegral(phase - halfWidth)) / width, 0.0, 1.0);
  }
  return mix(uStripeColorA, uStripeColorB, coverage);
}

float latticeValue(ivec3 cell, uint seed) {
  uint hash = seed
    ^ (uint(cell.x) * 0x8da6b343u)
    ^ (uint(cell.y) * 0xd8163841u)
    ^ (uint(cell.z) * 0xcb1ab31fu);
  hash ^= hash >> 16u;
  hash *= 0x85ebca6bu;
  hash ^= hash >> 13u;
  hash *= 0xc2b2ae35u;
  hash ^= hash >> 16u;
  return float(hash >> 8u) * (1.0 / 16777215.0);
}

// The first component is the value. The remaining components are its lattice gradient.
vec4 sampleNoise(vec3 position, float scaleM, uint seed) {
  vec3 latticePosition = position / scaleM;
  if (!all(lessThan(abs(latticePosition), vec3(4194304.0)))) {
    return vec4(0.5, 0.0, 0.0, 0.0);
  }

  ivec3 cell = ivec3(floor(latticePosition));
  vec3 fraction = fract(latticePosition);
  vec3 blend = fraction * fraction * (3.0 - 2.0 * fraction);
  vec3 slope = 6.0 * fraction * (1.0 - fraction);
  float a = latticeValue(cell, seed);
  float b = latticeValue(cell + ivec3(1, 0, 0), seed);
  float c = latticeValue(cell + ivec3(0, 1, 0), seed);
  float d = latticeValue(cell + ivec3(1, 1, 0), seed);
  float e = latticeValue(cell + ivec3(0, 0, 1), seed);
  float f = latticeValue(cell + ivec3(1, 0, 1), seed);
  float g = latticeValue(cell + ivec3(0, 1, 1), seed);
  float h = latticeValue(cell + ivec3(1, 1, 1), seed);

  float ab = mix(a, b, blend.x);
  float cd = mix(c, d, blend.x);
  float ef = mix(e, f, blend.x);
  float gh = mix(g, h, blend.x);
  float bottom = mix(ab, cd, blend.y);
  float top = mix(ef, gh, blend.y);
  float value = mix(bottom, top, blend.z);
  vec3 gradient = vec3(
    mix(mix(b - a, d - c, blend.y), mix(f - e, h - g, blend.y), blend.z),
    mix(cd - ab, gh - ef, blend.z),
    top - bottom
  );
  return vec4(value, gradient * slope);
}

vec3 perturbNormal(vec3 normal, vec3 gradient, float scaleM, float heightM) {
  vec3 tangentGradient = gradient - normal * dot(normal, gradient);
  // Bound both coefficients when the height is much larger than the scale.
  float divisor = max(scaleM, heightM);
  vec3 shifted = normal * (scaleM / divisor) - tangentGradient * (heightM / divisor);
  return dot(shifted, shifted) > 1e-30 ? normalize(shifted) : normal;
}

float angularLight(vec3 normal, vec4 light) {
  vec3 offset = normal - light.xyz;
  float radiusSquared = max(2.0 * (1.0 - light.w), 1e-7);
  float weight = clamp(1.0 - dot(offset, offset) / radiusSquared, 0.0, 1.0);
  return weight * weight * (3.0 - 2.0 * weight);
}

vec3 shadeSurface() {
  vec3 rgb = uBaseColorLinear;
  if (uStripeParams.x > 0.0) {
    rgb *= stripeColor(vUv);
  }

  float noiseScale = uNoiseColorParams.x;
  vec4 noise = vec4(0.0);
  if (noiseScale > 0.0) {
    noise = sampleNoise(vObjectPosition, noiseScale, uNoiseColorSeed);
    rgb *= mix(uNoiseColorParams.y, uNoiseColorParams.z, noise.x);
  }

  if (uMatCapEnabled) {
    vec3 normal = normalize(vObjectNormal);
    float normalScale = uNoiseNormalParams.x;
    float normalHeight = uNoiseNormalParams.y;
    if (normalScale > 0.0 && normalHeight > 0.0) {
      if (normalScale != noiseScale || uNoiseNormalSeed != uNoiseColorSeed) {
        noise = sampleNoise(vObjectPosition, normalScale, uNoiseNormalSeed);
      }
      normal = perturbNormal(normal, noise.yzw, normalScale, normalHeight);
    }

    vec3 viewNormal = normalize(uNormalToUnityView * normal);
    vec3 lighting = uMatCapColor;
    lighting += uMatCapLight0Color * (uMatCapLightIntensities.x * angularLight(viewNormal, uMatCapLight0));
    lighting += uMatCapLight1Color * (uMatCapLightIntensities.y * angularLight(viewNormal, uMatCapLight1));
    rgb *= lighting;
  }
  return rgb;
}

vec3 shadePlain() {
  vec3 viewNormal = normalize(uNormalToUnityView * vObjectNormal);
  vec3 keyDirection = normalize(vec3(-0.35, 0.65, 0.75));
  vec3 fillDirection = normalize(vec3(0.65, -0.4, 0.15));
  float key = max(dot(viewNormal, keyDirection), 0.0);
  float fill = max(dot(viewNormal, fillDirection), 0.0);
  float light = 0.40 + 0.61 * key + 0.22 * fill;
  vec3 litSrgb = clamp(uBaseColorSrgb * light + vec3(0.05 * pow(key, 6.0)), 0.0, 1.0);
  return srgbToLinear(litSrgb) * uEmission;
}

void main() {
  vec3 rgb = uHasSurface ? shadeSurface() : shadePlain();
  // In RGBA8, encode only the scene color to retain precision at low intensities.
  sceneColor = vec4(uPackedSrgb ? linearToSrgb(rgb) : rgb, 1.0);
  bloomColor = vec4(rgb * uBloomAlpha, 1.0);
}`;
