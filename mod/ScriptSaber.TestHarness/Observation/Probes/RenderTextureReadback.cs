using UnityEngine;

namespace ScriptSaber.TestHarness.Observation.Probes
{
    internal readonly struct RenderTextureReadback
    {
        private readonly RenderTexture? previous;

        private RenderTextureReadback(RenderTexture? previous) => this.previous = previous;

        internal static RenderTextureReadback SaveActive() => new RenderTextureReadback(RenderTexture.active);

        internal static void ReadPixels(RenderTexture source, Texture2D destination, bool recalculateMipMaps)
        {
            RenderTexture.active = source;
            ReadActivePixels(destination, source.width, source.height, recalculateMipMaps);
        }

        internal static void ReadActivePixels(Texture2D destination, int width, int height, bool recalculateMipMaps) =>
            destination.ReadPixels(new Rect(0, 0, width, height), 0, 0, recalculateMipMaps);

        internal void RestoreActive() => RenderTexture.active = previous;
    }
}
