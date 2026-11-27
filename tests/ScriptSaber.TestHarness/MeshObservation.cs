using System;
using System.Linq;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal class MeshObservation
    {
        internal const float BoundsToleranceMetres = 0.0001f;
        private BladePixelRegion? pixelRegion;
        private bool expectsProfile;
        private CylinderExpectation? cylinder;

        public bool RendererShown { get; private set; }
        public int RendererInstanceId { get; private set; }
        public int? MaterialInstanceId { get; private set; }
        public string? MaterialShader { get; private set; }
        public float[]? MaterialRgba { get; private set; }
        public float[]? PlayerColorRgba { get; private set; }
        public float[]? ExpectedMaterialRgba { get; private set; }
        public int? MeshInstanceId { get; private set; }
        public int? VertexCount { get; private set; }
        public int? IndexCount { get; private set; }
        public bool FiniteMesh { get; private set; }
        public bool ExpectedBounds { get; private set; }
        public bool? CylinderMatches { get; private set; }
        public float[]? BoundsMinMm { get; private set; }
        public float[]? BoundsMaxMm { get; private set; }
        public float[]? BoundsSizeMm { get; private set; }
        public bool InViewport { get; private set; }
        public float[]? ViewportMin { get; private set; }
        public float[]? ViewportMax { get; private set; }
        protected BladePixelMeasurement? DisplayPixels { get; private set; }
        protected float[]? RootWorld { get; private set; }
        protected float[]? EndWorld { get; private set; }
        protected float? LengthMm { get; private set; }
        protected float? RootErrorMm { get; private set; }
        protected float? DirectionErrorDegrees { get; private set; }
        protected bool TracksGame { get; private set; }
        protected BladeProfileMeasurement? Profile { get; private set; }

        internal bool VertexCountMatches => expectsProfile ? VertexCount >= 6 : VertexCount == (cylinder?.VertexCount ?? 24);
        internal bool IndexCountMatches => expectsProfile ? IndexCount >= 24 && IndexCount % 3 == 0
            : IndexCount == (cylinder?.IndexCount ?? 36);

        internal bool MeshMatches(int meshId) => MeshInstanceId == meshId && FiniteMesh && VertexCountMatches
            && IndexCountMatches && ExpectedBounds && (!expectsProfile || Profile?.Matches == true)
            && (cylinder == null || CylinderMatches == true);

        internal bool MaterialMatches => BladeMaterialExpectation.Matches(MaterialRgba, ExpectedMaterialRgba);

        protected void RecordExpectedMaterial(Color? playerColor, BladeMaterialExpectation? expectedMaterial)
        {
            PlayerColorRgba = Rgba(playerColor);
            ExpectedMaterialRgba = Rgba(expectedMaterial?.GetStoredMaterialColor(playerColor));
        }

        protected void InspectMesh(Saber saber, MeshRenderer renderer, Camera camera, Color? playerColor,
            Vector3? expectedBoundsMm, BladeMaterialExpectation? expectedMaterial, bool extendsBackwards, bool poseIsCurrent,
            BladeProfileExpectation? expectedProfile = null, CylinderExpectation? expectedCylinder = null)
        {
            expectsProfile = expectedProfile != null;
            cylinder = expectedCylinder;
            RecordExpectedMaterial(playerColor, expectedMaterial);
            RendererInstanceId = renderer.GetInstanceID();
            RendererShown = Shown(renderer, camera);

            var material = renderer.sharedMaterial;
            if (material != null)
            {
                MaterialInstanceId = material.GetInstanceID();
                if (material.shader != null)
                    MaterialShader = material.shader.name;
                if (material.HasProperty("_Color"))
                    MaterialRgba = Rgba(material.color);
            }

            var meshFilter = renderer.GetComponent<MeshFilter>();
            var mesh = meshFilter != null ? meshFilter.sharedMesh : null;
            if (mesh == null)
                return;

            Vector3[] vertices = mesh.vertices;
            Vector3[] normals = mesh.normals;
            Vector2[] uvs = mesh.uv;
            int[] indices = mesh.triangles;
            Bounds bounds = mesh.bounds;
            MeshInstanceId = mesh.GetInstanceID();
            VertexCount = mesh.vertexCount;
            IndexCount = indices.Length;
            bool finiteBounds = Finite(bounds.min) && Finite(bounds.max) && Finite(bounds.size);
            FiniteMesh = vertices.Length > 0 && vertices.Length == mesh.vertexCount && normals.Length == vertices.Length
                && uvs.Length == vertices.Length && finiteBounds && vertices.All(Finite) && normals.All(Finite)
                && uvs.All(value => Finite(value.x) && Finite(value.y))
                && indices.All(index => index >= 0 && index < vertices.Length);
            if (finiteBounds)
            {
                BoundsMinMm = Components(bounds.min * 1000f);
                BoundsMaxMm = Components(bounds.max * 1000f);
                BoundsSizeMm = Components(bounds.size * 1000f);
                if (expectedBoundsMm is Vector3 expectedMm)
                {
                    Vector3 expected = expectedMm / 1000f;
                    if (cylinder != null)
                    {
                        ExpectedBounds = cylinder.MatchesBounds(bounds);
                        CylinderMatches = FiniteMesh && cylinder.MatchesGeometry(vertices);
                    }
                    else if (expectedProfile != null)
                    {
                        ExpectedBounds = expectedProfile.MatchesBounds(bounds.min, bounds.max, expected);
                        if (FiniteMesh)
                            Profile = expectedProfile.Measure(vertices, indices, expected);
                    }
                    else
                    {
                        ExpectedBounds = Near(bounds.min, new Vector3(-expected.x / 2f, -expected.y / 2f,
                                extendsBackwards ? -expected.z : 0f))
                            && Near(bounds.max, new Vector3(expected.x / 2f, expected.y / 2f, extendsBackwards ? 0f : expected.z))
                            && Near(bounds.size, expected);
                    }
                }
                InspectPlacement(saber, renderer.transform, bounds, expectedBoundsMm?.z, extendsBackwards, poseIsCurrent);
            }

            Vector3 min = new Vector3(float.PositiveInfinity, float.PositiveInfinity, float.PositiveInfinity);
            Vector3 max = new Vector3(float.NegativeInfinity, float.NegativeInfinity, float.NegativeInfinity);
            foreach (Vector3 vertex in vertices)
            {
                Vector3 point = camera.WorldToViewportPoint(renderer.transform.TransformPoint(vertex));
                if (!Finite(point))
                    return;

                min = Vector3.Min(min, point);
                max = Vector3.Max(max, point);
            }

            if (vertices.Length > 0)
            {
                ViewportMin = Components(min);
                ViewportMax = Components(max);
                InViewport = RendererShown && Inside(min, camera) && Inside(max, camera) && max.x > min.x && max.y > min.y;
                if (InViewport && FiniteMesh)
                    pixelRegion = expectsProfile || cylinder != null
                        ? BladePixelRegion.ProjectTriangles(camera, renderer.transform, vertices, indices)
                        : BladePixelRegion.Project(camera, renderer.transform, bounds);
            }
        }

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height) =>
            DisplayPixels = pixelRegion?.Measure(pixels, width, height);

        private void InspectPlacement(Saber saber, Transform renderedTransform, Bounds bounds, float? expectedLengthMm,
            bool extendsBackwards, bool poseIsCurrent)
        {
            Vector3 center = expectsProfile ? Vector3.zero : bounds.center;
            Vector3 root = renderedTransform.TransformPoint(new Vector3(center.x, center.y,
                extendsBackwards ? bounds.max.z : bounds.min.z));
            Vector3 end = renderedTransform.TransformPoint(new Vector3(center.x, center.y,
                extendsBackwards ? bounds.min.z : bounds.max.z));
            if (!Finite(root) || !Finite(end))
                return;

            RootWorld = Components(root);
            EndWorld = Components(end);
            Vector3 renderedAxis = end - root;
            float lengthMm = renderedAxis.magnitude * 1000f;
            if (Finite(lengthMm))
                LengthMm = lengthMm;

            Vector3 gameRoot = saber.saberBladeBottomPosForVisualEffects;
            Vector3 gameAxis = saber.saberBladeTopPosForVisualEffects - gameRoot;
            Vector3 origin = cylinder != null ? renderedTransform.TransformPoint(Vector3.zero) : root;
            float rootErrorMm = Vector3.Distance(gameRoot, origin) * 1000f;
            if (Finite(rootErrorMm))
                RootErrorMm = rootErrorMm;

            if (!Finite(gameAxis) || gameAxis.sqrMagnitude <= 0f || renderedAxis.sqrMagnitude <= 0f)
                return;

            float directionErrorDegrees = Vector3.Angle(extendsBackwards ? -gameAxis : gameAxis, renderedAxis);
            if (Finite(directionErrorDegrees))
                DirectionErrorDegrees = directionErrorDegrees;
            TracksGame = poseIsCurrent && rootErrorMm <= 1f && directionErrorDegrees <= 0.1f
                && expectedLengthMm.HasValue && Math.Abs(lengthMm - expectedLengthMm.Value) <= BoundsToleranceMetres * 1000f;
        }

        protected static bool Shown(MeshRenderer renderer, Camera camera)
        {
            Material material = renderer.sharedMaterial;
            return renderer.gameObject.activeInHierarchy && renderer.enabled
                && !renderer.forceRenderingOff && renderer.isVisible && (camera.cullingMask & (1 << renderer.gameObject.layer)) != 0
                && material != null && material.shader != null && material.shader.isSupported;
        }

        protected static bool Inside(Vector3 point, Camera camera) =>
            point.x > 0f && point.x < 1f && point.y > 0f && point.y < 1f
            && point.z > camera.nearClipPlane && point.z < camera.farClipPlane;

        internal static bool Near(Vector3 actual, Vector3 expected) =>
            Math.Abs(actual.x - expected.x) <= BoundsToleranceMetres
            && Math.Abs(actual.y - expected.y) <= BoundsToleranceMetres
            && Math.Abs(actual.z - expected.z) <= BoundsToleranceMetres;

        internal static bool Finite(Vector3 value) => Finite(value.x) && Finite(value.y) && Finite(value.z);
        internal static bool Finite(float value) => !float.IsNaN(value) && !float.IsInfinity(value);
        protected static float[] Components(Vector3 value) => new[] { value.x, value.y, value.z };

        private static float[]? Rgba(Color? color) => color is Color value
            && Finite(value.r) && Finite(value.g) && Finite(value.b) && Finite(value.a)
            ? new[] { value.r, value.g, value.b, value.a } : null;
    }

    internal sealed class HandleObservation : MeshObservation
    {
        public BladePixelMeasurement? Pixels => DisplayPixels;
        public float[]? RenderedRootWorld => RootWorld;
        public float[]? RenderedEndWorld => EndWorld;
        public float? RenderedLengthMm => LengthMm;
        public float? RenderedRootErrorMm => RootErrorMm;
        public float? RenderedDirectionErrorDegrees => DirectionErrorDegrees;
        public bool RenderedTracksGame => TracksGame;

        internal HandleObservation(Saber saber, MeshRenderer renderer, Camera camera, Color? playerColor,
            HandleExpectation? expectation, bool poseIsCurrent, CylinderExpectation? expectedCylinder) =>
            InspectMesh(saber, renderer, camera, playerColor, expectation?.BoundsMm, expectation?.Material,
                extendsBackwards: true, poseIsCurrent: poseIsCurrent, expectedCylinder: expectedCylinder);
    }
}
