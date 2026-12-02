using System;
using System.IO;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber
{
    /// <summary>
    /// Loads the surface and trail shaders from the single embedded shader bundle.
    /// </summary>
    internal sealed class SaberShaders : IDisposable
    {
        private const string ResourceName = "ScriptSaber.Shaders.bundle";
        private const string SurfaceAssetName = "scriptsaber/surface.shader";
        private const string SurfaceShaderName = "ScriptSaber/Surface";
        private const string TrailAssetName = "scriptsaber/trail.shader";
        private const string TrailShaderName = "ScriptSaber/Trail";

        private AssetBundle? bundle;
        private Shader? surface;
        private Shader? trail;

        internal Shader SurfaceShader()
        {
            EnsureLoaded();
            return surface!;
        }

        internal Shader TrailShader()
        {
            EnsureLoaded();
            return trail!;
        }

        private void EnsureLoaded()
        {
            if (bundle != null)
                return;

            using Stream stream = typeof(SaberShaders).Assembly.GetManifestResourceStream(ResourceName)
                ?? throw new InvalidOperationException("The ScriptSaber shader bundle is missing.");
            using var reader = new BinaryReader(stream);
            int length = checked((int)stream.Length);
            byte[] bytes = reader.ReadBytes(length);
            if (bytes.Length != length)
                throw new EndOfStreamException("The ScriptSaber shader bundle was truncated.");

            AssetBundle loaded = AssetBundle.LoadFromMemory(bytes);
            if (loaded == null)
                throw new InvalidOperationException("Unity could not load the ScriptSaber shader bundle.");
            try
            {
                Shader surfaceCandidate = LoadShader(loaded, SurfaceAssetName, SurfaceShaderName);
                Shader trailCandidate = LoadShader(loaded, TrailAssetName, TrailShaderName);
                bundle = loaded;
                surface = surfaceCandidate;
                trail = trailCandidate;
            }
            catch
            {
                loaded.Unload(true);
                throw;
            }
        }

        private static Shader LoadShader(AssetBundle bundle, string assetName, string shaderName)
        {
            Shader candidate = bundle.LoadAsset<Shader>(assetName);
            if (candidate == null || candidate.name != shaderName || !candidate.isSupported)
                throw new InvalidOperationException(
                    $"The ScriptSaber {shaderName} shader is unavailable on this renderer.");
            return candidate;
        }

        internal static void Configure(Material material, MeshSurface surface)
        {
            SurfaceEffects effects = surface.Effects;
            if ((effects & SurfaceEffects.Stripes) != 0)
            {
                material.SetVector("_StripeParams", new Vector4(surface.StripeRepeat, surface.StripeAxis, 0f, 0f));
                material.SetColor("_StripeColorA", ColorFromSrgb(surface.StripeColorA));
                material.SetColor("_StripeColorB", ColorFromSrgb(surface.StripeColorB));
            }
            if ((effects & SurfaceEffects.ColorNoise) != 0)
            {
                material.SetVector("_NoiseColorParams",
                    new Vector4(surface.ColorNoiseScale, surface.NoiseRangeMin, surface.NoiseRangeMax, 0f));
                material.SetVector("_NoiseColorSeed", Seed(surface.ColorNoiseSeed));
            }
            if ((effects & SurfaceEffects.NormalNoise) != 0)
            {
                material.SetVector("_NoiseNormalParams", new Vector4(surface.NormalNoiseScale, surface.NormalHeight, 0f, 0f));
                material.SetVector("_NoiseNormalSeed", Seed(surface.NormalNoiseSeed));
            }
            if ((effects & SurfaceEffects.MatCap) != 0)
            {
                material.SetFloat("_MatCapEnabled", 1f);
                material.SetColor("_MatCapColor", ColorFromSrgb(surface.MatCapColor));
                if (surface.LightCount > 0)
                {
                    material.SetVector("_MatCapLight0", LightDirection(surface.Light0));
                    material.SetColor("_MatCapLight0Color", ColorFromSrgb(surface.Light0.ColorSrgb));
                }
                if (surface.LightCount > 1)
                {
                    material.SetVector("_MatCapLight1", LightDirection(surface.Light1));
                    material.SetColor("_MatCapLight1Color", ColorFromSrgb(surface.Light1.ColorSrgb));
                }
                material.SetVector("_MatCapLightIntensities", new Vector4(
                    surface.LightCount > 0 ? surface.Light0.Intensity : 0f,
                    surface.LightCount > 1 ? surface.Light1.Intensity : 0f, 0f, 0f));
            }
        }

        internal static Color ColorFromSrgb(uint color) =>
            new Color32((byte)(color >> 16), (byte)(color >> 8), (byte)color, 255);

        private static Vector4 LightDirection(SurfaceLight light) =>
            new Vector4(light.DirectionX, light.DirectionY, light.DirectionZ, light.CosWidth);

        private static Vector4 Seed(uint seed) => new Vector4(seed & 0xFFFF, seed >> 16, 0f, 0f);

        public void Dispose()
        {
            if (bundle != null)
                bundle.Unload(true);
            bundle = null;
            surface = null;
            trail = null;
        }
    }
}
