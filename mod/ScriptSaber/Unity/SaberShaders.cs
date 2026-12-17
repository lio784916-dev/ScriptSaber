using System;
using System.Collections.Generic;
using System.IO;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.SceneManagement;

namespace ScriptSaber.Unity
{
    /// <summary>
    /// Loads the surface, trail, particle, and viewer shaders from the single embedded shader bundle.
    /// </summary>
    internal sealed class SaberShaders : IDisposable
    {
        private static readonly int BaseColorLinear = Shader.PropertyToID("_BaseColorLinear");
        private const string ResourceName = "ScriptSaber.Shaders.bundle";
        private const string SurfaceAssetName = "scriptsaber/surface.shader";
        private const string SurfaceShaderName = "ScriptSaber/Surface";
        private const string TrailAssetName = "scriptsaber/trail.shader";
        private const string TrailShaderName = "ScriptSaber/Trail";
        private const string NotesReflectionName = "NotesReflection";
        // The smallest mip has mean linear luminance 0.245. See the rendering contract.
        private const float ReflectionGain = 1.92f;
        private static readonly int NoteReflectionSlot = Shader.PropertyToID("_EnvironmentReflectionCube");
        internal static readonly int ReflectionCube = Shader.PropertyToID("_SurfaceReflectionCube");
        internal static readonly int ReflectionParams = Shader.PropertyToID("_SurfaceReflectionParams");
        private static readonly int ReflectionDecode = Shader.PropertyToID("_SurfaceReflectionDecode");

        private Shader? ui;
        private AssetBundle? bundle;
        private Shader? surface;
        private Shader? trail, particle;
        private Cubemap? notesReflection;
        private Vector4 reflectionDecode;
        private bool searchedForReflection;
        private readonly List<Material> waitingForReflection = new List<Material>();

        internal Material CreateSurfaceMaterial()
        {
            EnsureLoaded();
            if (notesReflection == null && !searchedForReflection)
                FindNotesReflection();

            var material = new Material(surface!);
            try
            {
                material.SetMatrix("_InversePlacement", Matrix4x4.identity);
                material.SetFloat("_GammaOutput", QualitySettings.activeColorSpace == ColorSpace.Gamma ? 1f : 0f);
                if (notesReflection != null)
                    SetReflection(material, notesReflection);
                else
                {
                    waitingForReflection.RemoveAll(pending => pending == null);
                    waitingForReflection.Add(material);
                }
                return material;
            }
            catch
            {
                UnityEngine.Object.Destroy(material);
                throw;
            }
        }

        internal void OnSceneLoaded(Scene scene, LoadSceneMode mode)
        {
            if (notesReflection != null)
                return;

            searchedForReflection = false;
            waitingForReflection.RemoveAll(material => material == null);
            if (waitingForReflection.Count > 0)
                FindNotesReflection();
        }

        private void FindNotesReflection()
        {
            searchedForReflection = true;
            foreach (var probe in Resources.FindObjectsOfTypeAll<ReflectionProbe>())
            {
                if (probe.gameObject.scene.isLoaded && probe.mode == ReflectionProbeMode.Custom
                    && probe.customBakedTexture is Cubemap cube
                    && cube.name == NotesReflectionName)
                {
                    UseReflection(cube, probe.textureHDRDecodeValues);
                    return;
                }
            }

            // Note materials can already be loaded while an additive environment scene is being activated.
            Shader noteHd = Shader.Find("Custom/NoteHD");
            Shader noteLw = Shader.Find("Custom/NoteLW");
            foreach (var material in Resources.FindObjectsOfTypeAll<Material>())
            {
                Shader shader = material.shader;
                if (shader != null && (shader == noteHd || shader == noteLw) && material.HasProperty(NoteReflectionSlot)
                    && material.GetTexture(NoteReflectionSlot) is Cubemap cube && cube.name == NotesReflectionName)
                {
                    UseReflection(cube, new Vector4(1f, 1f, 0f, 0f));
                    return;
                }
            }
        }

        private void UseReflection(Cubemap cube, Vector4 decode)
        {
            notesReflection = cube;
            reflectionDecode = decode;
            foreach (var material in waitingForReflection)
                if (material != null)
                    SetReflection(material, cube);
            waitingForReflection.Clear();
        }

        private void SetReflection(Material material, Cubemap cube)
        {
            material.SetTexture(ReflectionCube, cube);
            material.SetVector(ReflectionDecode, reflectionDecode);
            material.SetVector(ReflectionParams, new Vector4(cube.mipmapCount - 1, ReflectionGain, 0f, 0f));
        }

        internal Material CreateParticleMaterial(bool overlay)
        {
            EnsureLoaded();
            var material = new Material(particle!);
            material.SetFloat("_GammaOutput", QualitySettings.activeColorSpace == ColorSpace.Gamma ? 1f : 0f);
            material.SetFloat("_Overlay", overlay ? 1f : 0f);
            material.SetFloat("_DstBlend", (float)(overlay ? BlendMode.OneMinusSrcAlpha : BlendMode.One));
            material.SetFloat("_ColorMask", (float)(overlay
                ? ColorWriteMask.Red | ColorWriteMask.Green | ColorWriteMask.Blue : ColorWriteMask.All));
            material.renderQueue = (int)RenderQueue.Transparent + (overlay ? 2 : 1);
            return material;
        }

        internal Material CreateTrailMaterial(string name, bool alphaBlend)
        {
            EnsureLoaded();
            var material = new Material(trail!);
            try
            {
                material.name = $"{name} trail material";
                material.SetFloat("_GammaOutput", QualitySettings.activeColorSpace == ColorSpace.Gamma ? 1f : 0f);
                // Additive writes RGBA in one pass; alpha overlays RGB and adds Bloom alpha in the second pass.
                material.SetFloat("_DstBlend", (float)(alphaBlend ? BlendMode.OneMinusSrcAlpha : BlendMode.One));
                material.SetFloat("_ColorMask", (float)(alphaBlend
                    ? ColorWriteMask.Red | ColorWriteMask.Green | ColorWriteMask.Blue
                    : ColorWriteMask.All));
                material.SetFloat("_BloomMask", alphaBlend ? (float)ColorWriteMask.Alpha : 0f);
                material.renderQueue = (int)RenderQueue.Transparent;
                return material;
            }
            catch
            {
                UnityEngine.Object.Destroy(material);
                throw;
            }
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
                particle = LoadShader(loaded, "scriptsaber/particle.shader", "ScriptSaber/Particle");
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

            SetFeature(material, "SS_COLOR_NOISE", settings.TextureKind == ColorTextureKind.Noise);
            SetFeature(material, "SS_NORMAL_NOISE", settings.Unlit == 0 && settings.NormalKind != 0 && settings.NormalHeight > 0f);
            SetFeature(material, "SS_UNLIT", settings.Unlit != 0);
            material.SetVector("_Optics", new Vector4(settings.Metallic, settings.Roughness, settings.Fresnel, 0f));
            material.SetFloat("_Emission", settings.Emission);
            material.SetFloat("_Bloom", settings.Bloom);
        }

        private static void SetFeature(Material material, string keyword, bool enabled)
        {
            if (enabled) material.EnableKeyword(keyword);
            else material.DisableKeyword(keyword);
        }

        internal static void SetBaseColor(Material material, Color srgb) =>
            material.SetVector(BaseColorLinear, LinearRgb(srgb));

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

        internal static Vector4 LinearRgb(Color srgb) =>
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
            trail = particle = null;
            ui = null;
            notesReflection = null;
            waitingForReflection.Clear();
        }
    }
}
