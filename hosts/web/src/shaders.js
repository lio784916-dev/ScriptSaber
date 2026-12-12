import { UI_PANEL, UI_SDF } from "./abi.generated.js";

const linearToSrgb = `
vec3 linearToSrgb(vec3 linearRgb) {
  vec3 rgb = max(linearRgb, vec3(0.0));
  return mix(
    1.055 * pow(rgb, vec3(1.0 / 2.4)) - 0.055,
    12.92 * rgb,
    lessThanEqual(rgb, vec3(0.0031308))
  );
}`;

const srgbToLinear = `
vec3 srgbToLinear(vec3 rgb) {
  return mix(
    pow((rgb + 0.055) / 1.055, vec3(2.4)),
    rgb / 12.92,
    lessThanEqual(rgb, vec3(0.04045))
  );
}`;

// Keep mesh shading in sync with mod/ScriptSaber/Shaders/Surface.shader.
export const surfaceFragment = `#version 300 es
precision highp float;
precision highp int;

in vec3 vObjectPosition;
in vec3 vObjectNormal;
in vec2 vUv;

uniform mat3 uNormalToUnityView;
uniform vec3 uBaseColorLinear;
uniform float uBloom;
uniform float uEmission;
uniform bool uPackedSrgb;
uniform vec2 uStripeParams;
uniform vec3 uStripeColorA;
uniform vec3 uStripeColorB;
uniform vec3 uNoiseColorParams;
uniform uint uNoiseColorSeed;
uniform vec2 uNoiseNormalParams;
uniform uint uNoiseNormalSeed;
uniform bool uUnlit;
uniform vec3 uOptics;

layout(location = 0) out vec4 sceneColor;
layout(location = 1) out vec4 bloomColor;

${linearToSrgb}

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

const float PI = 3.141592653589793;
const vec3 VIEW = vec3(0.0, 0.0, 1.0);

vec3 directLight(vec3 base, vec3 normal, vec3 light, float intensity, float a2, vec3 f0) {
  float noL = clamp(dot(normal, light), 0.0, 1.0);
  float noV = clamp(dot(normal, VIEW), 0.0, 1.0);
  vec3 halfSum = VIEW + light;
  if (noL <= 0.0 || noV <= 0.0 || dot(halfSum, halfSum) < 1e-12) {
    return vec3(0.0);
  }

  vec3 halfDir = normalize(halfSum);
  float noH = clamp(dot(normal, halfDir), 0.0, 1.0);
  float voH = clamp(dot(VIEW, halfDir), 0.0, 1.0);
  float d = (1.0 - noH * noH) + a2 * noH * noH;
  float distribution = a2 / (PI * d * d);
  vec3 fresnel = f0 + (1.0 - f0) * pow(1.0 - voH, 5.0);
  float gV = noL * sqrt(a2 + (1.0 - a2) * noV * noV);
  float gL = noV * sqrt(a2 + (1.0 - a2) * noL * noL);
  float visibility = 0.5 / max(gV + gL, 1e-6);
  vec3 diffuse = (1.0 - fresnel) * (1.0 - uOptics.x) * base / PI;
  return (diffuse + distribution * visibility * fresnel) * intensity * noL;
}

const vec3 SKY = vec3(0.62);
const vec3 GROUND = vec3(0.32);

vec3 hemisphere(float directionY) {
  return mix(GROUND, SKY, 0.5 + 0.5 * directionY);
}

vec3 environmentLight(vec3 base, vec3 normal, vec3 f0) {
  vec3 view = vec3(0.0, 0.0, 1.0);
  float noV = clamp(dot(normal, view), 0.0, 1.0);
  float roughness = uOptics.y;
  vec3 reflection = reflect(-view, normal);
  vec3 environment = mix(hemisphere(reflection.y), (SKY + GROUND) * 0.5, roughness);
  vec4 r = roughness * vec4(-1.0, -0.0275, -0.572, 0.022)
    + vec4(1.0, 0.0425, 1.04, -0.04);
  float a004 = min(r.x * r.x, exp2(-9.28 * noV)) * r.x + r.y;
  vec2 ab = vec2(-1.04, 1.04) * a004 + r.zw;
  return (1.0 - uOptics.x) * base * hemisphere(normal.y) + environment * (f0 * ab.x + ab.y);
}

vec3 lightSurface(vec3 base, vec3 normal) {
  float a = max(uOptics.y * uOptics.y, 0.0025);
  float a2 = a * a;
  vec3 f0 = mix(vec3(uOptics.z), base, uOptics.x);
  return environmentLight(base, normal, f0)
    + directLight(base, normal, normalize(vec3(-0.35, 0.65, 0.75)), 2.0, a2, f0)
    + directLight(base, normal, normalize(vec3(0.65, -0.4, 0.15)), 0.55, a2, f0);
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

  if (!uUnlit) {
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
    rgb = lightSurface(rgb, viewNormal);
  }
  return rgb;
}

void main() {
  vec3 rgb = shadeSurface() * uEmission;
  // In RGBA8, encode only the scene color to retain precision at low intensities.
  sceneColor = vec4(uPackedSrgb ? linearToSrgb(rgb) : rgb, 1.0);
  bloomColor = vec4(rgb * uBloom, 1.0);
}`;

export const previewPosition = `
uniform mat4 uViewProjection;

vec4 project(vec3 pos) {
  return uViewProjection * vec4(pos, 1.0);
}
`;

export const surfaceVertex = `#version 300 es
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec2 aUv;
out vec3 vObjectPosition;
out vec3 vObjectNormal;
out vec2 vUv;
${previewPosition}
void main() {
  gl_Position = project(aPosition);
  vObjectPosition = aPosition;
  vObjectNormal = aNormal;
  vUv = aUv;
}
`;

export const trailVertex = `#version 300 es
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec4 aColor;
layout(location = 2) in float aBloomAlpha;
uniform float uEmission;
out vec3 vColor;
out float vIntensity;
out float vBloomAlpha;
${srgbToLinear}
${previewPosition}
void main() {
  gl_Position = project(aPosition);
  vColor = srgbToLinear(aColor.rgb) * uEmission;
  vIntensity = aColor.a;
  vBloomAlpha = aBloomAlpha;
}
`;

export const trailFragment = `#version 300 es
precision highp float;
in vec3 vColor;
in float vIntensity;
in float vBloomAlpha;
uniform bool uPackedSrgb;
uniform bool uAlpha;
layout(location = 0) out vec4 sceneColor;
layout(location = 1) out vec4 bloomColor;
${linearToSrgb}
void main() {
  vec3 rgb = uPackedSrgb ? linearToSrgb(vColor) : vColor;
  sceneColor = vec4(rgb * vIntensity, uAlpha ? vIntensity : 0.0);
  bloomColor = vec4(vColor * vIntensity * vBloomAlpha, 0.0);
}
`;

export const uiVertex = `#version 300 es
layout(location = 0) in vec2 aPosition;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec4 aColor;
layout(location = 3) in uint aKind;
layout(location = 4) in vec2 aSdfParams;
layout(location = 5) in vec4 aBorderColor;
layout(location = 6) in vec2 aPanelParams;
uniform vec2 uSize;
out vec2 vUv;
out vec4 vColor;
out vec2 vSdfParams;
out vec4 vBorderColor;
out vec2 vPanelParams;
flat out uint vKind;
void main() {
  gl_Position = vec4(aPosition / uSize * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
  vUv = aUv;
  vColor = aColor;
  vKind = aKind;
  vSdfParams = aSdfParams;
  vBorderColor = aBorderColor;
  vPanelParams = aPanelParams;
}
`;

export const uiFragment = `#version 300 es
precision highp float;
precision highp int;
in vec2 vUv;
in vec4 vColor;
in vec2 vSdfParams;
in vec4 vBorderColor;
in vec2 vPanelParams;
flat in uint vKind;
uniform sampler2D uAtlas;
out vec4 fragment;
void main() {
  vec4 color = vColor;
  if (vKind == ${UI_SDF}u) {
    float distance = texture(uAtlas, vUv).r;
    float width = max(0.5 * fwidth(distance), 1.0 / 255.0);
    color.a *= smoothstep(vSdfParams.y - width, vSdfParams.y + width, distance);
  } else if (vKind == ${UI_PANEL}u) {
    vec2 halfSize = vSdfParams;
    float r = min(vPanelParams.x, min(halfSize.x, halfSize.y));
    vec2 q = abs(vUv) - (halfSize - r);
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float aa = max(0.5 * fwidth(dist), 1e-4);
    float outerAlpha = 1.0 - smoothstep(-aa, aa, dist);
    float borderWidth = vPanelParams.y;
    vec4 borderColor = vBorderColor;
    if (borderWidth > 0.0 && borderColor.a > 0.0) {
      float innerAlpha = 1.0 - smoothstep(-aa, aa, dist + borderWidth);
      float fillAlpha = color.a * innerAlpha;
      float borderAlpha = borderColor.a * (1.0 - innerAlpha);
      color.a = fillAlpha + borderAlpha;
      if (color.a > 0.0)
        color.rgb = (color.rgb * fillAlpha + borderColor.rgb * borderAlpha) / color.a;
    }
    color.a *= outerAlpha;
  }
  fragment = color;
}
`;

export const fullscreenVertex = `#version 300 es
out vec2 vUv;
void main() {
  vUv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(vUv * 2.0 - 1.0, 0.0, 1.0);
}
`;

export const blurFragment = `#version 300 es
precision highp float;
in vec2 vUv;
uniform highp sampler2D uSource;
uniform vec2 uStep;
out vec4 fragment;
void main() {
  vec3 rgb = texture(uSource, vUv).rgb * 0.227027;
  rgb += (texture(uSource, vUv - uStep * 1.384615).rgb
        + texture(uSource, vUv + uStep * 1.384615).rgb) * 0.316216;
  rgb += (texture(uSource, vUv - uStep * 3.230769).rgb
        + texture(uSource, vUv + uStep * 3.230769).rgb) * 0.070270;
  fragment = vec4(rgb, 0.0);
}
`;

export const compositeFragment = `#version 300 es
precision highp float;
in vec2 vUv;
uniform highp sampler2D uScene;
uniform highp sampler2D uBloom;
uniform bool uHasBloom;
uniform bool uPackedSrgb;
out vec4 fragment;
${linearToSrgb}
${srgbToLinear}
void main() {
  vec4 scene = texture(uScene, vUv);
  vec3 glow = uHasBloom ? texture(uBloom, vUv).rgb * 0.5 : vec3(0.0);
  float coverage = clamp(scene.a, 0.0, 1.0);
  vec3 surface = coverage > 0.0 ? scene.rgb / coverage : vec3(0.0);
  if (uPackedSrgb) surface = srgbToLinear(surface);
  vec3 backgroundGlow = glow;
  if (coverage <= 0.0) backgroundGlow += uPackedSrgb ? srgbToLinear(scene.rgb) : scene.rgb;
  vec3 litSurface = clamp(linearToSrgb(surface + glow), 0.0, 1.0);
  vec3 halo = clamp(linearToSrgb(backgroundGlow), 0.0, 1.0);
  float haloAlpha = max(halo.r, max(halo.g, halo.b));
  fragment = vec4(mix(halo, litSurface, coverage), mix(haloAlpha, 1.0, coverage));
}
`;
