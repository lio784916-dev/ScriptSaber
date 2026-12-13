using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Checks.Surface
{
    /// <summary>Measures flat, untextured triangles actually drawn by the gameplay camera.</summary>
    internal sealed class SurfacePixelProbe : IDisposable
    {
        private Texture2D? source;

        internal int Frame { get; private set; } = -1;

        internal void Capture(RenderTexture input)
        {
            Dispose();
            var readbackTarget = RenderTextureReadback.SaveActive();
            bool previousSrgbWrite = GL.sRGBWrite;
            var linear = RenderTexture.GetTemporary(input.width, input.height, 0,
                RenderTextureFormat.ARGBFloat, RenderTextureReadWrite.Linear);
            try
            {
                GL.sRGBWrite = false;
                Graphics.Blit(input, linear);
                RenderTexture.active = linear;
                source = new Texture2D(input.width, input.height, TextureFormat.RGBAFloat, false, true);
                RenderTextureReadback.ReadActivePixels(source, input.width, input.height, recalculateMipMaps: false);
                Frame = Time.frameCount;
            }
            finally
            {
                GL.sRGBWrite = previousSrgbWrite;
                readbackTarget.RestoreActive();
                RenderTexture.ReleaseTemporary(linear);
            }
        }

        internal static float[] MeasureWinding()
        {
            Shader shader = Object.FindObjectsOfType<MeshRenderer>()
                .First(renderer => SaberVisual.IsReplacementRenderer(renderer)).sharedMaterial.shader;
            var material = new Material(shader);
            var mesh = new Mesh
            {
                vertices = new[]
                {
                    new Vector3(-0.9f, -0.8f, 0.5f), new Vector3(-0.5f, 0.8f, 0.5f), new Vector3(-0.1f, -0.8f, 0.5f),
                    new Vector3(0.1f, -0.8f, 0.5f), new Vector3(0.5f, 0.8f, 0.5f), new Vector3(0.9f, -0.8f, 0.5f),
                },
                triangles = new[] { 0, 1, 2, 3, 5, 4 },
                normals = Enumerable.Repeat(Vector3.forward, 6).ToArray(),
                uv = new Vector2[6],
            };
            var target = RenderTexture.GetTemporary(16, 16, 0,
                RenderTextureFormat.ARGB32, RenderTextureReadWrite.Linear);
            var pixels = new Texture2D(16, 16, TextureFormat.RGBA32, false, true);
            var readbackTarget = RenderTextureReadback.SaveActive();
            try
            {
                using var commands = new CommandBuffer();
                commands.SetRenderTarget(target);
                commands.ClearRenderTarget(false, true, Color.clear);
                commands.SetViewProjectionMatrices(Matrix4x4.identity, Matrix4x4.identity);
                commands.DrawMesh(mesh, Matrix4x4.identity, material, 0, 0);
                Graphics.ExecuteCommandBuffer(commands);
                RenderTextureReadback.ReadPixels(target, pixels, recalculateMipMaps: false);
                return new[] { pixels.GetPixel(4, 7).maxColorComponent, pixels.GetPixel(12, 7).maxColorComponent };
            }
            finally
            {
                readbackTarget.RestoreActive();
                RenderTexture.ReleaseTemporary(target);
                Object.Destroy(pixels);
                Object.Destroy(mesh);
                Object.Destroy(material);
            }
        }

        internal object[] Measure(int frame, CameraSnapshot camera, int width, int height,
            PartSurfaceObservation[] left, PartSurfaceObservation[] right, Color32[] display,
            IReadOnlyList<RequiredPartPixels> requested)
        {
            if (source == null || Frame != frame)
                return Array.Empty<object>();

            var triangles = new List<Triangle>();
            int[] leftStarts = PartSurfaceObservation.AppendTriangles(left, triangles);
            int[] rightStarts = PartSurfaceObservation.AppendTriangles(right, triangles);
            return MeasureHand("left", left, leftStarts).Concat(
                MeasureHand("right", right, rightStarts)).ToArray();

            IEnumerable<object> MeasureHand(string hand, PartSurfaceObservation[] parts, int[] starts)
            {
                for (int i = 0; i < parts.Length; i++)
                {
                    PartObservation part = parts[i].Part;
                    SurfaceObservation? material = parts[i].Surface?.Observed;
                    if (!requested.Any(target => target.ToString() == part.Kind + "." + part.Name)
                        || material == null
                        || material.StripeParams[0] != 0 || material.ColorNoiseParams[0] != 0
                        || material.NormalNoiseParams[0] != 0 || part.MaterialRgba == null
                        || part.ExpectedMaterialRgba == null)
                        continue;

                    int end = i + 1 < parts.Length ? starts[i + 1]
                        : hand == "left" && rightStarts.Length > 0 ? rightStarts[0] : triangles.Count;
                    if (FindPoint(camera, triangles, starts[i], end, part, width, height)
                        is (int x, int y, Vector3 normal))
                    {
                        Color linear = MeanLinear(source!, x, y, width, height);
                        Color srgb = MeanDisplay(display, x, y, width);
                        yield return new
                        {
                            hand, part = part.Kind + "." + part.Name, x, y,
                            normal = UnityValues.Components(normal),
                            baseColor = part.ExpectedMaterialRgba.Take(3).ToArray(),
                            optics = material.Optics.Take(3).ToArray(),
                            unlit = material.Unlit > 0f,
                            emission = material.Emission,
                            bloom = material.Bloom,
                            linear = UnityValues.Rgba(linear),
                            srgb = UnityValues.Rgba(srgb).Take(3).ToArray(),
                            halo = ReadHalo(camera, width, height, triangles, display, x, y),
                        };
                    }
                }
            }
        }

        private static (int X, int Y, Vector3 Normal)? FindPoint(CameraSnapshot camera,
            IReadOnlyList<Triangle> triangles, int begin, int end, PartObservation part, int width, int height)
        {
            Rect viewport = camera.Rect;
            (int, int, Vector3)? best = null;
            float bestFacing = 0.5f;
            for (int i = begin; i < end; i++)
            {
                if (!part.FlatTriangle(i - begin))
                    continue;
                var triangle = triangles[i];
                Vector3 center = (triangle.A + triangle.B + triangle.C) / 3f;
                Vector3 normal = triangle.Normal.normalized;
                Vector3 view = camera.WorldToViewportPoint(center);
                float facing = Vector3.Dot(normal, (camera.Position - center).normalized);
                if (facing <= bestFacing || view.z <= 0f)
                    continue;
                int x = Mathf.FloorToInt((viewport.x + viewport.width * view.x) * width);
                int y = Mathf.FloorToInt((viewport.y + viewport.height * view.y) * height);
                if (x < 2 || x >= width - 2 || y < 2 || y >= height - 2
                    || !Interior(camera, triangles, i, x, y, width, height))
                    continue;
                bestFacing = facing;
                best = (x, y, camera.ViewNormal(normal));
            }
            return best;
        }

        private static bool Interior(CameraSnapshot camera, IReadOnlyList<Triangle> triangles,
            int target, int x, int y, int width, int height)
        {
            for (int dy = -2; dy <= 2; dy += 4)
            for (int dx = -2; dx <= 2; dx += 4)
            {
                Vector3 ray = camera.PixelDirection(x + dx, y + dy, width, height);
                if (!TriangleGeometry.Intersect(camera.Position, ray, triangles[target], out float distance, out _, out _))
                    return false;
                for (int i = 0; i < triangles.Count; i++)
                {
                    if (i != target && TriangleGeometry.Intersect(camera.Position, ray, triangles[i],
                        out float other, out _, out _) && other < distance - 0.0005f)
                        return false;
                }
            }
            return true;
        }

        private object[] ReadHalo(CameraSnapshot camera, int width, int height, IReadOnlyList<Triangle> triangles,
            Color32[] display, int x, int y)
        {
            var points = new List<object>();
            foreach (int direction in new[] { -1, 1 })
            {
                int outsideRun = 0;
                for (int distance = 1; distance <= 160; distance++)
                {
                    int column = x + distance * direction;
                    if (column < 2 || column >= width - 2)
                        break;
                    Vector3 ray = camera.PixelDirection(column, y, width, height);
                    bool hits = triangles.Any(triangle =>
                        TriangleGeometry.Intersect(camera.Position, ray, triangle, out _, out _, out _));
                    if (hits)
                    {
                        outsideRun = 0;
                        continue;
                    }
                    if (++outsideRun < 8)
                        continue;

                    Color linear = MeanLinear(source!, column, y, width, height);
                    Color srgb = MeanDisplay(display, column, y, width);
                    points.Add(new { x = column, y, linear = UnityValues.Rgba(linear),
                        srgb = UnityValues.Rgba(srgb).Take(3).ToArray() });
                    if (outsideRun >= 12)
                        break;
                }
            }
            return points.ToArray();
        }

        private static Color MeanLinear(Texture2D texture, int x, int y, int width, int height)
        {
            // The effect's input may render at a different resolution from the display.
            Color sum = new Color(0f, 0f, 0f, 0f);
            for (int dy = -1; dy <= 1; dy++)
            for (int dx = -1; dx <= 1; dx++)
            {
                int sourceX = (int)((x + dx + 0.5f) * texture.width / width);
                int sourceY = (int)((y + dy + 0.5f) * texture.height / height);
                sum += texture.GetPixel(sourceX, sourceY);
            }
            return sum / 9f;
        }

        private static Color MeanDisplay(Color32[] pixels, int x, int y, int width)
        {
            Color sum = new Color(0f, 0f, 0f, 0f);
            for (int dy = -1; dy <= 1; dy++)
            for (int dx = -1; dx <= 1; dx++)
                sum += (Color)pixels[(y + dy) * width + x + dx];
            return sum / 9f;
        }

        public void Dispose()
        {
            if (source != null)
                Object.Destroy(source);
            source = null;
            Frame = -1;
        }
    }
}
