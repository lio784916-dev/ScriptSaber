using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Motion
{
    internal sealed class TrailOverlap
    {
        internal const float Tolerance = 0.07f;
        internal const int MinimumSamples = 6;
        private const float MinimumCoverage = 0.24f;
        private const float DepthMargin = 0.002f;

        private TrailOverlap(int x, int y, float coverage, float expected, Color32 actual, string? hand)
        {
            Hand = hand;
            X = x;
            Y = y;
            Coverage = coverage;
            Expected = expected;
            Rgb = new[] { actual.r / 255f, actual.g / 255f, actual.b / 255f };
        }

        public int X { get; }
        internal string? Hand { get; }
        public int Y { get; }
        public float Coverage { get; }
        public float Expected { get; }
        public float[] Rgb { get; }
        public bool Matches => Rgb.All(channel => Math.Abs(channel - Expected) <= Tolerance);

        internal static bool Applies(SaberExpectation expected)
        {
            if (expected.Trails.Count != 1 || expected.Trails[0].Kind != TrailKind.Plane
                || expected.Trails[0].Opacity < MinimumCoverage)
                return false;

            TrailDefinition trail = expected.Trails[0];
            PaintInfo? update = expected.TrailUpdatesAt(0f)[0];
            bool black = update.HasValue
                ? update.Value.StopCount == 1 && update.Value.First.Color == 0xFF000000
                : trail.Gradient == null && trail.Material.ColorSource == BladeColorSource.FixedSrgb
                    && trail.Material.Red == 0 && trail.Material.Green == 0 && trail.Material.Blue == 0;
            return black && expected.Parts.Any(part => part.Material.Unlit != 0
                && part.Material.TextureKind == ColorTextureKind.None
                && part.Material.ColorSource == BladeColorSource.FixedSrgb && part.Material.Emission == 1f
                && part.Material.Color == 0xFFFFFFFF
                && expected.RequiredPixels.Any(required => required.Kind == part.Kind && required.Name == part.Name));
        }

        internal static TrailOverlap[] Measure(CameraSnapshot camera, int width, int height, SaberTrailObservation left,
            SaberTrailObservation right, SaberExpectation expected, Color32[] pixels)
        {
            TrailDefinition definition = expected.Trails[0];
            SaberTrailObservation[] hands = { left, right };
            var parts = new List<Triangle>();
            var white = new List<bool>();
            var trails = new List<(Triangle Shape, float A, float B, float C, string Hand)>();
            foreach (SaberTrailObservation hand in hands)
            {
                foreach (PartObservation part in hand.Saber.Parts.Where(part => part.RendererShown))
                {
                    int first = part.AppendTriangles(parts);
                    bool isTarget = part.IsWhitePixelTarget && expected.RequiredPixels.Any(required =>
                        required.ToString() == $"{part.Kind}.{part.Name}");
                    for (int index = first; index < parts.Count; index++)
                        white.Add(isTarget);
                }

                MaterialExpectation? color = expected.TrailMaterialsAt(hand.Saber.GameBladeSpeedMetresPerSecond, hand.Saber.Hand)[0];
                TrailObservation? trail = hand.Trails?.SingleOrDefault();
                if (color?.ColorSource != "#000000" || trail?.RendererShown != true)
                    return Array.Empty<TrailOverlap>();
                Vector3[] vertices = trail.PlaneVertices;
                int[] indices = trail.PlaneIndices;
                for (int index = 0; index + 2 < indices.Length; index += 3)
                {
                    int a = indices[index];
                    int b = indices[index + 1];
                    int c = indices[index + 2];
                    trails.Add((new Triangle(vertices[a], vertices[b], vertices[c], Vector3.zero),
                        Coverage(a), Coverage(b), Coverage(c), hand == left ? "left" : "right"));
                }

                float Coverage(int vertex) => definition.Opacity *
                    Mathf.Clamp01(1f - (trail.Now - trail.SampleTimes[vertex / 2]) / definition.Duration);
            }

            Vector3 origin = camera.Position;
            var visited = new HashSet<int>();
            var samples = new List<TrailOverlap>();
            foreach (var (shape, _, _, _, _) in trails)
            {
                Vector3 screen = camera.WorldToViewportPoint((shape.A + shape.B + shape.C) / 3f);
                int x = Mathf.FloorToInt((camera.Rect.x + camera.Rect.width * screen.x) * width);
                int y = Mathf.FloorToInt((camera.Rect.y + camera.Rect.height * screen.y) * height);
                if (screen.z <= 0f || x < 0 || x >= width || y < 0 || y >= height)
                    continue;
                int offset = y * width + x;
                if (!visited.Add(offset))
                    continue;

                Vector3 ray = camera.PixelDirection(x, y, width, height);
                float partDepth = float.PositiveInfinity;
                bool whitePart = false;
                for (int index = 0; index < parts.Count; index++)
                {
                    if (!TriangleGeometry.Intersect(origin, ray, parts[index], out float depth, out _, out _)
                        || depth >= partDepth)
                        continue;
                    partDepth = depth;
                    whitePart = white[index];
                }
                if (!whitePart)
                    continue;

                float coverage = 0f;
                string? trailHand = null;
                int layers = 0;
                foreach (var (triangle, a, b, c, hand) in trails)
                {
                    if (!TriangleGeometry.Intersect(origin, ray, triangle, out float depth, out float u, out float v)
                        || depth >= partDepth)
                        continue;
                    layers++;
                    trailHand = hand;
                    if (partDepth - depth >= DepthMargin)
                        coverage = a * (1f - u - v) + b * u + c * v;
                }
                if (layers != 1 || coverage < MinimumCoverage)
                    continue;

                float display = definition.Blend == TrailBlend.Alpha ? 1f - coverage : 1f;
                if (QualitySettings.activeColorSpace == ColorSpace.Linear)
                    display = Mathf.LinearToGammaSpace(display);
                samples.Add(new TrailOverlap(x, y, coverage, display, pixels[offset], trailHand));
            }
            return samples.ToArray();
        }
    }
}
