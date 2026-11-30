interface ColorTarget {
  framebuffer: WebGLFramebuffer;
  texture: WebGLTexture;
}

export interface BloomTargets {
  width: number;
  height: number;
  blurWidth: number;
  blurHeight: number;
  format: "rgba16f" | "rgba8";
  drawFramebuffer: WebGLFramebuffer;
  scene: ColorTarget;
  bloomSource: WebGLTexture;
  horizontal: ColorTarget;
  vertical: ColorTarget;
  dispose(): void;
}

export function allocateBloomTargets(gl: WebGL2RenderingContext, width: number, height: number): BloomTargets {
  const { antialias } = gl.getContextAttributes() ?? {};
  if (gl.getExtension("EXT_color_buffer_float")) {
    const targets = createTargets(gl, width, height, "rgba16f", Boolean(antialias));
    if (targets) return targets;
  }
  const targets = createTargets(gl, width, height, "rgba8", Boolean(antialias));
  if (targets) return targets;
  throw new Error("WebGL2 could not allocate preview render targets.");
}

function createTargets(
  gl: WebGL2RenderingContext,
  width: number,
  height: number,
  format: BloomTargets["format"],
  antialias: boolean,
): BloomTargets | null {
  const storageFormat = format === "rgba16f" ? gl.RGBA16F : gl.RGBA8;
  const textures: WebGLTexture[] = [];
  const framebuffers: WebGLFramebuffer[] = [];
  const renderbuffers: WebGLRenderbuffer[] = [];

  const dispose = () => {
    for (const framebuffer of framebuffers.splice(0)) gl.deleteFramebuffer(framebuffer);
    for (const texture of textures.splice(0)) gl.deleteTexture(texture);
    for (const renderbuffer of renderbuffers.splice(0)) gl.deleteRenderbuffer(renderbuffer);
  };

  const createFramebuffer = () => {
    const framebuffer = gl.createFramebuffer();
    if (!framebuffer) return null;
    framebuffers.push(framebuffer);
    gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
    return framebuffer;
  };

  const attachTexture = (attachment: number, width: number, height: number, filter: number) => {
    const texture = gl.createTexture();
    if (!texture) return null;
    textures.push(texture);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texStorage2D(gl.TEXTURE_2D, 1, storageFormat, width, height);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, attachment, gl.TEXTURE_2D, texture, 0);
    return texture;
  };

  const attachRenderbuffer = (attachment: number, internalFormat: number, samples: number) => {
    const renderbuffer = gl.createRenderbuffer();
    if (!renderbuffer) return false;
    renderbuffers.push(renderbuffer);
    gl.bindRenderbuffer(gl.RENDERBUFFER, renderbuffer);
    if (samples > 0) {
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, internalFormat, width, height);
    } else {
      gl.renderbufferStorage(gl.RENDERBUFFER, internalFormat, width, height);
    }
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, attachment, gl.RENDERBUFFER, renderbuffer);
    return true;
  };

  const isComplete = () => gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
  const colorAttachments = [gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1];
  const createBlurTarget = (width: number, height: number): ColorTarget | null => {
    const framebuffer = createFramebuffer();
    if (!framebuffer) return null;
    const texture = attachTexture(gl.COLOR_ATTACHMENT0, width, height, gl.LINEAR);
    return texture && isComplete() ? { framebuffer, texture } : null;
  };

  let complete = false;
  try {
    const framebuffer = createFramebuffer();
    if (!framebuffer) return null;
    const texture = attachTexture(gl.COLOR_ATTACHMENT0, width, height, gl.NEAREST);
    const bloomSource = attachTexture(gl.COLOR_ATTACHMENT1, width, height, gl.LINEAR);
    if (!texture || !bloomSource) return null;
    gl.drawBuffers(colorAttachments);

    const samples = antialias ? commonSamples(gl, storageFormat) : 0;
    let drawFramebuffer = framebuffer;
    if (samples > 0) {
      if (!isComplete()) return null;
      const multisampleFramebuffer = createFramebuffer();
      if (!multisampleFramebuffer) return null;
      for (const attachment of colorAttachments) {
        if (!attachRenderbuffer(attachment, storageFormat, samples)) return null;
      }
      gl.drawBuffers(colorAttachments);
      drawFramebuffer = multisampleFramebuffer;
    }
    if (!attachRenderbuffer(gl.DEPTH_ATTACHMENT, gl.DEPTH_COMPONENT24, samples) || !isComplete()) return null;

    const blurWidth = Math.ceil(width / 2);
    const blurHeight = Math.ceil(height / 2);
    const horizontal = createBlurTarget(blurWidth, blurHeight);
    const vertical = createBlurTarget(blurWidth, blurHeight);
    if (!horizontal || !vertical) return null;

    complete = true;
    return { width, height, blurWidth, blurHeight, format, drawFramebuffer,
      scene: { framebuffer, texture }, bloomSource, horizontal, vertical, dispose };
  } finally {
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.bindRenderbuffer(gl.RENDERBUFFER, null);
    gl.bindTexture(gl.TEXTURE_2D, null);
    if (!complete) dispose();
  }
}

function commonSamples(gl: WebGL2RenderingContext, colorFormat: number): number {
  const depth: Int32Array = gl.getInternalformatParameter(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, gl.SAMPLES);
  const color: Int32Array = gl.getInternalformatParameter(gl.RENDERBUFFER, colorFormat, gl.SAMPLES);
  return color.find(samples => samples <= 4 && depth.includes(samples)) ?? 0;
}
