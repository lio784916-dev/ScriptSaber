import type { MeshSurface, RgbSrgb } from "./protocol";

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
uniform mat3 uNormalToUnityView;
uniform vec3 uFrameCenter;
uniform float uFrameScale;
uniform float uFrameDepth;
uniform vec2 uFit;
uniform float uZoom;

out vec3 vObjectPosition;
out vec3 vObjectNormal;
out vec3 vViewNormal;
out vec2 vUv;

void main() {
  vec3 viewPos = (uModelToView * vec4(aPosition, 1.0)).xyz;
  vec2 ndcXy = ((viewPos.xy - uFrameCenter.xy) / uFrameScale) * uFit * uZoom;
  float ndcZ = (1.8 * (viewPos.z - uFrameCenter.z)) / uFrameDepth;
  gl_Position = vec4(ndcXy, ndcZ, 1.0);
  vObjectPosition = aPosition;
  vObjectNormal = aNormal;
  vViewNormal = uNormalToUnityView * aNormal;
  vUv = aUv;
}`;

/**
 * Baseline fragment shader matching Milestone A's basic lighting while exposing
 * the Surface.shader varyings (`vObjectPosition`, `vObjectNormal`, `vViewNormal`, `vUv`).
 *
 * Milestone B1 implementation replaces this body with the full GLSL ES 3.00 port of
 * `src/Shaders/Surface.shader` (StripeColor, SampleNoise, PerturbNormal, AngularLight,
 * linear emission + sRGB output) driven by `SurfaceUniformPack`.
 */
export const SURFACE_FRAGMENT_SHADER_SKELETON = `#version 300 es
precision highp float;

in vec3 vObjectPosition;
in vec3 vObjectNormal;
in vec3 vViewNormal;
in vec2 vUv;

uniform vec3 uBaseColorSrgb;

out vec4 fragment;

void main() {
  vec3 viewNormal = normalize(vViewNormal);
  // vViewNormal uses Unity view space (+X right, +Y up, +Z toward camera).
  vec3 keyDirection = normalize(vec3(-0.35, 0.65, 0.75));
  vec3 fillDirection = normalize(vec3(0.65, -0.4, 0.15));
  float key = max(dot(viewNormal, keyDirection), 0.0);
  float fill = max(dot(viewNormal, fillDirection), 0.0);
  float light = 0.40 + 0.61 * key + 0.22 * fill;
  fragment = vec4(clamp(uBaseColorSrgb * light + vec3(0.05 * pow(key, 6.0)), 0.0, 1.0), 1.0);
}`;
