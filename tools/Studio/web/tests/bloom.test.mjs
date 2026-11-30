import assert from "node:assert/strict";
import { test } from "node:test";

import { allocateBloomTargets } from "../src/bloom-targets.ts";
import { bloomAlpha } from "../src/surface-shader.ts";

test("Bloom alpha clamps player emission and excludes fixed and frame colors", () => {
  assert.equal(bloomAlpha("playerColor", null, -0.2), 0);
  assert.equal(bloomAlpha("playerColor", null, 0), 0);
  assert.equal(bloomAlpha("playerColor", null, 0.4), 0.4);
  assert.equal(bloomAlpha("playerColor", null, 1), 1);
  assert.equal(bloomAlpha("playerColor", null, 8), 1);
  assert.equal(bloomAlpha("fixedSrgb", null, 1.5), 0);
  assert.equal(bloomAlpha("playerColor", [0, 0, 0], 1), 0);
  assert.equal(bloomAlpha("fixedSrgb", [82, 244, 255], 1.5), 0);
});

function fakeBloomGl({ supportsHdr, rejectHdr }) {
  const allocated = new Set();
  const textureFormats = new Set();
  const rejectedFramebuffers = [];
  let boundFramebuffer;
  let boundTexture;

  function create() {
    const resource = {};
    allocated.add(resource);
    return resource;
  }

  function remove(resource) {
    assert.ok(allocated.delete(resource));
  }

  const gl = {
    FRAMEBUFFER: 0x8d40,
    TEXTURE_2D: 0x0de1,
    RENDERBUFFER: 0x8d41,
    FRAMEBUFFER_COMPLETE: 0x8cd5,
    FRAMEBUFFER_UNSUPPORTED: 0x8cdd,
    COLOR_ATTACHMENT0: 0x8ce0,
    COLOR_ATTACHMENT1: 0x8ce1,
    DEPTH_ATTACHMENT: 0x8d00,
    RGBA16F: 0x881a,
    RGBA8: 0x8058,
    DEPTH_COMPONENT24: 0x81a6,
    TEXTURE_MIN_FILTER: 0x2801,
    TEXTURE_MAG_FILTER: 0x2800,
    TEXTURE_WRAP_S: 0x2802,
    TEXTURE_WRAP_T: 0x2803,
    LINEAR: 0x2601,
    CLAMP_TO_EDGE: 0x812f,

    getExtension(name) {
      return name === "EXT_color_buffer_float" && supportsHdr ? {} : null;
    },
    getContextAttributes: () => ({ antialias: false }),
    createTexture: create,
    bindTexture(_target, texture) { boundTexture = texture; },
    texStorage2D(_target, _levels, format) {
      boundTexture.format = format;
      textureFormats.add(format);
    },
    texParameteri() {},
    deleteTexture: remove,
    createFramebuffer: create,
    bindFramebuffer(_target, framebuffer) { boundFramebuffer = framebuffer; },
    framebufferTexture2D(_target, attachment, _textarget, texture) {
      if (attachment === gl.COLOR_ATTACHMENT0) boundFramebuffer.color = texture;
    },
    drawBuffers() {},
    checkFramebufferStatus() {
      if (!rejectHdr || boundFramebuffer.color.format !== gl.RGBA16F) return gl.FRAMEBUFFER_COMPLETE;
      rejectedFramebuffers.push(boundFramebuffer);
      return gl.FRAMEBUFFER_UNSUPPORTED;
    },
    deleteFramebuffer: remove,
    createRenderbuffer: create,
    bindRenderbuffer() {},
    renderbufferStorage() {},
    framebufferRenderbuffer() {},
    deleteRenderbuffer: remove,
  };
  return { gl, allocated, textureFormats, rejectedFramebuffers };
}

for (const [name, supportsHdr, rejectHdr, expected] of [
  ["prefers a complete RGBA16F framebuffer", true, false, "rgba16f"],
  ["uses RGBA8 when the float color extension is absent", false, false, "rgba8"],
  ["releases incomplete RGBA16F targets and retries with RGBA8", true, true, "rgba8"],
]) {
  test(`Bloom ${name}`, () => {
    const { gl, allocated, textureFormats, rejectedFramebuffers } = fakeBloomGl({ supportsHdr, rejectHdr });
    const targets = allocateBloomTargets(gl, 101, 209);
    assert.equal(targets.format, expected);
    assert.equal(targets.scene.texture.format, expected === "rgba16f" ? gl.RGBA16F : gl.RGBA8);
    assert.equal(textureFormats.has(gl.RGBA16F), supportsHdr);
    assert.equal(rejectedFramebuffers.length > 0, rejectHdr);
    assert.ok(rejectedFramebuffers.every(framebuffer => !allocated.has(framebuffer)));
    targets.dispose();
    assert.equal(allocated.size, 0);
  });
}
