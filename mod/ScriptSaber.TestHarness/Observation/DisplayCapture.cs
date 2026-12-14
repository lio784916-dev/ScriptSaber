using System;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Observation
{
    internal readonly struct Screenshot : IDisposable
    {
        private readonly Texture2D texture;

        private Screenshot(Texture2D texture) => this.texture = texture;

        internal static Screenshot Capture(string image)
        {
            var texture = ScreenCapture.CaptureScreenshotAsTexture();
            if (texture == null)
                throw new InvalidOperationException($"Unity did not return {image}.");
            if (texture.width <= 0 || texture.height <= 0)
            {
                Object.Destroy(texture);
                throw new InvalidOperationException($"Unity returned an empty image for {image}.");
            }
            return new Screenshot(texture);
        }

        internal int Width => texture.width;
        internal int Height => texture.height;
        internal Color32[] GetPixels32() => texture.GetPixels32();
        internal byte[] EncodePng(Color32[] pixels) => DisplayCapture.EncodeDisplayPng(texture, pixels);

        public void Dispose() => Object.Destroy(texture);
    }

    internal static class DisplayCapture
    {
        internal static void WriteScreenshot(string name, Action<string, byte[]> write)
        {
            using var screenshot = Screenshot.Capture(name);
            write(name, screenshot.EncodePng(screenshot.GetPixels32()));
        }

        internal static byte[] EncodeDisplayPng(Texture2D screenshot, Color32[] pixels) =>
            EncodeDisplayPng(pixels, screenshot.width, screenshot.height);

        internal static byte[] EncodeDisplayPng(Color32[] pixels, int width, int height)
        {
            // The desktop presents the backbuffer RGB; its unused alpha would make the PNG transparent.
            var rgb = new byte[checked(pixels.Length * 3)];
            for (int index = 0; index < pixels.Length; index++)
            {
                rgb[index * 3] = pixels[index].r;
                rgb[index * 3 + 1] = pixels[index].g;
                rgb[index * 3 + 2] = pixels[index].b;
            }

            var opaque = new Texture2D(width, height, TextureFormat.RGB24, false);
            try
            {
                opaque.LoadRawTextureData(rgb);
                opaque.Apply(false, false);
                byte[] png = opaque.EncodeToPNG();
                if (png == null || png.Length == 0)
                    throw new InvalidOperationException("Unity did not encode the gameplay frame.");
                return png;
            }
            finally
            {
                Object.Destroy(opaque);
            }
        }
    }
}
