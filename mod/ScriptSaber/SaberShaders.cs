using System;
using System.IO;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber
{
    /// <summary>
    /// Loads the surface, trail, and viewer shaders from the single embedded shader bundle.
    /// </summary>
    internal sealed class SaberShaders : IDisposable
    {
        private const string ResourceName = "ScriptSaber.Shaders.bundle";
        private const string SurfaceAssetName = "scriptsaber/surface.shader";
        private const string SurfaceShaderName = "ScriptSaber/Surface";
        private const string TrailAssetName = "scriptsaber/trail.shader";
        private const string TrailShaderName = "ScriptSaber/Trail";

        private Shader? ui;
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

        internal Shader UiShader()
        {
            EnsureLoaded();
            return ui!;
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
                ui = LoadShader(loaded, "scriptsaber/ui.shader", "ScriptSaber/Ui");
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

        internal static void Configure(Material material, MeshMaterial settings)
        {
            if (settings.TextureKind == ColorTextureKind.Stripes)
            {
                material.SetVector("_StripeParams", new Vector4(settings.StripeRepeat, settings.StripeAxis, 0f, 0f));
                material.SetVector("_StripeColorA", LinearRgb(ColorFromSrgb(settings.StripeColorA)));
                material.SetVector("_StripeColorB", LinearRgb(ColorFromSrgb(settings.StripeColorB)));
            }
            else material.SetVector("_StripeParams", Vector4.zero);
            if (settings.TextureKind == ColorTextureKind.Noise)
            {
                material.SetVector("_NoiseColorParams",
                    new Vector4(settings.ColorNoiseScale, settings.NoiseRangeMin, settings.NoiseRangeMax, 0f));
                material.SetVector("_NoiseColorSeed", Seed(settings.ColorNoiseSeed));
            }
            else material.SetVector("_NoiseColorParams", new Vector4(0f, 1f, 1f, 0f));
            if (settings.NormalKind != 0)
            {
                material.SetVector("_NoiseNormalParams", new Vector4(settings.NormalNoiseScale, settings.NormalHeight, 0f, 0f));
                material.SetVector("_NoiseNormalSeed", Seed(settings.NormalNoiseSeed));
            }
            else material.SetVector("_NoiseNormalParams", Vector4.zero);

            material.SetFloat("_LightingEnabled", settings.LightingEnabled);
            material.SetVector("_Optics", new Vector4(settings.Metallic, settings.Roughness, settings.Fresnel, 0f));
            material.SetFloat("_Emission", settings.Emission);
            material.SetFloat("_Bloom", settings.Bloom);
            // The bundle project's color space can differ from the game loading it.
            material.SetFloat("_GammaOutput", QualitySettings.activeColorSpace == ColorSpace.Gamma ? 1f : 0f);
        }

        internal static void SetBaseColor(Material material, Color srgb) =>
            material.SetVector("_BaseColorLinear", LinearRgb(srgb));

        internal static Color ColorFromSrgb(uint color) =>
            new Color32((byte)color, (byte)(color >> 8), (byte)(color >> 16), (byte)(color >> 24));

        internal static Color ResolveColor(BladeColorSource source, uint color, Color player) =>
            source == BladeColorSource.PlayerColor ? player : ColorFromSrgb(color);

        internal static uint Rgba(Color32 color) =>
            (uint)color.r | ((uint)color.g << 8) | ((uint)color.b << 16) | ((uint)color.a << 24);

        internal static string FormatRgb(Color srgb)
        {
            Color32 bytes = srgb;
            return $"#{bytes.r:X2}{bytes.g:X2}{bytes.b:X2}";
        }

        private static Vector4 LinearRgb(Color srgb) =>
            new Vector4(LinearChannel(srgb.r), LinearChannel(srgb.g), LinearChannel(srgb.b), 0f);

        private static float LinearChannel(float srgb) =>
            srgb <= 0.04045f ? srgb / 12.92f : Mathf.Pow((srgb + 0.055f) / 1.055f, 2.4f);

        private static Vector4 Seed(uint seed) => new Vector4(seed & 0xFFFF, seed >> 16, 0f, 0f);

        public void Dispose()
        {
            if (bundle != null)
                bundle.Unload(true);
            bundle = null;
            surface = null;
            trail = null;
            ui = null;
        }
    }
}
