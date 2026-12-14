using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Surface
{
    /// <summary>
    /// Measures the two stripe colors on the visible surface of one part, using the mesh's UVs and
    /// the core's stripe settings instead of the part's name or dimensions.
    /// </summary>
    internal sealed class StripeProbe
    {
        internal const int MinimumPairs = 6;
        internal const double PairContrast = 0.035;
        internal const double MeanContrast = 0.04;
        internal const double ApplicableBrightnessDifference = 0.1;
        private const float MinimumFacing = 0.5f;
        private const float OcclusionToleranceMetres = 0.0005f;
        private readonly (Vector2 Light, Vector2 Dark)[] pairs;

        private StripeProbe(bool applicable, int requiredPairs, (Vector2 Light, Vector2 Dark)[] pairs)
        {
            Applicable = applicable;
            RequiredPairs = requiredPairs;
            this.pairs = pairs;
        }

        internal bool Applicable { get; }
        internal int RequiredPairs { get; }

        internal static bool IsApplicable(MeshMaterial material) =>
            material.TextureKind == ColorTextureKind.Stripes && material.Unlit != 0
            && Math.Abs(Luma(material.StripeColorA) - Luma(material.StripeColorB)) >= ApplicableBrightnessDifference;

        /// <summary>Every world-space triangle of the replacement parts, used for the occlusion test.</summary>
        internal static StripeProbe Create(CameraSnapshot camera, int width, int height, MeshMaterial material,
            Vector3[] worldVertices, Vector3[] worldNormals, Vector2[] uvs, int[] indices, int firstTriangle,
            IReadOnlyList<Triangle> occluders)
        {
            bool firstIsLight = Luma(material.StripeColorA) > Luma(material.StripeColorB);
            if (!IsApplicable(material))
                return new StripeProbe(false, 0, Array.Empty<(Vector2, Vector2)>());
            if (!(material.StripeRepeat > 0) || worldVertices.Length == 0 || indices.Length < 3
                || indices.Any(index => index < 0 || index >= worldVertices.Length))
                return new StripeProbe(true, 1, Array.Empty<(Vector2, Vector2)>());

            bool uAxis = material.StripeAxis == 0;
            float repeat = material.StripeRepeat;
            var coordinate = new float[worldVertices.Length];
            float minimum = float.PositiveInfinity;
            float maximum = float.NegativeInfinity;
            for (int index = 0; index < coordinate.Length; index++)
            {
                Vector2 uv = uvs[index];
                coordinate[index] = uAxis ? uv.x : uv.y;
                if (!UnityValues.Finite(coordinate[index]))
                    return new StripeProbe(true, 1, Array.Empty<(Vector2, Vector2)>());
                minimum = Math.Min(minimum, coordinate[index]);
                maximum = Math.Max(maximum, coordinate[index]);
            }

            // Each period holds the first color's center at (k + 0.25) / repeat and the second's at (k + 0.75) / repeat.
            int firstPeriod = Math.Max(0, Mathf.CeilToInt(minimum * repeat - 0.25f));
            int lastPeriod = Mathf.FloorToInt(maximum * repeat - 0.75f);
            int periodCount = lastPeriod - firstPeriod + 1;
            if (periodCount <= 0)
                return new StripeProbe(true, 0, Array.Empty<(Vector2, Vector2)>());

            int triangleCount = indices.Length / 3;
            var shapes = new Triangle[triangleCount];
            var corners = new float[triangleCount * 3];
            for (int triangle = 0; triangle < triangleCount; triangle++)
            {
                int first = indices[triangle * 3];
                int second = indices[triangle * 3 + 1];
                int third = indices[triangle * 3 + 2];
                Vector3 normal = worldNormals[first] + worldNormals[second] + worldNormals[third];
                shapes[triangle] = new Triangle(worldVertices[first], worldVertices[second], worldVertices[third], normal);
                corners[triangle * 3] = coordinate[first];
                corners[triangle * 3 + 1] = coordinate[second];
                corners[triangle * 3 + 2] = coordinate[third];
            }

            var projected = new List<(Vector2 Light, Vector2 Dark)>(periodCount);
            for (int period = firstPeriod; period <= lastPeriod; period++)
            {
                Vector2? first = Sample(camera, width, height, (period + 0.25f) / repeat, shapes, corners,
                    firstTriangle, occluders);
                Vector2? second = Sample(camera, width, height, (period + 0.75f) / repeat, shapes, corners,
                    firstTriangle, occluders);
                if (!first.HasValue || !second.HasValue)
                    continue;
                projected.Add(firstIsLight ? (first.Value, second.Value) : (second.Value, first.Value));
            }

            return new StripeProbe(true, Math.Min(MinimumPairs, periodCount), projected.ToArray());
        }

        internal StripeMeasurement Measure(Color32[] pixels, int width, int height)
        {
            int measured = 0;
            int contrasting = 0;
            double lightSum = 0d;
            double darkSum = 0d;
            foreach (var pair in pairs)
            {
                double? light = MeasureLuma(pair.Light, pixels, width, height);
                double? dark = MeasureLuma(pair.Dark, pixels, width, height);
                if (!light.HasValue || !dark.HasValue)
                    continue;

                lightSum += light.Value;
                darkSum += dark.Value;
                if (light.Value - dark.Value >= PairContrast)
                    contrasting++;
                measured++;
            }

            return new StripeMeasurement(Applicable, RequiredPairs, measured, contrasting,
                measured == 0 ? 0d : lightSum / measured, measured == 0 ? 0d : darkSum / measured);
        }

        private static Vector2? Sample(CameraSnapshot camera, int width, int height, float target, Triangle[] shapes,
            float[] corners, int firstTriangle, IReadOnlyList<Triangle> occluders)
        {
            Vector3 cameraPosition = camera.Position;
            Rect viewport = camera.Rect;
            Vector2? best = null;
            float bestFacing = MinimumFacing;
            for (int triangle = 0; triangle < shapes.Length; triangle++)
            {
                int first = triangle * 3;
                if (!TriangleGeometry.Segment(shapes[triangle], corners[first], corners[first + 1], corners[first + 2], target,
                    out Vector3 point))
                    continue;

                Vector3 normal = TriangleGeometry.FaceNormal(shapes[triangle]);
                Vector3 toCamera = cameraPosition - point;
                if (normal.sqrMagnitude <= 0f || !(toCamera.sqrMagnitude > 0f))
                    continue;

                float facing = Vector3.Dot(normal, toCamera.normalized);
                if (facing < MinimumFacing || (best.HasValue && facing <= bestFacing))
                    continue;
                Vector3 screen = camera.WorldToViewportPoint(point);
                if (!UnityValues.Finite(screen))
                    continue;

                float x = (viewport.x + viewport.width * screen.x) * width;
                float y = (viewport.y + viewport.height * screen.y) * height;
                if (x < 1f || x > width - 1f || y < 1f || y > height - 1f)
                    continue;
                if (Occluded(cameraPosition, point, firstTriangle + triangle, occluders))
                    continue;

                bestFacing = facing;
                best = new Vector2(x / width, y / height);
            }
            return best;
        }

        private static bool Occluded(Vector3 origin, Vector3 point, int triangle, IReadOnlyList<Triangle> occluders)
        {
            Vector3 direction = point - origin;
            float distance = direction.magnitude;
            if (!(distance > 0f))
                return true;
            direction /= distance;
            float limit = distance - OcclusionToleranceMetres;
            if (!(limit > 0f))
                return false;

            for (int index = 0; index < occluders.Count; index++)
            {
                if (index == triangle)
                    continue;
                if (Hits(origin, direction, limit, occluders[index]))
                    return true;
            }
            return false;
        }

        private static bool Hits(Vector3 origin, Vector3 direction, float limit, Triangle triangle)
            => TriangleGeometry.Intersect(origin, direction, triangle, out float distance, out _, out _) && distance < limit;

        private static double? MeasureLuma(Vector2 point, Color32[] pixels, int width, int height)
        {
            int x = Mathf.FloorToInt(point.x * width);
            int y = Mathf.FloorToInt(point.y * height);
            if (x < 1 || x >= width - 1 || y < 1 || y >= height - 1)
                return null;

            double luma = 0d;
            for (int row = y - 1; row <= y + 1; row++)
            {
                for (int column = x - 1; column <= x + 1; column++)
                {
                    Color32 pixel = pixels[row * width + column];
                    luma += 0.2126d * pixel.r + 0.7152d * pixel.g + 0.0722d * pixel.b;
                }
            }
            return luma / (9d * 255d);
        }

        private static double Luma(uint srgb) =>
            0.2126d * (srgb & 0xFF) / 255d
            + 0.7152d * ((srgb >> 8) & 0xFF) / 255d
            + 0.0722d * ((srgb >> 16) & 0xFF) / 255d;
    }

    internal sealed class StripeMeasurement
    {
        internal StripeMeasurement(bool applicable, int requiredPairs, int pairs, int contrastingPairs,
            double lightLuma, double darkLuma)
        {
            Applicable = applicable;
            RequiredPairs = requiredPairs;
            Pairs = pairs;
            ContrastingPairs = contrastingPairs;
            LightLuma = lightLuma;
            DarkLuma = darkLuma;
            Matches = applicable && pairs >= requiredPairs && pairs > 0
                && contrastingPairs >= Math.Ceiling(pairs * 2d / 3d) && lightLuma - darkLuma >= StripeProbe.MeanContrast;
        }

        public bool Applicable { get; }
        public int RequiredPairs { get; }
        public int Pairs { get; }
        public int ContrastingPairs { get; }
        public double LightLuma { get; }
        public double DarkLuma { get; }
        public bool Matches { get; }
    }
}
