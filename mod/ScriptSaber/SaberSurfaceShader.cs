using System;
using System.IO;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber
{
    internal sealed class SaberSurfaceShader : IDisposable
    {
        private const string ResourceName = "ScriptSaber.Surface.bundle";
        private const string AssetName = "scriptsaber/surface.shader";
        private const string ShaderName = "ScriptSaber/Surface";

        private AssetBundle? bundle;
        private Shader? shader;

        internal Shader Load()
        {
            if (shader != null)
                return shader;

            using Stream stream = typeof(SaberSurfaceShader).Assembly.GetManifestResourceStream(ResourceName)
                ?? throw new InvalidOperationException("The ScriptSaber surface shader bundle is missing.");
            using var reader = new BinaryReader(stream);
            int length = checked((int)stream.Length);
            byte[] bytes = reader.ReadBytes(length);
            if (bytes.Length != length)
                throw new EndOfStreamException("The ScriptSaber surface shader bundle was truncated.");

            AssetBundle loaded = AssetBundle.LoadFromMemory(bytes);
            if (loaded == null)
                throw new InvalidOperationException("Unity could not load the ScriptSaber surface shader bundle.");
            try
            {
                Shader candidate = loaded.LoadAsset<Shader>(AssetName);
                if (candidate == null || candidate.name != ShaderName || !candidate.isSupported)
                    throw new InvalidOperationException("The ScriptSaber surface shader is unavailable on this renderer.");
                bundle = loaded;
                shader = candidate;
                return candidate;
            }
            catch
            {
                loaded.Unload(true);
                throw;
            }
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
            shader = null;
        }
    }
}
