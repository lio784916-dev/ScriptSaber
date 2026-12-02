import { BloomPipeline } from "./bloom";
import type { CameraState, RenderHand, RenderScene, RgbSrgb, SceneMesh, Vector3 } from "./protocol";
import {
  applyDragDelta,
  applyZoomWheel,
  buildCameraBasis,
  buildModelMatrices,
  buildViewBasis,
  composeHandRotation,
  createDefaultPreviewView,
  depthToClip,
  extractDynamicFrame,
  geometryCacheKey,
  handRotationBasis,
  projectDepthBounds,
  relativePosition,
  transformByBasis,
  transformFromBasis,
  type LocalBounds,
  type PreviewDynamicFrame,
  type PreviewStats,
  type PreviewViewState,
  type StaticBounds,
} from "./preview-state";
import {
  SURFACE_FRAGMENT_SHADER,
  SURFACE_VERTEX_SHADER,
  applyEmissionLinear,
  bloomAlpha,
  packSurfaceUniforms,
  type SurfaceUniformPack,
} from "./surface-shader";
import { createProgram, uniformLocation } from "./webgl-program";
import { TrailRenderer } from "./trail";

export type { RenderScene } from "./protocol";

const floatsPerVertex = 8;
const hands = ["left", "right"] as const;

interface StaticGpuMesh {
  vao: WebGLVertexArrayObject;
  vbo: WebGLBuffer;
  ibo: WebGLBuffer;
  indexCount: number;
  creationStop: number;
  positionsM: readonly Vector3[];
  localBounds: LocalBounds;
  baseColorSource: SceneMesh["baseColorSource"];
  material: SurfaceUniformPack;
}

interface UniformLocations {
  modelToView: WebGLUniformLocation;
  normalToUnityView: WebGLUniformLocation;
  depthToClip: WebGLUniformLocation;
  frameScale: WebGLUniformLocation;
  fit: WebGLUniformLocation;
  zoom: WebGLUniformLocation;
  baseColorLinear: WebGLUniformLocation;
  baseColorSrgb: WebGLUniformLocation;
  emission: WebGLUniformLocation;
  bloomAlpha: WebGLUniformLocation;
  packedSrgb: WebGLUniformLocation;
  hasSurface: WebGLUniformLocation;
  stripeParams: WebGLUniformLocation;
  stripeColorALinear: WebGLUniformLocation;
  stripeColorBLinear: WebGLUniformLocation;
  noiseColorParams: WebGLUniformLocation;
  noiseColorSeed: WebGLUniformLocation;
  noiseNormalParams: WebGLUniformLocation;
  noiseNormalSeed: WebGLUniformLocation;
  matcapEnabled: WebGLUniformLocation;
  matcapColorLinear: WebGLUniformLocation;
  matcapLight0: WebGLUniformLocation;
  matcapLight0ColorLinear: WebGLUniformLocation;
  matcapLight1: WebGLUniformLocation;
  matcapLight1ColorLinear: WebGLUniformLocation;
  matcapLightIntensities: WebGLUniformLocation;
}

export class WebGlPreview {
  private readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly uniforms: UniformLocations;
  private readonly bloom: BloomPipeline;
  private readonly trail: TrailRenderer;
  private readonly resizeObserver: ResizeObserver;
  private readonly inputListeners = new AbortController();

  private cachedKey: string | null = null;
  private staticHands: { left: StaticGpuMesh[]; right: StaticGpuMesh[] } = {
    left: [],
    right: [],
  };
  private referenceBounds: StaticBounds | null = null;
  private dynamicFrame: PreviewDynamicFrame | null = null;
  private view: PreviewViewState = createDefaultPreviewView();
  private camera: CameraState | null = null;
  private drag: { pointerId: number; x: number; y: number } | null = null;
  private inputLocked = false;
  private drawRequest: number | null = null;
  private disposed = false;

  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2");
    if (!gl) throw new Error("This browser could not start WebGL2.");

    const program = createProgram(gl, SURFACE_VERTEX_SHADER, SURFACE_FRAGMENT_SHADER);
    let bloom: BloomPipeline | null = null;
    try {
      this.uniforms = resolveUniforms(gl, program);
      bloom = new BloomPipeline(gl);
      this.trail = new TrailRenderer(gl);
    } catch (error) {
      bloom?.dispose();
      gl.deleteProgram(program);
      throw error;
    }

    this.gl = gl;
    this.program = program;
    this.bloom = bloom;
    gl.clearColor(0, 0, 0, 0);

    this.resizeObserver = new ResizeObserver(() => this.requestDraw());
    this.resizeObserver.observe(canvas);
    this.bindCanvasInput();
    canvas.addEventListener("webglcontextlost", () => this.dispose(), { signal: this.inputListeners.signal });
  }

  setScene(scene: RenderScene): PreviewStats {
    if (this.disposed) return { sabers: 0, meshes: 0, triangles: 0 };
    const key = geometryCacheKey(scene);
    if (key !== this.cachedKey) {
      const next: typeof this.staticHands = { left: [], right: [] };
      try {
        this.uploadHandMeshes(scene.hands.left, next.left);
        this.uploadHandMeshes(scene.hands.right, next.right);
      } catch (error) {
        this.releaseStaticMeshes(next);
        throw error;
      }
      this.releaseStaticMeshes(this.staticHands);
      this.staticHands = next;
      this.cachedKey = key;
    }

    return this.setDynamicFrame(extractDynamicFrame(scene, this.view));
  }

  setDynamicFrame(frame: PreviewDynamicFrame): PreviewStats {
    this.view = frame.view;
    this.dynamicFrame = frame;
    this.draw();
    return this.computeStats(frame);
  }

  setViewState(view: PreviewViewState) {
    this.view = view;
    if (this.dynamicFrame) {
      this.dynamicFrame = { ...this.dynamicFrame, view };
    }
    this.requestDraw();
  }

  getViewState(): PreviewViewState {
    return this.view;
  }

  setCamera(camera: CameraState | null): void {
    this.camera = camera;
    this.referenceBounds = null;
    this.setViewState(createDefaultPreviewView());
  }

  hasActiveDrag(): boolean {
    return this.drag !== null;
  }

  setInputLocked(locked: boolean): void {
    this.inputLocked = locked;
  }

  resetView(): PreviewViewState {
    this.referenceBounds = null;
    this.setViewState(createDefaultPreviewView());
    this.draw();
    return this.view;
  }

  async capturePng(): Promise<Blob> {
    const { canvas, gl } = this;
    if (this.disposed || gl.isContextLost()) {
      throw new Error("The WebGL2 preview is unavailable.");
    }
    if (canvas.closest("[hidden]") || canvas.clientWidth === 0 || canvas.clientHeight === 0) {
      throw new Error("Switch the preview to 3D or Split, then reopen AI / Share.");
    }
    const stage = canvas.closest(".preview-stage");
    if (!stage || !this.draw()) {
      throw new Error("Show a 3D preview with a visible saber before capturing an image.");
    }

    const snapshot = document.createElement("canvas");
    snapshot.width = gl.drawingBufferWidth;
    snapshot.height = gl.drawingBufferHeight;
    const context = snapshot.getContext("2d", { alpha: false });
    if (!context) throw new Error("The preview image could not be created.");
    paintBackdrop(context, stage, canvas.getBoundingClientRect());
    // Copy while the draw from this task is still in the WebGL drawing buffer.
    context.drawImage(canvas, 0, 0);
    if (gl.isContextLost()) throw new Error("The WebGL2 preview is unavailable.");
    return new Promise((resolve, reject) => {
      snapshot.toBlob(blob => {
        if (blob) resolve(blob);
        else reject(new Error("The preview image could not be encoded as PNG."));
      }, "image/png");
    });
  }

  clear() {
    this.cachedKey = null;
    this.releaseStaticMeshes(this.staticHands);
    this.staticHands = { left: [], right: [] };
    this.dynamicFrame = null;
    this.draw();
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    this.resizeObserver.disconnect();
    this.inputListeners.abort();
    this.endDrag();
    this.cancelDrawRequest();
    this.clear();
    this.gl.useProgram(null);
    this.bloom.dispose();
    this.trail.dispose();
    this.gl.deleteProgram(this.program);
  }

  private bindCanvasInput() {
    const { canvas } = this;
    const { signal } = this.inputListeners;
    canvas.addEventListener("pointerdown", (event) => {
      if (this.inputLocked || this.drag || !event.isPrimary || event.button !== 0) return;
      canvas.setPointerCapture(event.pointerId);
      this.drag = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
      canvas.dataset.dragging = "true";
    }, { signal });
    canvas.addEventListener("pointermove", (event) => {
      const drag = this.drag;
      if (!drag || drag.pointerId !== event.pointerId) return;
      this.setViewState(applyDragDelta(this.view, event.clientX - drag.x, event.clientY - drag.y));
      drag.x = event.clientX;
      drag.y = event.clientY;
    }, { signal });
    const endDrag = (event: PointerEvent) => {
      if (this.drag?.pointerId === event.pointerId) this.endDrag();
    };
    canvas.addEventListener("pointerup", endDrag, { signal });
    canvas.addEventListener("pointercancel", endDrag, { signal });
    canvas.addEventListener("lostpointercapture", endDrag, { signal });
    canvas.addEventListener("wheel", (event) => {
      event.preventDefault();
      if (this.inputLocked) return;
      const deltaMode = event.deltaMode;
      const units = deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 :
        deltaMode === WheelEvent.DOM_DELTA_PAGE ? canvas.clientHeight : 1;
      this.setViewState(applyZoomWheel(this.view, event.deltaY * units));
    }, { passive: false, signal });
  }

  private endDrag() {
    const drag = this.drag;
    if (!drag) return;
    this.drag = null;
    delete this.canvas.dataset.dragging;
    if (this.canvas.hasPointerCapture(drag.pointerId)) this.canvas.releasePointerCapture(drag.pointerId);
  }

  private requestDraw() {
    if (this.disposed) return;
    this.drawRequest ??= requestAnimationFrame(() => {
      this.drawRequest = null;
      this.draw();
    });
  }

  private cancelDrawRequest() {
    if (this.drawRequest === null) return;
    cancelAnimationFrame(this.drawRequest);
    this.drawRequest = null;
  }

  private uploadHandMeshes(hand: RenderHand, destination: StaticGpuMesh[]) {
    for (const mesh of hand.meshes) {
      if (mesh.indices.length > 0 && mesh.positionsM.length > 0) {
        destination.push(this.uploadMesh(mesh));
      }
    }
  }

  private uploadMesh(mesh: SceneMesh): StaticGpuMesh {
    const { gl } = this;
    const vao = gl.createVertexArray();
    const vbo = gl.createBuffer();
    const ibo = gl.createBuffer();
    if (!vao || !vbo || !ibo) {
      if (vao) gl.deleteVertexArray(vao);
      if (vbo) gl.deleteBuffer(vbo);
      if (ibo) gl.deleteBuffer(ibo);
      throw new Error("WebGL2 could not allocate mesh buffers.");
    }

    const vertexCount = mesh.positionsM.length;
    const vertices = new Float32Array(vertexCount * floatsPerVertex);
    const min: [number, number, number] = [Infinity, Infinity, Infinity];
    const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
    for (let i = 0; i < vertexCount; i++) {
      const offset = i * floatsPerVertex;
      const pos = mesh.positionsM[i];
      const norm = mesh.normals[i] ?? [0, 0, 1];
      const uv = mesh.uvs[i] ?? [0, 0];
      vertices[offset] = pos[0];
      vertices[offset + 1] = pos[1];
      vertices[offset + 2] = pos[2];
      vertices[offset + 3] = norm[0];
      vertices[offset + 4] = norm[1];
      vertices[offset + 5] = norm[2];
      vertices[offset + 6] = uv[0];
      vertices[offset + 7] = uv[1];
      for (let axis = 0; axis < 3; axis++) {
        min[axis] = Math.min(min[axis], vertices[offset + axis]);
        max[axis] = Math.max(max[axis], vertices[offset + axis]);
      }
    }
    const indices = new Uint32Array(mesh.indices);

    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);

    const stride = floatsPerVertex * Float32Array.BYTES_PER_ELEMENT;
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, stride, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, stride, 12);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 2, gl.FLOAT, false, stride, 24);
    gl.bindVertexArray(null);

    return {
      vao,
      vbo,
      ibo,
      indexCount: indices.length,
      creationStop: mesh.creationStop,
      positionsM: mesh.positionsM,
      localBounds: { min, max },
      baseColorSource: mesh.baseColorSource,
      material: packSurfaceUniforms(mesh.baseColorSrgb, mesh.emission, mesh.surface),
    };
  }

  private releaseStaticMeshes(meshes: typeof this.staticHands) {
    const { gl } = this;
    for (const side of hands) {
      for (const mesh of meshes[side]) {
        gl.deleteVertexArray(mesh.vao);
        gl.deleteBuffer(mesh.vbo);
        gl.deleteBuffer(mesh.ibo);
      }
    }
  }

  private computeStats(frame: PreviewDynamicFrame): PreviewStats {
    let sabers = 0;
    let meshes = 0;
    let triangles = 0;
    for (const side of hands) {
      const staticMeshes = this.staticHands[side];
      if (!frame.hands[side].pose.visible || staticMeshes.length === 0) continue;
      sabers += 1;
      meshes += staticMeshes.length;
      for (const mesh of staticMeshes) {
        triangles += mesh.indexCount / 3;
      }
    }
    return { sabers, meshes, triangles };
  }

  private computeReferenceBounds(frame: PreviewDynamicFrame, anchorWorldM: Vector3): StaticBounds | null {
    const basis = buildViewBasis(frame.view.baseAzimuthDeg, 0);
    const min = [Infinity, Infinity, Infinity];
    const max = [-Infinity, -Infinity, -Infinity];
    let hasVertices = false;

    for (const side of hands) {
      const { pose } = frame.hands[side];
      if (!pose.visible) continue;
      const handBasis = handRotationBasis(pose.rotationDeg);
      const pos = relativePosition(pose.positionM, anchorWorldM);
      for (const mesh of this.staticHands[side]) {
        for (const local of mesh.positionsM) {
          const rotated = transformByBasis(handBasis, local);
          const view = transformByBasis(basis, [
            rotated[0] + pos[0],
            rotated[1] + pos[1],
            rotated[2] + pos[2],
          ]);
          for (let axis = 0; axis < 3; axis++) {
            min[axis] = Math.min(min[axis], view[axis]);
            max[axis] = Math.max(max[axis], view[axis]);
          }
          hasVertices = true;
        }
      }
    }

    if (!hasVertices) return null;
    const width = max[0] - min[0];
    const height = max[1] - min[1];
    const offsetM = transformFromBasis(basis, [
      (min[0] + max[0]) / 2,
      (min[1] + max[1]) / 2,
      (min[2] + max[2]) / 2,
    ]);
    const scale = Math.max(width, height) || 1;
    return { pivot: { anchorWorldM, offsetM }, width, height, scale };
  }

  private draw(): boolean {
    this.cancelDrawRequest();
    const { gl, canvas } = this;
    if (this.disposed || gl.isContextLost()) return false;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    const cssWidth = canvas.clientWidth;
    const cssHeight = canvas.clientHeight;
    const canvasWidth = Math.max(1, Math.round(cssWidth * ratio));
    const canvasHeight = Math.max(1, Math.round(cssHeight * ratio));
    if (canvas.width !== canvasWidth) canvas.width = canvasWidth;
    if (canvas.height !== canvasHeight) canvas.height = canvasHeight;
    const width = gl.drawingBufferWidth;
    const height = gl.drawingBufferHeight;
    this.bloom.resize(width, height);

    const frame = this.dynamicFrame;
    const visibleHands = hands.flatMap((side) => {
      const hand = frame?.hands[side];
      const meshes = this.staticHands[side];
      if (!hand?.pose.visible || meshes.length === 0) return [];
      return [{ meshes, hand }];
    });
    if (!frame || cssWidth === 0 || cssHeight === 0 || visibleHands.length === 0) {
      gl.viewport(0, 0, width, height);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      canvas.dataset.renderState = "empty";
      return false;
    }

    const camera = this.camera;
    let pivot: StaticBounds["pivot"];
    let frameScale: number;
    let pixelsPerUnit: number;
    if (camera) {
      pivot = { anchorWorldM: camera.targetM, offsetM: [0, 0, 0] };
      frameScale = 1;
      pixelsPerUnit = (Math.min(width, height) * 0.76) / camera.distanceM;
    } else {
      // Fit only the first visible model or the one present when Reset is pressed.
      const fitted = this.referenceBounds ??= this.computeReferenceBounds(frame, visibleHands[0].hand.pose.positionM);
      if (!fitted) return false;
      pivot = fitted.pivot;
      frameScale = fitted.scale;
      const fitWidth = Math.max(fitted.width / frameScale, Number.EPSILON);
      const fitHeight = Math.max(fitted.height / frameScale, Number.EPSILON);
      pixelsPerUnit = Math.min((width * 0.82) / fitWidth, (height * 0.76) / fitHeight);
    }

    const viewBasis = camera ? buildCameraBasis(camera, this.view.pitchDeg)
      : buildViewBasis(this.view.baseAzimuthDeg, this.view.pitchDeg);
    const projectedHands = visibleHands.map(({ meshes, hand }) => {
      const handBasis = composeHandRotation(hand.pose.rotationDeg, this.view.localSpinDeg);
      const matrices = buildModelMatrices(viewBasis, handBasis, hand.pose.positionM, pivot);
      return { meshes, hand, ...matrices };
    });
    let near = Infinity;
    let far = -Infinity;
    for (const { meshes, modelToView } of projectedHands) {
      for (const mesh of meshes) {
        const [meshNear, meshFar] = projectDepthBounds(mesh.localBounds, modelToView);
        near = Math.min(near, meshNear);
        far = Math.max(far, meshFar);
      }
    }

    const trailHands = hands.flatMap((side) => {
      const hand = frame.hands[side];
      return hand.pose.visible && hand.trails.length > 0 ? [hand] : [];
    });
    let trailModelToView: Float32Array | null = null;
    if (trailHands.length > 0) {
      // Trail samples are already in preview space, so only the view and pivot apply.
      trailModelToView = buildModelMatrices(
        viewBasis, handRotationBasis([0, 0, 0]), [0, 0, 0], pivot,
      ).modelToView;
      for (const hand of trailHands) {
        for (const trail of hand.trails) {
          const points = trail.kind === "line" ? trail.centerM : [...trail.bottomM, ...trail.topM];
          for (const [x, y, z] of points) {
            const depth = trailModelToView[2] * x + trailModelToView[6] * y
              + trailModelToView[10] * z + trailModelToView[14];
            near = Math.min(near, depth);
            far = Math.max(far, depth);
          }
        }
      }
    }

    const targets = this.bloom.beginScene(width, height);
    gl.useProgram(this.program);
    gl.uniform1i(this.uniforms.packedSrgb, Number(targets.format === "rgba8"));
    gl.uniform1f(this.uniforms.frameScale, frameScale);
    gl.uniform2f(this.uniforms.fit, (2 * pixelsPerUnit) / width, (2 * pixelsPerUnit) / height);
    gl.uniform1f(this.uniforms.zoom, this.view.zoom);

    let hasBloom = false;
    for (const { meshes, hand, modelToView, normalToUnityView } of projectedHands) {
      gl.uniformMatrix4fv(this.uniforms.modelToView, false, modelToView);
      gl.uniformMatrix3fv(this.uniforms.normalToUnityView, false, normalToUnityView);
      gl.uniform4fv(this.uniforms.depthToClip, depthToClip(modelToView, near, far));

      for (const mesh of meshes) {
        const color = hand.frameColorsSrgb.get(mesh.creationStop) ?? null;
        const alpha = bloomAlpha(mesh.baseColorSource, color, mesh.material.emission);
        gl.uniform1f(this.uniforms.bloomAlpha, alpha);
        hasBloom ||= alpha > 0;
        this.setMaterialUniforms(mesh.material, color);
        gl.bindVertexArray(mesh.vao);
        gl.drawElements(gl.TRIANGLES, mesh.indexCount, gl.UNSIGNED_INT, 0);
      }
    }

    const fit: [number, number] = [(2 * pixelsPerUnit) / width, (2 * pixelsPerUnit) / height];
    if (trailModelToView) {
      const trailBlooms = this.trail.draw(trailHands.flatMap(hand => hand.trails), {
        modelToView: trailModelToView,
        frameScale,
        fit,
        zoom: this.view.zoom,
        depthToClip: depthToClip(trailModelToView, near, far),
        viewDirection: viewBasis[2],
        packedSrgb: targets.format === "rgba8",
      });
      hasBloom = hasBloom || trailBlooms;
    }

    this.bloom.finishScene(targets, hasBloom);
    canvas.dataset.renderState = "drawn";
    return true;
  }

  private setMaterialUniforms(material: SurfaceUniformPack, color: RgbSrgb | null) {
    const { gl, uniforms } = this;
    gl.uniform1i(uniforms.hasSurface, Number(material.hasSurface));
    if (!material.hasSurface) {
      const [red, green, blue] = color
        ? [color[0] / 255, color[1] / 255, color[2] / 255]
        : material.baseColorSrgb;
      gl.uniform3f(uniforms.baseColorSrgb, red, green, blue);
      gl.uniform1f(uniforms.emission, material.emission);
      return;
    }

    const baseColorLinear = color ? applyEmissionLinear(color, material.emission) : material.baseColorLinear;
    gl.uniform3f(uniforms.baseColorLinear, ...baseColorLinear);
    gl.uniform4f(uniforms.stripeParams, ...material.stripeParams);
    gl.uniform3f(uniforms.stripeColorALinear, ...material.stripeColorALinear);
    gl.uniform3f(uniforms.stripeColorBLinear, ...material.stripeColorBLinear);
    gl.uniform4f(uniforms.noiseColorParams, ...material.noiseColorParams);
    gl.uniform1ui(uniforms.noiseColorSeed, material.noiseColorSeed);
    gl.uniform4f(uniforms.noiseNormalParams, ...material.noiseNormalParams);
    gl.uniform1ui(uniforms.noiseNormalSeed, material.noiseNormalSeed);
    gl.uniform1i(uniforms.matcapEnabled, Number(material.matcapEnabled));
    gl.uniform3f(uniforms.matcapColorLinear, ...material.matcapColorLinear);
    gl.uniform4f(uniforms.matcapLight0, ...material.matcapLight0);
    gl.uniform3f(uniforms.matcapLight0ColorLinear, ...material.matcapLight0ColorLinear);
    gl.uniform4f(uniforms.matcapLight1, ...material.matcapLight1);
    gl.uniform3f(uniforms.matcapLight1ColorLinear, ...material.matcapLight1ColorLinear);
    gl.uniform4f(uniforms.matcapLightIntensities, ...material.matcapLightIntensities);
  }
}

function paintBackdrop(context: CanvasRenderingContext2D, stage: Element, crop: DOMRect): void {
  const { width, height, left, top } = stage.getBoundingClientRect();
  const style = getComputedStyle(stage);
  const grid = Number.parseFloat(style.getPropertyValue("--preview-grid-size"));
  const falloff = Number.parseFloat(style.getPropertyValue("--preview-glow-falloff")) / 100;
  const gridColor = style.getPropertyValue("--preview-grid-color");
  const scaleX = context.canvas.width / crop.width;
  const scaleY = context.canvas.height / crop.height;

  // The gradient tiles and glow are positioned in the whole stage, even in Split view.
  context.save();
  context.scale(scaleX, scaleY);
  context.translate(left - crop.left, top - crop.top);
  context.fillStyle = style.backgroundColor;
  context.fillRect(0, 0, width, height);
  context.fillStyle = gridColor;
  for (let x = ((width - grid) / 2) % grid; x < width; x += grid) {
    context.fillRect(x, 0, 1, height);
  }
  for (let y = ((height - grid) / 2) % grid; y < height; y += grid) {
    context.fillRect(0, y, width, 1);
  }

  // CSS uses a farthest-corner ellipse, with radii sqrt(2) times its half dimensions.
  const radius = falloff / Math.SQRT2;
  context.translate(width / 2, height / 2);
  context.scale(width * radius, height * radius);
  const glow = context.createRadialGradient(0, 0, 0, 0, 0, 1);
  // Keep the RGB components constant as opacity falls in Canvas2D interpolation.
  glow.addColorStop(0, style.getPropertyValue("--preview-glow-start"));
  glow.addColorStop(1, style.getPropertyValue("--preview-glow-end"));
  context.fillStyle = glow;
  const half = 0.5 / radius;
  context.fillRect(-half, -half, 2 * half, 2 * half);
  context.restore();
}

function resolveUniforms(gl: WebGL2RenderingContext, program: WebGLProgram): UniformLocations {
  const get = (name: string) => uniformLocation(gl, program, name);
  return {
    modelToView: get("uModelToView"),
    normalToUnityView: get("uNormalToUnityView"),
    depthToClip: get("uDepthToClip"),
    frameScale: get("uFrameScale"),
    fit: get("uFit"),
    zoom: get("uZoom"),
    baseColorLinear: get("uBaseColorLinear"),
    baseColorSrgb: get("uBaseColorSrgb"),
    emission: get("uEmission"),
    bloomAlpha: get("uBloomAlpha"),
    packedSrgb: get("uPackedSrgb"),
    hasSurface: get("uHasSurface"),
    stripeParams: get("uStripeParams"),
    stripeColorALinear: get("uStripeColorA"),
    stripeColorBLinear: get("uStripeColorB"),
    noiseColorParams: get("uNoiseColorParams"),
    noiseColorSeed: get("uNoiseColorSeed"),
    noiseNormalParams: get("uNoiseNormalParams"),
    noiseNormalSeed: get("uNoiseNormalSeed"),
    matcapEnabled: get("uMatCapEnabled"),
    matcapColorLinear: get("uMatCapColor"),
    matcapLight0: get("uMatCapLight0"),
    matcapLight0ColorLinear: get("uMatCapLight0Color"),
    matcapLight1: get("uMatCapLight1"),
    matcapLight1ColorLinear: get("uMatCapLight1Color"),
    matcapLightIntensities: get("uMatCapLightIntensities"),
  };
}
