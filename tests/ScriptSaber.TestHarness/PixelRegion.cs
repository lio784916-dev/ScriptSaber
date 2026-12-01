using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    /// <summary>
    /// The projected triangles of one part, used to sample its surface pixels.
    /// </summary>
    internal sealed class PixelRegion
    {
        private readonly Vector2[][] silhouettes;

        private PixelRegion(Vector2[][] silhouettes) => this.silhouettes = silhouettes;

        internal static PixelRegion? ProjectTriangles(Camera camera, Transform part, Vector3[] vertices, int[] indices)
        {
            Rect viewport = camera.rect;
            var projected = new Vector2[vertices.Length];
            for (int index = 0; index < vertices.Length; index++)
            {
                Vector3 point = camera.WorldToViewportPoint(part.TransformPoint(vertices[index]));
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
            return triangles.Count > 0 ? new PixelRegion(triangles.ToArray()) : null;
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
