using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Sabers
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
            SharedMaterial = material;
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
            bool valid = vertices.Length > 0 && vertices.Length == mesh.vertexCount
                && normals.Length == vertices.Length && uvs.Length == vertices.Length
                && indices.Length > 0 && indices.Length % 3 == 0
                && vertices.All(UnityValues.Finite) && normals.All(UnityValues.Finite)
                && uvs.All(value => UnityValues.Finite(value.x) && UnityValues.Finite(value.y))
                && indices.All(index => index >= 0 && index < vertices.Length);
            InspectPlacement(saber, renderer.transform);
            if (!valid)
            {
                InvalidMesh = new { vertices = vertices.Length, normals = normals.Length, uvs = uvs.Length, indices = indices.Length };
                return;
            }
            GeometryMatches = expected != null && MatchesMesh(expected.Mesh, vertices, normals, uvs, indices);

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
                if (!UnityValues.Finite(point))
                    return;

                min = Vector3.Min(min, point);
                max = Vector3.Max(max, point);
            }
            InViewport = Inside(min, camera) && Inside(max, camera);
            if (InViewport)
                pixelRegion = PixelRegion.ProjectTriangles(camera, worldVertices, indices);
        }

        internal string Name { get; }
        internal string Kind { get; }
        internal int RendererInstanceId { get; }
        internal int? MeshInstanceId { get; }
        internal int? MaterialInstanceId { get; }
        internal Material? SharedMaterial { get; }
        private object? InvalidMesh { get; }
        internal bool RendererShown { get; }
        internal bool InViewport { get; }
        internal bool GeometryMatches { get; }
        internal float? OriginErrorMm { get; private set; }
        internal float? DirectionErrorDegrees { get; private set; }
        internal float? ScaleError { get; private set; }
        internal float[]? VisualScale { get; private set; }
        internal string? MaterialShader { get; }
        internal float[]? MaterialRgba { get; }
        internal string? ExpectedColor { get; }
        internal float? ExpectedEmission { get; }
        internal float[]? ExpectedMaterialRgba { get; }
        internal BladePixelMeasurement? Pixels { get; private set; }
        internal MeshMaterial? ExpectedMaterial => expected?.Material;

        internal (Vector3[] Vertices, Vector3[] Normals, Vector2[] Uvs, int[] Indices) WorldMesh =>
            (worldVertices, worldNormals, meshUvs, meshIndices);

        internal bool MaterialMatches => MaterialExpectation.Matches(MaterialRgba, ExpectedMaterialRgba);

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

        internal int AppendTriangles(List<Triangle> triangles)
        {
            int first = triangles.Count;
            for (int index = 0; index + 2 < meshIndices.Length; index += 3)
            {
                int a = meshIndices[index];
                int b = meshIndices[index + 1];
                int c = meshIndices[index + 2];
                triangles.Add(new Triangle(worldVertices[a], worldVertices[b], worldVertices[c],
                    worldNormals[a] + worldNormals[b] + worldNormals[c]));
            }
            return first;
        }

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height) =>
            Pixels = BladePixelMeasurement.From(pixelRegion?.Measure(pixels, width, height));

        internal object ToJson(object? surface = null, object? stripes = null) => new
        {
            Name,
            Kind,
            RendererInstanceId,
            MeshInstanceId,
            MaterialInstanceId,
            RendererShown,
            InViewport,
            GeometryMatches,
            InvalidMesh,
            OriginErrorMm,
            DirectionErrorDegrees,
            ScaleError,
            VisualScale,
            MaterialShader,
            MaterialRgba,
            ExpectedColor,
            ExpectedEmission,
            ExpectedMaterialRgba,
            Pixels,
            Surface = surface,
            Stripes = stripes,
        };

        private void InspectPlacement(Saber saber, Transform transform)
        {
            Vector3 gameRoot = SaberMotion.VisualBottom(saber);
            Vector3 gameTip = SaberMotion.VisualTop(saber);
            Vector3 origin = transform.TransformPoint(Vector3.zero);
            Vector3 forward = transform.TransformDirection(Vector3.forward);
            Vector3 scale = transform.lossyScale;
            if (UnityValues.Finite(gameRoot) && UnityValues.Finite(origin))
            {
                float errorMm = Vector3.Distance(gameRoot, origin) * 1000f;
                if (UnityValues.Finite(errorMm))
                    OriginErrorMm = errorMm;
            }

            Vector3 axis = gameTip - gameRoot;
            if (UnityValues.Finite(axis) && axis.sqrMagnitude > 0f && UnityValues.Finite(forward) && forward.sqrMagnitude > 0f)
            {
                float angle = Vector3.Angle(forward, axis);
                if (UnityValues.Finite(angle))
                    DirectionErrorDegrees = angle;
            }

            if (UnityValues.Finite(scale))
            {
                VisualScale = UnityValues.Components(scale);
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
    }
}
