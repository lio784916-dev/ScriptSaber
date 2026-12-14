using System;
using UnityEngine;
using UnityEngine.Experimental.Rendering;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Observation.Probes
{
    internal static class CubeFaceReadback
    {
        [ThreadStatic] private static bool reading;
        internal static bool Reading => reading;

        private const int ImageFaceSize = 64;
        private static readonly CubemapFace[] Faces =
        {
            CubemapFace.PositiveX, CubemapFace.NegativeX, CubemapFace.PositiveY,
            CubemapFace.NegativeY, CubemapFace.PositiveZ, CubemapFace.NegativeZ,
        };

        internal static object[] Measure(Texture cube, string imagePrefix, Action<string, byte[]> write)
        {
            // Keep the coarse mip at least four texels wide when possible for block-compressed staging textures.
            int coarseMip = Math.Min(4, Math.Max(1, cube.mipmapCount - 3));
            if (cube.mipmapCount < 2)
                return new[] { MeasureMip(cube, 0, imagePrefix, write) };
            return new[] { MeasureMip(cube, 0, imagePrefix, write), MeasureMip(cube, coarseMip, imagePrefix, write) };
        }

        private static object MeasureMip(Texture cube, int mip, string imagePrefix, Action<string, byte[]> write)
        {
            try
            {
                var faces = ReadFaces(cube, mip, out int size);
                var statistics = new object[Faces.Length];
                for (int index = 0; index < Faces.Length; index++)
                    statistics[index] = Summarize(Faces[index], faces[index]);

                string image = $"{imagePrefix}-mip{mip}.png";
                write(image, EncodeStrip(faces, size));
                return new { mip, sampleSize = size, faces = statistics, image };
            }
            catch (Exception error)
            {
                return new { mip, error = $"{error.GetType().Name}: {error.Message}" };
            }
        }

        private static Color[][] ReadFaces(Texture cube, int mip, out int sampleSize)
        {
            var required = CopyTextureSupport.Basic | CopyTextureSupport.DifferentTypes;
            if (cube is RenderTexture)
                required |= CopyTextureSupport.RTToTexture;
            if ((SystemInfo.copyTextureSupport & required) != required)
                throw new NotSupportedException($"GPU face copy requires {required}, available {SystemInfo.copyTextureSupport}.");
            if (mip >= cube.mipmapCount || !SystemInfo.SupportsRenderTextureFormat(RenderTextureFormat.ARGBFloat)
                || !SystemInfo.SupportsTextureFormat(TextureFormat.RGBAFloat))
                throw new NotSupportedException("The requested mip or floating-point readback format is unavailable.");

            int width = Math.Max(1, cube.width >> mip);
            sampleSize = Math.Min(ImageFaceSize, width);
            Texture2D? faceTexture = null;
            RenderTexture? output = null;
            Texture2D? readback = null;
            var readbackTarget = RenderTextureReadback.SaveActive();
            bool previousSrgb = GL.sRGBWrite;
            string? gpuError = null;
            void RecordError(string message, string stack, LogType type)
            {
                if (type == LogType.Error || type == LogType.Exception || type == LogType.Assert)
                    gpuError ??= message;
            }

            Application.logMessageReceived += RecordError;
            reading = true;
            try
            {
                // The same-format copy works without CPU access. Sampling the 2D face lets Unity decode sRGB
                // and lets the floating-point readback retain HDR values.
                faceTexture = new Texture2D(width, width, cube.graphicsFormat,
                    TextureCreationFlags.IgnoreMipmapLimit | TextureCreationFlags.DontInitializePixels)
                {
                    filterMode = FilterMode.Bilinear,
                    wrapMode = TextureWrapMode.Clamp,
                };
                faceTexture.Apply(false, true);
                bool decodeSrgb = cube.isDataSRGB && !GraphicsFormatUtility.IsSRGBFormat(faceTexture.graphicsFormat);
                output = RenderTexture.GetTemporary(sampleSize, sampleSize, 0, RenderTextureFormat.ARGBFloat, RenderTextureReadWrite.Linear);
                readback = new Texture2D(sampleSize, sampleSize, TextureFormat.RGBAFloat, false, true);
                GL.sRGBWrite = false;
                var faces = new Color[Faces.Length][];
                for (int index = 0; index < Faces.Length; index++)
                {
                    var face = Faces[index];
                    Graphics.CopyTexture(cube, (int)face, mip, faceTexture, 0, 0);
                    if (gpuError != null)
                        throw new InvalidOperationException($"{face} copy: {gpuError}");
                    Graphics.Blit(faceTexture, output);
                    RenderTextureReadback.ReadPixels(output, readback, recalculateMipMaps: false);
                    if (gpuError != null)
                        throw new InvalidOperationException($"{face} readback: {gpuError}");
                    var pixels = readback.GetPixels();
                    if (decodeSrgb)
                    {
                        for (int pixel = 0; pixel < pixels.Length; pixel++)
                            pixels[pixel] = pixels[pixel].linear;
                    }
                    faces[index] = pixels;
                }
                return faces;
            }
            finally
            {
                reading = false;
                Application.logMessageReceived -= RecordError;
                GL.sRGBWrite = previousSrgb;
                readbackTarget.RestoreActive();
                if (output != null) RenderTexture.ReleaseTemporary(output);
                if (faceTexture != null) Object.Destroy(faceTexture);
                if (readback != null) Object.Destroy(readback);
            }
        }

        private static object Summarize(CubemapFace face, Color[] pixels)
        {
            double red = 0, green = 0, blue = 0, mean = 0, sumSquared = 0;
            for (int index = 0; index < pixels.Length; index++)
            {
                Color color = pixels[index];
                if (!UnityValues.Finite(color.r) || !UnityValues.Finite(color.g) || !UnityValues.Finite(color.b))
                    throw new InvalidOperationException($"{face} readback contains non-finite RGB values.");
                red += color.r;
                green += color.g;
                blue += color.b;
                double luminance = 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;
                double delta = luminance - mean;
                mean += delta / (index + 1);
                sumSquared += delta * (luminance - mean);
            }
            return new
            {
                face = face.ToString(),
                meanLinearRgb = new[] { red / pixels.Length, green / pixels.Length, blue / pixels.Length },
                luminanceStdDev = Math.Sqrt(Math.Max(0, sumSquared / pixels.Length)),
            };
        }

        private static byte[] EncodeStrip(Color[][] faces, int size)
        {
            int width = Faces.Length * ImageFaceSize;
            var pixels = new Color32[width * ImageFaceSize];
            for (int face = 0; face < faces.Length; face++)
            {
                for (int y = 0; y < ImageFaceSize; y++)
                {
                    for (int x = 0; x < ImageFaceSize; x++)
                    {
                        Color color = faces[face][y * size / ImageFaceSize * size + x * size / ImageFaceSize].gamma;
                        color.a = 1;
                        pixels[y * width + face * ImageFaceSize + x] = color;
                    }
                }
            }

            return DisplayCapture.EncodeDisplayPng(pixels, width, ImageFaceSize);
        }
    }
}
