using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class BladePixelRegion
    {
        private readonly Vector2[][] silhouettes;

        private BladePixelRegion(Vector2[][] silhouettes) => this.silhouettes = silhouettes;

        internal static BladePixelRegion? Project(Camera camera, Transform blade, Bounds bounds)
        {
            // Project a slimmer, shorter box inside the blade to avoid anti-aliased edges and the tip and hilt.
            Vector3 interior = Vector3.Scale(bounds.extents, new Vector3(0.6f, 0.6f, 0.8f));
            Rect viewport = camera.rect;
            var corners = new Vector2[8];
            for (int index = 0; index < corners.Length; index++)
            {
                var offset = new Vector3((index & 1) == 0 ? -interior.x : interior.x,
                    (index & 2) == 0 ? -interior.y : interior.y,
                    (index & 4) == 0 ? -interior.z : interior.z);
                Vector3 point = camera.WorldToViewportPoint(blade.TransformPoint(bounds.center + offset));
                corners[index] = new Vector2(viewport.x + viewport.width * point.x, viewport.y + viewport.height * point.y);
            }

            Array.Sort(corners, (a, b) => a.x != b.x ? a.x.CompareTo(b.x) : a.y.CompareTo(b.y));
            var hull = new Vector2[corners.Length * 2];
            int count = 0;
            foreach (Vector2 corner in corners)
                AppendHullPoint(hull, ref count, 2, corner);

            int upperStart = count + 1;
            for (int index = corners.Length - 2; index >= 0; index--)
                AppendHullPoint(hull, ref count, upperStart, corners[index]);

            if (count <= 3)
                return null;

            Array.Resize(ref hull, count - 1); // The last point repeats the first.
            return new BladePixelRegion(new[] { hull });
        }

        internal static BladePixelRegion? ProjectTriangles(Camera camera, Transform blade, Vector3[] vertices, int[] indices)
        {
            Rect viewport = camera.rect;
            var projected = new Vector2[vertices.Length];
            for (int index = 0; index < vertices.Length; index++)
            {
                Vector3 point = camera.WorldToViewportPoint(blade.TransformPoint(vertices[index]));
                projected[index] = new Vector2(viewport.x + viewport.width * point.x, viewport.y + viewport.height * point.y);
            }

            // Inset each projected triangle to keep samples within the actual shape, including concave sections.
            var triangles = new List<Vector2[]>(indices.Length / 3);
            for (int index = 0; index + 2 < indices.Length; index += 3)
            {
                Vector2 a = projected[indices[index]];
                Vector2 b = projected[indices[index + 1]];
                Vector2 c = projected[indices[index + 2]];
                if (Cross(b - a, c - a) == 0f)
                    continue;

                Vector2 center = (a + b + c) / 3f;
                const float insetScale = 0.65f;
                triangles.Add(new[]
                {
                    Vector2.LerpUnclamped(center, a, insetScale),
                    Vector2.LerpUnclamped(center, b, insetScale),
                    Vector2.LerpUnclamped(center, c, insetScale),
                });
            }
            return triangles.Count > 0 ? new BladePixelRegion(triangles.ToArray()) : null;
        }

        internal BladePixelMeasurement? Measure(Color32[] pixels, int width, int height)
        {
            int firstRow = Mathf.Max(0, Mathf.FloorToInt(silhouettes.Min(shape => shape.Min(point => point.y)) * height));
            int endRow = Mathf.Min(height, Mathf.CeilToInt(silhouettes.Max(shape => shape.Max(point => point.y)) * height));
            var spans = new List<(int First, int End)>(silhouettes.Length);
            int samples = 0;
            int whites = 0;
            long red = 0L;
            long green = 0L;
            long blue = 0L;

            // GetPixels32 and camera viewport coordinates both start at the bottom-left.
            for (int row = firstRow; row < endRow; row++)
            {
                float y = (row + 0.5f) / height;
                spans.Clear();
                foreach (Vector2[] silhouette in silhouettes)
                {
                    (float left, float right) = IntersectRow(silhouette, y);
                    if (!(left < right))
                        continue;

                    int first = Mathf.Max(0, Mathf.FloorToInt(left * width - 0.5f) + 1);
                    int end = Mathf.Min(width, Mathf.CeilToInt(right * width - 0.5f));
                    if (first < end)
                        spans.Add((first, end));
                }
                if (spans.Count > 1)
                    spans.Sort((a, b) => a.First.CompareTo(b.First));
                int measuredThrough = 0;
                foreach (var span in spans)
                {
                    for (int column = Math.Max(measuredThrough, span.First); column < span.End; column++)
                    {
                        Color32 pixel = pixels[row * width + column];
                        red += pixel.r;
                        green += pixel.g;
                        blue += pixel.b;
                        if (pixel.r == byte.MaxValue && pixel.g == byte.MaxValue && pixel.b == byte.MaxValue)
                            whites++;
                        samples++;
                    }
                    measuredThrough = Math.Max(measuredThrough, span.End);
                }
            }

            if (samples == 0)
                return null;

            double divisor = samples * 255d;
            return new BladePixelMeasurement(samples, whites, red / divisor, green / divisor, blue / divisor);
        }

        private static (float Left, float Right) IntersectRow(Vector2[] silhouette, float y)
        {
            float left = float.PositiveInfinity;
            float right = float.NegativeInfinity;
            for (int index = 0; index < silhouette.Length; index++)
            {
                Vector2 a = silhouette[index];
                Vector2 b = silhouette[(index + 1) % silhouette.Length];
                if ((a.y <= y) == (b.y <= y))
                    continue;

                float intersection = a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y));
                left = Mathf.Min(left, intersection);
                right = Mathf.Max(right, intersection);
            }
            return (left, right);
        }

        private static void AppendHullPoint(Vector2[] hull, ref int count, int start, Vector2 point)
        {
            while (count >= start && Cross(hull[count - 1] - hull[count - 2], point - hull[count - 2]) <= 0f)
                count--;
            hull[count++] = point;
        }

        private static float Cross(Vector2 a, Vector2 b) => a.x * b.y - a.y * b.x;
    }

    internal sealed class BladePixelMeasurement
    {
        internal BladePixelMeasurement(int sampleCount, int whitePixelCount, double red, double green, double blue)
        {
            SampleCount = sampleCount;
            WhitePixelCount = whitePixelCount;
            MeanRgb = new[] { red, green, blue };
            MeanLuma = 0.2126d * red + 0.7152d * green + 0.0722d * blue;
        }

        public int SampleCount { get; }
        public int WhitePixelCount { get; }
        public double[] MeanRgb { get; }
        public double MeanLuma { get; }
    }
}
