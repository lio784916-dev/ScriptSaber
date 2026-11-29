type Vector3 = readonly [number, number, number];
type Basis = readonly [Vector3, Vector3, Vector3];

interface SceneMesh {
  positionsM: Vector3[];
  normals: Vector3[];
  indices: number[];
  colorSrgb: Vector3;
}

interface RenderHand {
  pose: { visible: boolean; positionM: Vector3; rotationDeg: Vector3 };
  meshes: SceneMesh[];
}

export interface RenderScene {
  source: { currentRevision: number; displayedRevision: number; stop: number; totalSteps: number; stale: boolean };
  camera: { yawDeg: number; pitchDeg: number; rollDeg: number };
  hands: { left: RenderHand; right: RenderHand };
  evaluationStopped: { line: number; column: number; message: string } | null;
}

const vertexSource = `#version 300 es
layout(location = 0) in vec3 aPosition;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec3 aColor;
uniform vec2 uFit;
out vec3 vNormal;
out vec3 vColor;

void main() {
  gl_Position = vec4(aPosition.xy * uFit, aPosition.z, 1.0);
  vNormal = aNormal;
  vColor = aColor;
}`;

const fragmentSource = `#version 300 es
precision highp float;
in vec3 vNormal;
in vec3 vColor;
out vec4 fragment;

void main() {
  vec3 normal = normalize(vNormal);
  vec3 keyDirection = normalize(vec3(-0.35, 0.65, -0.75));
  vec3 fillDirection = normalize(vec3(0.65, -0.4, -0.15));
  float key = max(dot(normal, keyDirection), 0.0);
  float fill = max(dot(normal, fillDirection), 0.0);
  float light = 0.40 + 0.61 * key + 0.22 * fill;
  fragment = vec4(clamp(vColor * light + vec3(0.05 * pow(key, 6.0)), 0.0, 1.0), 1.0);
}`;

const componentsPerVertex = 9;

export class WebGlPreview {
  private readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly fit: WebGLUniformLocation;
  private readonly vertexBuffer: WebGLBuffer;
  private readonly indexBuffer: WebGLBuffer;
  private indexCount = 0;
  private fitWidth = 1;
  private fitHeight = 1;

  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2");
    if (!gl) throw new Error("This browser could not start WebGL2.");
    const program = createProgram(gl);
    const fit = gl.getUniformLocation(program, "uFit");
    const vertexBuffer = gl.createBuffer();
    const indexBuffer = gl.createBuffer();
    if (!fit || !vertexBuffer || !indexBuffer) {
      throw new Error("WebGL2 could not allocate preview resources.");
    }
    this.gl = gl;
    this.program = program;
    this.fit = fit;
    this.vertexBuffer = vertexBuffer;
    this.indexBuffer = indexBuffer;

    gl.bindBuffer(gl.ARRAY_BUFFER, vertexBuffer);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indexBuffer);
    const stride = componentsPerVertex * Float32Array.BYTES_PER_ELEMENT;
    for (let attribute = 0; attribute < 3; attribute++) {
      gl.enableVertexAttribArray(attribute);
      gl.vertexAttribPointer(attribute, 3, gl.FLOAT, false, stride, 12 * attribute);
    }
    gl.enable(gl.DEPTH_TEST);
    gl.clearColor(0, 0, 0, 0);
    new ResizeObserver(() => this.draw()).observe(canvas);
  }

  setScene(scene: RenderScene): { sabers: number; meshes: number; triangles: number } {
    const hands = [scene.hands.left, scene.hands.right].filter(
      (hand) => hand.pose.visible && hand.meshes.some((mesh) => mesh.indices.length > 0),
    );
    const geometry = buildGeometry(hands, viewBasis(scene.camera));
    const { gl } = this;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vertexBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, geometry.vertices, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.indexBuffer);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, geometry.indices, gl.STATIC_DRAW);
    this.indexCount = geometry.indices.length;
    this.fitWidth = geometry.width;
    this.fitHeight = geometry.height;
    this.draw();
    return { sabers: hands.length, meshes: geometry.meshCount, triangles: this.indexCount / 3 };
  }

  clear() {
    this.indexCount = 0;
    this.draw();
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
    if (this.indexCount === 0) {
      canvas.dataset.renderState = "empty";
      return;
    }
    const pixelsPerUnit = Math.min((width * 0.82) / this.fitWidth, (height * 0.76) / this.fitHeight);
    gl.useProgram(this.program);
    gl.uniform2f(this.fit, (2 * pixelsPerUnit) / width, (2 * pixelsPerUnit) / height);
    gl.drawElements(gl.TRIANGLES, this.indexCount, gl.UNSIGNED_INT, 0);
    canvas.dataset.renderState = "drawn";
  }
}

function createProgram(gl: WebGL2RenderingContext): WebGLProgram {
  const program = gl.createProgram();
  if (!program) throw new Error("WebGL2 could not create a shader program.");
  try {
    for (const [kind, source] of [[gl.VERTEX_SHADER, vertexSource], [gl.FRAGMENT_SHADER, fragmentSource]] as const) {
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

function buildGeometry(hands: RenderHand[], basis: Basis) {
  const parts = hands.flatMap(({ pose, meshes }) => {
    const rotation = handRotation(pose.rotationDeg);
    return meshes.filter((mesh) => mesh.indices.length > 0).map((mesh) => ({ mesh, pose, rotation }));
  });
  const vertexCount = parts.reduce((sum, { mesh }) => sum + mesh.positionsM.length, 0);
  const indexCount = parts.reduce((sum, { mesh }) => sum + mesh.indices.length, 0);
  const vertices = new Float32Array(vertexCount * componentsPerVertex);
  const indices = new Uint32Array(indexCount);
  if (vertexCount === 0) return { vertices, indices, width: 1, height: 1, meshCount: 0 };

  // Frame the bounds before reducing the projected meter coordinates to GPU precision.
  const viewPositions = new Float64Array(vertexCount * 3);
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  let vertexIndex = 0;
  let indexOffset = 0;
  for (const { mesh, pose, rotation } of parts) {
    const color = mesh.colorSrgb.map((channel) => channel / 255);
    for (const localIndex of mesh.indices) indices[indexOffset++] = vertexIndex + localIndex;
    for (let localIndex = 0; localIndex < mesh.positionsM.length; localIndex++) {
      const [x, y, z] = transform(rotation, mesh.positionsM[localIndex]);
      const view = transform(basis, [x + pose.positionM[0], y + pose.positionM[1], z + pose.positionM[2]]);
      const normal = transform(basis, transform(rotation, mesh.normals[localIndex]));
      for (let axis = 0; axis < 3; axis++) {
        min[axis] = Math.min(min[axis], view[axis]);
        max[axis] = Math.max(max[axis], view[axis]);
      }
      viewPositions.set(view, vertexIndex * 3);
      vertices.set(normal, vertexIndex * componentsPerVertex + 3);
      vertices.set(color, vertexIndex * componentsPerVertex + 6);
      vertexIndex++;
    }
  }

  const [width, height, depth] = max.map((end, axis) => end - min[axis]);
  const center = max.map((end, axis) => (end + min[axis]) / 2);
  const scale = Math.max(width, height) || 1;
  for (let index = 0; index < vertexCount; index++) {
    const pos = index * 3;
    const vertex = index * componentsPerVertex;
    vertices[vertex] = (viewPositions[pos] - center[0]) / scale;
    vertices[vertex + 1] = (viewPositions[pos + 1] - center[1]) / scale;
    vertices[vertex + 2] = (1.8 * (viewPositions[pos + 2] - center[2])) / (depth || 1);
  }
  return {
    vertices,
    indices,
    width: Math.max(width / scale, Number.EPSILON),
    height: Math.max(height / scale, Number.EPSILON),
    meshCount: parts.length,
  };
}

function viewBasis({ yawDeg, pitchDeg, rollDeg }: RenderScene["camera"]): Basis {
  // Present the pair diagonally while keeping the default Engine orbit direction.
  const [[sy, cy], [sp, cp], [sr, cr]] = [yawDeg, pitchDeg, rollDeg - 24].map(sinCos);
  return [
    [-cr * sy + sr * sp * cy, sr * cp, cr * cy + sr * sp * sy],
    [cr * sp * cy + sr * sy, cr * cp, cr * sp * sy - sr * cy],
    [cp * cy, -sp, cp * sy],
  ];
}

function handRotation(degrees: Vector3): Basis {
  const [[sx, cx], [sy, cy], [sz, cz]] = degrees.map(sinCos);
  return [
    [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
    [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
    [-sy, cy * sx, cy * cx],
  ];
}

function sinCos(degrees: number): [number, number] {
  const radians = (degrees * Math.PI) / 180;
  return [Math.sin(radians), Math.cos(radians)];
}

function transform([right, up, depth]: Basis, [x, y, z]: Vector3): Vector3 {
  return [
    right[0] * x + right[1] * y + right[2] * z,
    up[0] * x + up[1] * y + up[2] * z,
    depth[0] * x + depth[1] * y + depth[2] * z,
  ];
}
