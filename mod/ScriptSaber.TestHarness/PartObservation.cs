using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    /// <summary>
    /// One rendered saber part, compared with the core's part at the same mesh index.
    /// </summary>
    internal sealed class PartObservation
    {
        internal const float GeometryTolerance = 0.000001f;
        internal const float OriginToleranceMm = 1f;
        internal const float DirectionToleranceDegrees = 0.1f;
        internal const float ScaleTolerance = 0.0001f;
        private readonly PixelRegion? pixelRegion;
        private readonly SaberExpectation.PartExpectation? expected;
        private Vector3[] worldVertices = Array.Empty<Vector3>();
        private Vector3[] worldNormals = Array.Empty<Vector3>();
        private Vector2[] meshUvs = Array.Empty<Vector2>();
        private int[] meshIndices = Array.Empty<int>();
        private StripeProbe? stripeProbe;

        internal PartObservation(SaberPartVisual part, SaberExpectation.PartExpectation? expected,
            MaterialExpectation? expectedMaterial, Color? playerColor, Saber saber, Camera camera)
        {
            this.expected = expected;
            Name = part.Name;
            Kind = part.Kind == MeshKind.Blade ? "blade" : "grip";
            ExpectedColor = expectedMaterial?.ColorSource;
            ExpectedEmission = expectedMaterial?.Emission;
            ExpectedMaterialRgba = expectedMaterial?.GetLinearVector(playerColor);
            MeshRenderer renderer = part.Renderer;
            RendererInstanceId = renderer.GetInstanceID();
            RendererShown = Shown(renderer, camera);

            Material material = renderer.sharedMaterial;
            if (material != null)
            {
                MaterialInstanceId = material.GetInstanceID();
                if (material.shader != null)
                    MaterialShader = material.shader.name;
                if (material.HasProperty("_BaseColorLinear"))
                {
                    Vector4 rgb = material.GetVector("_BaseColorLinear");
                    MaterialRgba = new[] { rgb.x, rgb.y, rgb.z, rgb.w };
                }
                if (expected != null)
                    Surface = new SurfaceComparison(MaterialShader, material, expected.ExpectedSurface);
            }

            MeshFilter? filter = renderer.GetComponent<MeshFilter>();
            Mesh? mesh = filter != null ? filter.sharedMesh : null;
            if (mesh == null)
                return;

            MeshInstanceId = mesh.GetInstanceID();
            Vector3[] vertices = mesh.vertices;
            Vector3[] normals = mesh.normals;
            Vector2[] uvs = mesh.uv;
            int[] indices = mesh.triangles;
            bool finite = vertices.Length > 0 && vertices.Length == mesh.vertexCount
                && normals.Length == vertices.Length && uvs.Length == vertices.Length
                && vertices.All(Finite) && normals.All(Finite)
                && uvs.All(value => Finite(value.x) && Finite(value.y))
                && indices.All(index => index >= 0 && index < vertices.Length);
            GeometryMatches = expected != null && finite
                && MatchesMesh(expected.Mesh, vertices, normals, uvs, indices);
            InspectPlacement(saber, renderer.transform);

            worldVertices = new Vector3[vertices.Length];
            worldNormals = new Vector3[vertices.Length];
            Matrix4x4 normalMatrix = renderer.transform.worldToLocalMatrix.transpose;
            for (int index = 0; index < vertices.Length; index++)
            {
                worldVertices[index] = renderer.transform.TransformPoint(vertices[index]);
                worldNormals[index] = normalMatrix.MultiplyVector(normals[index]).normalized;
            }
            meshUvs = uvs;
            meshIndices = indices;

            Vector3 min = new Vector3(float.PositiveInfinity, float.PositiveInfinity, float.PositiveInfinity);
            Vector3 max = new Vector3(float.NegativeInfinity, float.NegativeInfinity, float.NegativeInfinity);
            foreach (Vector3 vertex in worldVertices)
            {
                Vector3 point = camera.WorldToViewportPoint(vertex);
                if (!Finite(point))
                    return;

                min = Vector3.Min(min, point);
                max = Vector3.Max(max, point);
            }
            if (worldVertices.Length == 0)
                return;

            InViewport = Inside(min, camera) && Inside(max, camera);
            if (InViewport && finite)
                pixelRegion = PixelRegion.ProjectTriangles(camera, worldVertices, indices);
        }

        public string Name { get; }
        public string Kind { get; }
        public int RendererInstanceId { get; }
        public int? MeshInstanceId { get; }
        public int? MaterialInstanceId { get; }
        public bool RendererShown { get; }
        public bool InViewport { get; }
        public bool GeometryMatches { get; }
        public float? OriginErrorMm { get; private set; }
        public float? DirectionErrorDegrees { get; private set; }
        public float? ScaleError { get; private set; }
        public float[]? VisualScale { get; private set; }
        public string? MaterialShader { get; }
        public float[]? MaterialRgba { get; }
        public string? ExpectedColor { get; }
        public float? ExpectedEmission { get; }
        public float[]? ExpectedMaterialRgba { get; }
        public BladePixelMeasurement? Pixels { get; private set; }
        public SurfaceComparison? Surface { get; }
        public StripeMeasurement? Stripes { get; private set; }

        internal bool MaterialMatches => MaterialExpectation.Matches(MaterialRgba, ExpectedMaterialRgba);

        internal bool SurfaceMatches => Surface?.Matches == true;

        internal bool NeedsStripes => expected?.Material.TextureKind == ColorTextureKind.Stripes;

        internal bool IsWhitePixelTarget => RendererShown && expected != null && expected.Material.Unlit != 0
            && expected.Material.TextureKind == ColorTextureKind.None
            && ExpectedColor == "#FFFFFF" && ExpectedEmission == 1f;

        internal bool FlatTriangle(int triangle)
        {
            int i = triangle * 3;
            Vector3 normal = worldNormals[meshIndices[i]];
            return Vector3.Dot(normal, worldNormals[meshIndices[i + 1]]) >= 0.999999f
                && Vector3.Dot(normal, worldNormals[meshIndices[i + 2]]) >= 0.999999f;
        }

        internal int AppendTriangles(List<StripeProbe.Triangle> triangles)
        {
            int first = triangles.Count;
            for (int index = 0; index + 2 < meshIndices.Length; index += 3)
            {
                int a = meshIndices[index];
                int b = meshIndices[index + 1];
                int c = meshIndices[index + 2];
                triangles.Add(StripeProbe.Shape(worldVertices[a], worldVertices[b], worldVertices[c],
                    worldNormals[a] + worldNormals[b] + worldNormals[c]));
            }
            return first;
        }

        internal void AttachStripes(CameraSnapshot camera, int width, int height, IReadOnlyList<StripeProbe.Triangle> occluders,
            int firstTriangle)
        {
            if (expected != null && NeedsStripes)
                stripeProbe = StripeProbe.Create(camera, width, height, expected.Material, worldVertices, worldNormals,
                    meshUvs, meshIndices, firstTriangle, occluders);
        }

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height)
        {
            Pixels = pixelRegion?.Measure(pixels, width, height);
            Stripes = stripeProbe?.Measure(pixels, width, height);
        }

        private void InspectPlacement(Saber saber, Transform transform)
        {
            Vector3 gameRoot = saber.saberBladeBottomPosForVisualEffects;
            Vector3 gameTip = saber.saberBladeTopPosForVisualEffects;
            Vector3 origin = transform.TransformPoint(Vector3.zero);
            Vector3 forward = transform.TransformDirection(Vector3.forward);
            Vector3 scale = transform.lossyScale;
            if (Finite(gameRoot) && Finite(origin))
            {
                float errorMm = Vector3.Distance(gameRoot, origin) * 1000f;
                if (Finite(errorMm))
                    OriginErrorMm = errorMm;
            }

            Vector3 axis = gameTip - gameRoot;
            if (Finite(axis) && axis.sqrMagnitude > 0f && Finite(forward) && forward.sqrMagnitude > 0f)
            {
                float angle = Vector3.Angle(forward, axis);
                if (Finite(angle))
                    DirectionErrorDegrees = angle;
            }

            if (Finite(scale))
            {
                VisualScale = Components(scale);
                ScaleError = Math.Max(Math.Abs(scale.x - 1f), Math.Max(Math.Abs(scale.y - 1f), Math.Abs(scale.z - 1f)));
            }
        }

        private static bool MatchesMesh(MeshBuffer expected, Vector3[] vertices, Vector3[] normals, Vector2[] uvs,
            int[] indices)
        {
            ArraySegment<MeshVertex> sourceVertices = expected.Vertices;
            ArraySegment<uint> sourceIndices = expected.Indices;
            if (sourceVertices.Count != vertices.Length || sourceIndices.Count != indices.Length)
                return false;

            MeshVertex[] source = sourceVertices.Array!;
            for (int index = 0; index < vertices.Length; index++)
            {
                MeshVertex vertex = source[sourceVertices.Offset + index];
                Vector3 position = vertices[index];
                Vector3 normal = normals[index];
                Vector2 uv = uvs[index];
                if (!Near(position.x, vertex.X) || !Near(position.y, vertex.Y) || !Near(position.z, vertex.Z)
                    || !Near(normal.x, vertex.NormalX) || !Near(normal.y, vertex.NormalY) || !Near(normal.z, vertex.NormalZ)
                    || !Near(uv.x, vertex.U) || !Near(uv.y, vertex.V))
                    return false;
            }

            uint[] sourceTriangles = sourceIndices.Array!;
            for (int index = 0; index < indices.Length; index++)
            {
                if (indices[index] != checked((int)sourceTriangles[sourceIndices.Offset + index]))
                    return false;
            }
            return true;
        }

        private static bool Near(float actual, float expected) => Math.Abs(actual - expected) <= GeometryTolerance;

        internal static bool Shown(MeshRenderer renderer, Camera camera)
        {
            Material material = renderer.sharedMaterial;
            return renderer.gameObject.activeInHierarchy && renderer.enabled
                && !renderer.forceRenderingOff && renderer.isVisible && (camera.cullingMask & (1 << renderer.gameObject.layer)) != 0
                && material != null && material.shader != null && material.shader.isSupported;
        }

        internal static bool Inside(Vector3 point, Camera camera) =>
            point.x > 0f && point.x < 1f && point.y > 0f && point.y < 1f
            && point.z > camera.nearClipPlane && point.z < camera.farClipPlane;

        internal static bool Finite(Vector3 value) => Finite(value.x) && Finite(value.y) && Finite(value.z);
        internal static bool Finite(float value) => !float.IsNaN(value) && !float.IsInfinity(value);
        internal static float[] Components(Vector3 value) => new[] { value.x, value.y, value.z };

        internal static float[]? Rgba(Color? color) => color is Color value
            && Finite(value.r) && Finite(value.g) && Finite(value.b) && Finite(value.a)
            ? new[] { value.r, value.g, value.b, value.a } : null;
    }
}
