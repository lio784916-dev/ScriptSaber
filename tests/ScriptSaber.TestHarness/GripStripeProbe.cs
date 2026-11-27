using System.Collections.Generic;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class GripStripeProbe
    {
        private const int StripeRepeat = 12;
        private const float CylinderRadiusMetres = 0.020f;
        private const float CylinderLengthMetres = 0.150f;
        private readonly (Vector2 Light, Vector2 Dark)[] pairs;

        private GripStripeProbe((Vector2 Light, Vector2 Dark)[] pairs) => this.pairs = pairs;

        internal static GripStripeProbe Project(Camera camera, Transform grip)
        {
            Vector3 cameraLocal = grip.InverseTransformPoint(camera.transform.position);
            // Use the camera-facing side. The apothem stays inside the polygon at any angle.
            Vector2 lateral = new Vector2(cameraLocal.x, cameraLocal.y).normalized
                * (CylinderRadiusMetres * Mathf.Cos(Mathf.PI / 32f));
            var projected = new List<(Vector2 Light, Vector2 Dark)>();
            // Skip the ends and collar. Each point is halfway through its UV stripe.
            for (int repeat = 1; repeat < 10; repeat++)
            {
                Vector2 light = ProjectV(camera, grip, lateral, (repeat + 0.25f) / StripeRepeat);
                Vector2 dark = ProjectV(camera, grip, lateral, (repeat + 0.75f) / StripeRepeat);
                projected.Add((light, dark));
            }
            return new GripStripeProbe(projected.ToArray());
        }

        internal GripStripeMeasurement Measure(Color32[] pixels, int width, int height)
        {
            int pairCount = 0;
            int contrastingPairs = 0;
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
                if (light.Value - dark.Value >= 0.035d)
                    contrastingPairs++;
                pairCount++;
            }
            if (pairCount == 0)
                return new GripStripeMeasurement(0, 0, 0d, 0d);
            return new GripStripeMeasurement(pairCount, contrastingPairs, lightSum / pairCount, darkSum / pairCount);
        }

        private static Vector2 ProjectV(Camera camera, Transform grip, Vector2 lateral, float v)
        {
            Vector3 local = new Vector3(lateral.x, lateral.y, (v - 1f) * CylinderLengthMetres);
            Vector3 viewport = camera.WorldToViewportPoint(grip.TransformPoint(local));
            Rect rect = camera.rect;
            return new Vector2(rect.x + rect.width * viewport.x, rect.y + rect.height * viewport.y);
        }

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
    }

    internal sealed class GripStripeMeasurement
    {
        internal GripStripeMeasurement(int pairs, int contrastingPairs, double lightLuma, double darkLuma)
        {
            Pairs = pairs;
            ContrastingPairs = contrastingPairs;
            LightLuma = lightLuma;
            DarkLuma = darkLuma;
        }

        public int Pairs { get; }
        public int ContrastingPairs { get; }
        public double LightLuma { get; }
        public double DarkLuma { get; }
        public bool Matches => Pairs == 9 && ContrastingPairs >= 6 && LightLuma - DarkLuma >= 0.04d;
    }
}
