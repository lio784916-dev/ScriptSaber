import type { MeshSurface, RenderHand, RenderScene, RgbSrgb, SceneMesh, Vector3 } from "./protocol";
import {
  buildModelMatrices,
  buildViewBasis,
  composeHandRotation,
  createDefaultPreviewView,
  extractDynamicFrame,
  geometryCacheKey,
  handRotationBasis,
  transformByBasis,
  type HandDynamicState,
  type PreviewDynamicFrame,
  type PreviewStats,
  type PreviewViewState,
  type StaticBounds,
} from "./preview-state";
import {
  SURFACE_FRAGMENT_SHADER_SKELETON,
  SURFACE_VERTEX_SHADER,
  packSurfaceUniforms,
} from "./surface-shader";

export type { RenderScene } from "./protocol";

const floatsPerVertex = 8;

interface StaticGpuMesh {
  vao: WebGLVertexArrayObject;
  vbo: WebGLBuffer;
  ibo: WebGLBuffer;
  indexCount: number;
  creationStop: number;
  name: string;
  positionsM: readonly Vector3[];
  baseColorSrgb: RgbSrgb;
  emission: number;
  surface: MeshSurface | null;
}

interface UniformLocations {
  modelToView: WebGLUniformLocation;
  normalToUnityView: WebGLUniformLocation;
  frameCenter: WebGLUniformLocation;
  frameScale: WebGLUniformLocation;
  frameDepth: WebGLUniformLocation;
  fit: WebGLUniformLocation;
  zoom: WebGLUniformLocation;
  baseColorSrgb: WebGLUniformLocation;
}

export class WebGlPreview {
  private readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly uniforms: UniformLocations;
  private readonly resizeObserver: ResizeObserver;

  private cachedKey: string | null = null;
  private staticHands: { left: StaticGpuMesh[]; right: StaticGpuMesh[] } = {
    left: [],
    right: [],
  };
  private referenceBounds: StaticBounds | null = null;
  private dynamicFrame: PreviewDynamicFrame | null = null;
  private view: PreviewViewState = createDefaultPreviewView();

  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2");
    if (!gl) throw new Error("This browser could not start WebGL2.");

    const program = createProgram(gl, SURFACE_VERTEX_SHADER, SURFACE_FRAGMENT_SHADER_SKELETON);
    try {
      this.uniforms = resolveUniforms(gl, program);
    } catch (error) {
      gl.deleteProgram(program);
      throw error;
    }

    this.gl = gl;
    this.program = program;
    gl.enable(gl.DEPTH_TEST);
    gl.clearColor(0, 0, 0, 0);

    this.resizeObserver = new ResizeObserver(() => this.draw());
    this.resizeObserver.observe(canvas);
  }

  setScene(scene: RenderScene): PreviewStats {
    const key = geometryCacheKey(scene);
    const geometryChanged = key !== this.cachedKey;
    if (geometryChanged) {
      this.releaseStaticMeshes();
      this.staticHands = {
        left: this.uploadHandMeshes(scene.hands.left),
        right: this.uploadHandMeshes(scene.hands.right),
      };
      this.cachedKey = key;
    }

    const frame = extractDynamicFrame(scene, this.view);
    this.dynamicFrame = frame;

    if (geometryChanged || this.referenceBounds === null) {
      this.referenceBounds = this.computeReferenceBounds(frame);
    }

    this.draw();
    return this.computeStats(frame);
  }

  setDynamicFrame(frame: PreviewDynamicFrame): PreviewStats {
    this.view = frame.view;
    this.dynamicFrame = frame;
    if (this.referenceBounds === null) {
      this.referenceBounds = this.computeReferenceBounds(frame);
    }
    this.draw();
    return this.computeStats(frame);
  }

  setViewState(view: PreviewViewState) {
    this.view = view;
    if (this.dynamicFrame) {
      this.dynamicFrame = { ...this.dynamicFrame, view };
    }
    this.draw();
  }

  getViewState(): PreviewViewState {
    return this.view;
  }

  resetView(): PreviewViewState {
    this.view = createDefaultPreviewView();
    if (this.dynamicFrame) {
      this.dynamicFrame = { ...this.dynamicFrame, view: this.view };
      this.referenceBounds = this.computeReferenceBounds(this.dynamicFrame);
    } else {
      this.referenceBounds = null;
    }
    this.draw();
    return this.view;
  }

  clear() {
    this.cachedKey = null;
    this.releaseStaticMeshes();
    this.referenceBounds = null;
    this.dynamicFrame = null;
    this.draw();
  }

  dispose() {
    this.resizeObserver.disconnect();
    this.releaseStaticMeshes();
    this.gl.deleteProgram(this.program);
  }

  private uploadHandMeshes(hand: RenderHand): StaticGpuMesh[] {
    return hand.meshes
      .filter((mesh) => mesh.indices.length > 0 && mesh.positionsM.length > 0)
      .map((mesh) => this.uploadMesh(mesh));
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
      name: mesh.name,
      positionsM: mesh.positionsM,
      baseColorSrgb: mesh.baseColorSrgb,
      emission: mesh.emission,
      surface: mesh.surface,
    };
  }

  private releaseStaticMeshes() {
    const { gl } = this;
    for (const mesh of [...this.staticHands.left, ...this.staticHands.right]) {
      gl.deleteVertexArray(mesh.vao);
      gl.deleteBuffer(mesh.vbo);
      gl.deleteBuffer(mesh.ibo);
    }
    this.staticHands = { left: [], right: [] };
  }

  private computeStats(frame: PreviewDynamicFrame): PreviewStats {
    const pairs: readonly [readonly StaticGpuMesh[], HandDynamicState][] = [
      [this.staticHands.left, frame.hands.left],
      [this.staticHands.right, frame.hands.right],
    ];
    let sabers = 0;
    let meshes = 0;
    let triangles = 0;
    for (const [staticMeshes, handState] of pairs) {
      if (!handState.pose.visible || staticMeshes.length === 0) continue;
      sabers += 1;
      meshes += staticMeshes.length;
      for (const mesh of staticMeshes) {
        triangles += mesh.indexCount / 3;
      }
    }
    return { sabers, meshes, triangles };
  }

  private computeReferenceBounds(frame: PreviewDynamicFrame): StaticBounds | null {
    const basis = buildViewBasis(this.view.baseAzimuthDeg, 0);
    const pairs: readonly [readonly StaticGpuMesh[], HandDynamicState][] = [
      [this.staticHands.left, frame.hands.left],
      [this.staticHands.right, frame.hands.right],
    ];
    const min = [Infinity, Infinity, Infinity];
    const max = [-Infinity, -Infinity, -Infinity];
    let hasVertices = false;

    for (const [meshes, handState] of pairs) {
      if (!handState.pose.visible || meshes.length === 0) continue;
      const handBasis = handRotationBasis(handState.pose.rotationDeg);
      const pos = handState.pose.positionM;
      for (const mesh of meshes) {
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
    const depth = max[2] - min[2];
    const center: Vector3 = [
      (min[0] + max[0]) / 2,
      (min[1] + max[1]) / 2,
      (min[2] + max[2]) / 2,
    ];
    const scale = Math.max(width, height) || 1;
    return { center, width, height, depth, scale };
  }

  private draw() {
    const { gl, canvas } = this;
    if (gl.isContextLost()) return;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    const width = Math.max(1, Math.round(canvas.clientWidth * ratio));
    const height = Math.max(1, Math.round(canvas.clientHeight * ratio));
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const frame = this.dynamicFrame;
    const bounds = this.referenceBounds;
    if (!frame || !bounds) {
      canvas.dataset.renderState = "empty";
      return;
    }

    const pairs: readonly [readonly StaticGpuMesh[], HandDynamicState][] = [
      [this.staticHands.left, frame.hands.left],
      [this.staticHands.right, frame.hands.right],
    ];
    const visiblePairs = pairs.filter(
      ([meshes, handState]) => handState.pose.visible && meshes.length > 0,
    );
    if (visiblePairs.length === 0) {
      canvas.dataset.renderState = "empty";
      return;
    }

    const fitWidth = Math.max(bounds.width / bounds.scale, Number.EPSILON);
    const fitHeight = Math.max(bounds.height / bounds.scale, Number.EPSILON);
    const pixelsPerUnit = Math.min((width * 0.82) / fitWidth, (height * 0.76) / fitHeight);
    const viewBasis = buildViewBasis(this.view.baseAzimuthDeg, this.view.pitchDeg);
    const isAtRest = this.view.pitchDeg === 0 && this.view.localSpinDeg === 0;
    const frameDepth = isAtRest
      ? bounds.depth || 1
      : Math.max(bounds.depth, bounds.scale * 2.2, 1e-3);

    gl.useProgram(this.program);
    gl.uniform3f(this.uniforms.frameCenter, bounds.center[0], bounds.center[1], bounds.center[2]);
    gl.uniform1f(this.uniforms.frameScale, bounds.scale);
    gl.uniform1f(this.uniforms.frameDepth, frameDepth);
    gl.uniform2f(this.uniforms.fit, (2 * pixelsPerUnit) / width, (2 * pixelsPerUnit) / height);
    gl.uniform1f(this.uniforms.zoom, this.view.zoom);

    for (const [meshes, handState] of visiblePairs) {
      const handBasis = composeHandRotation(handState.pose.rotationDeg, this.view.localSpinDeg);
      const { modelToView, normalToUnityView } = buildModelMatrices(
        viewBasis,
        handBasis,
        handState.pose.positionM,
      );
      gl.uniformMatrix4fv(this.uniforms.modelToView, false, modelToView);
      gl.uniformMatrix3fv(this.uniforms.normalToUnityView, false, normalToUnityView);

      for (const mesh of meshes) {
        const effectiveColor = handState.partColorsSrgb.get(mesh.creationStop) ?? mesh.baseColorSrgb;
        const surfacePack = packSurfaceUniforms(effectiveColor, mesh.emission, mesh.surface);
        gl.uniform3f(
          this.uniforms.baseColorSrgb,
          surfacePack.baseColorSrgb[0],
          surfacePack.baseColorSrgb[1],
          surfacePack.baseColorSrgb[2],
        );
        gl.bindVertexArray(mesh.vao);
        gl.drawElements(gl.TRIANGLES, mesh.indexCount, gl.UNSIGNED_INT, 0);
      }
    }

    gl.bindVertexArray(null);
    canvas.dataset.renderState = "drawn";
  }
}

function resolveUniforms(gl: WebGL2RenderingContext, program: WebGLProgram): UniformLocations {
  const get = (name: string): WebGLUniformLocation => {
    const location = gl.getUniformLocation(program, name);
    if (!location) {
      throw new Error(`WebGL2 could not locate uniform ${name}.`);
    }
    return location;
  };
  return {
    modelToView: get("uModelToView"),
    normalToUnityView: get("uNormalToUnityView"),
    frameCenter: get("uFrameCenter"),
    frameScale: get("uFrameScale"),
    frameDepth: get("uFrameDepth"),
    fit: get("uFit"),
    zoom: get("uZoom"),
    baseColorSrgb: get("uBaseColorSrgb"),
  };
}

function createProgram(
  gl: WebGL2RenderingContext,
  vertexSource: string,
  fragmentSource: string,
): WebGLProgram {
  const program = gl.createProgram();
  if (!program) throw new Error("WebGL2 could not create a shader program.");
  try {
    for (const [kind, source] of [
      [gl.VERTEX_SHADER, vertexSource],
      [gl.FRAGMENT_SHADER, fragmentSource],
    ] as const) {
      const shader = gl.createShader(kind);
      if (!shader) throw new Error("WebGL2 could not create a preview shader.");
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        const detail = gl.getShaderInfoLog(shader);
        gl.deleteShader(shader);
        throw new Error(`Preview shader compilation failed. ${detail ?? ""}`);
      }
      gl.attachShader(program, shader);
      gl.deleteShader(shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      throw new Error(`Preview shader linking failed. ${gl.getProgramInfoLog(program) ?? ""}`);
    }
    return program;
  } catch (error) {
    gl.deleteProgram(program);
    throw error;
  }
}
