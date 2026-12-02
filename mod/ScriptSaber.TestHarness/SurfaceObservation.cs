using System;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    /// <summary>
    /// The surface properties of one part's material, compared with the expectation derived from the
    /// core's <see cref="Interop.MeshSurface"/>.
    /// </summary>
    internal sealed class SurfaceComparison
    {
        internal SurfaceComparison(string? shader, Material material, SurfaceExpectation expected)
        {
            Expected = expected;
            if (shader == SurfaceObservation.ShaderName && AllProperties(material))
                Observed = new SurfaceObservation(material);
            Matches = Observed != null && MatchesExpected(Observed, expected);
        }

        public SurfaceObservation? Observed { get; }
        public SurfaceExpectation Expected { get; }
        public bool Matches { get; }

        private static bool AllProperties(Material material)
        {
            foreach (string name in SurfaceObservation.PropertyNames)
            {
                if (!material.HasProperty(name))
                    return false;
            }
            return true;
        }

        private static bool MatchesExpected(SurfaceObservation actual, SurfaceExpectation expected) =>
            Near(actual.StripeParams, expected.StripeParams)
            && Near(actual.StripeColorA, expected.StripeColorA)
            && Near(actual.StripeColorB, expected.StripeColorB)
            && Near(actual.ColorNoiseParams, expected.ColorNoiseParams)
            && Near(actual.ColorNoiseSeed, expected.ColorNoiseSeed)
            && Near(actual.NormalNoiseParams, expected.NormalNoiseParams)
            && Near(actual.NormalNoiseSeed, expected.NormalNoiseSeed)
            && Near(new[] { actual.MatCapEnabled }, new[] { expected.MatCapEnabled })
            && Near(actual.MatCapColor, expected.MatCapColor)
            && Near(actual.MatCapLight0, expected.MatCapLight0)
            && Near(actual.MatCapLight0Color, expected.MatCapLight0Color)
            && Near(actual.MatCapLight1, expected.MatCapLight1)
            && Near(actual.MatCapLight1Color, expected.MatCapLight1Color)
            && Near(actual.MatCapLightIntensities, expected.MatCapLightIntensities);

        private static bool Near(float[]? actual, float[] expected)
        {
            if (actual == null || actual.Length < expected.Length)
                return false;

            for (int index = 0; index < expected.Length; index++)
            {
                float tolerance = Math.Max(Math.Abs(expected[index]) * 0.00001f, 0.0000001f);
                if (!PartObservation.Finite(actual[index]) || Math.Abs(actual[index] - expected[index]) > tolerance)
                    return false;
            }
            return true;
        }
    }

    /// <summary>The 14 surface properties the product mod sets on the ScriptSaber surface shader.</summary>
    internal sealed class SurfaceObservation
    {
        internal const string ShaderName = "ScriptSaber/Surface";
        internal static readonly string[] PropertyNames =
        {
            "_StripeParams", "_StripeColorA", "_StripeColorB", "_NoiseColorParams", "_NoiseColorSeed",
            "_NoiseNormalParams", "_NoiseNormalSeed", "_MatCapEnabled", "_MatCapColor", "_MatCapLight0",
            "_MatCapLight0Color", "_MatCapLight1", "_MatCapLight1Color", "_MatCapLightIntensities",
        };

        internal SurfaceObservation(Material material)
        {
            StripeParams = Values(material.GetVector("_StripeParams"));
            StripeColorA = Values(material.GetColor("_StripeColorA"));
            StripeColorB = Values(material.GetColor("_StripeColorB"));
            ColorNoiseParams = Values(material.GetVector("_NoiseColorParams"));
            ColorNoiseSeed = Values(material.GetVector("_NoiseColorSeed"));
            NormalNoiseParams = Values(material.GetVector("_NoiseNormalParams"));
            NormalNoiseSeed = Values(material.GetVector("_NoiseNormalSeed"));
            MatCapEnabled = material.GetFloat("_MatCapEnabled");
            MatCapColor = Values(material.GetColor("_MatCapColor"));
            MatCapLight0 = Values(material.GetVector("_MatCapLight0"));
            MatCapLight0Color = Values(material.GetColor("_MatCapLight0Color"));
            MatCapLight1 = Values(material.GetVector("_MatCapLight1"));
            MatCapLight1Color = Values(material.GetColor("_MatCapLight1Color"));
            MatCapLightIntensities = Values(material.GetVector("_MatCapLightIntensities"));
        }

        public float[] StripeParams { get; }
        public float[] StripeColorA { get; }
        public float[] StripeColorB { get; }
        public float[] ColorNoiseParams { get; }
        public float[] ColorNoiseSeed { get; }
        public float[] NormalNoiseParams { get; }
        public float[] NormalNoiseSeed { get; }
        public float MatCapEnabled { get; }
        public float[] MatCapColor { get; }
        public float[] MatCapLight0 { get; }
        public float[] MatCapLight0Color { get; }
        public float[] MatCapLight1 { get; }
        public float[] MatCapLight1Color { get; }
        public float[] MatCapLightIntensities { get; }

        private static float[] Values(Vector4 value) => new[] { value.x, value.y, value.z, value.w };

        private static float[] Values(Color value) => new[] { value.r, value.g, value.b, value.a };
    }

    /// <summary>
    /// The surface properties the product mod should set for one part, derived from the core's
    /// <see cref="Interop.MeshSurface"/>. Effects that are off keep the shader's default values.
    /// </summary>
    internal sealed class SurfaceExpectation
    {
        public float[] StripeParams { get; }
        public float[] StripeColorA { get; }
        public float[] StripeColorB { get; }
        public float[] ColorNoiseParams { get; }
        public float[] ColorNoiseSeed { get; }
        public float[] NormalNoiseParams { get; }
        public float[] NormalNoiseSeed { get; }
        public float MatCapEnabled { get; }
        public float[] MatCapColor { get; }
        public float[] MatCapLight0 { get; }
        public float[] MatCapLight0Color { get; }
        public float[] MatCapLight1 { get; }
        public float[] MatCapLight1Color { get; }
        public float[] MatCapLightIntensities { get; }

        internal SurfaceExpectation(Interop.MeshSurface surface)
        {
            Interop.SurfaceEffects effects = surface.Effects;
            StripeParams = new[] { 0f, 0f, 0f, 0f };
            StripeColorA = Color(0xFFFFFFu);
            StripeColorB = Color(0xFFFFFFu);
            ColorNoiseParams = new[] { 0f, 1f, 1f, 0f };
            ColorNoiseSeed = new[] { 0f, 0f, 0f, 0f };
            NormalNoiseParams = new[] { 0f, 0f, 0f, 0f };
            NormalNoiseSeed = new[] { 0f, 0f, 0f, 0f };
            MatCapEnabled = 0f;
            MatCapColor = Color(0xFFFFFFu);
            MatCapLight0 = new[] { 0f, 0f, 1f, 0f };
            MatCapLight0Color = Color(0xFFFFFFu);
            MatCapLight1 = new[] { 0f, 0f, 1f, 0f };
            MatCapLight1Color = Color(0xFFFFFFu);
            MatCapLightIntensities = new[] { 0f, 0f, 0f, 0f };

            if ((effects & Interop.SurfaceEffects.Stripes) != 0)
            {
                StripeParams = new[] { (float)surface.StripeRepeat, (float)surface.StripeAxis, 0f, 0f };
                StripeColorA = Color(surface.StripeColorA);
                StripeColorB = Color(surface.StripeColorB);
            }
            if ((effects & Interop.SurfaceEffects.ColorNoise) != 0)
            {
                ColorNoiseParams = new[] { surface.ColorNoiseScale, surface.NoiseRangeMin, surface.NoiseRangeMax, 0f };
                ColorNoiseSeed = Seed(surface.ColorNoiseSeed);
            }
            if ((effects & Interop.SurfaceEffects.NormalNoise) != 0)
            {
                NormalNoiseParams = new[] { surface.NormalNoiseScale, surface.NormalHeight, 0f, 0f };
                NormalNoiseSeed = Seed(surface.NormalNoiseSeed);
            }
            if ((effects & Interop.SurfaceEffects.MatCap) != 0)
            {
                MatCapEnabled = 1f;
                MatCapColor = Color(surface.MatCapColor);
                if (surface.LightCount > 0)
                {
                    MatCapLight0 = Light(surface.Light0);
                    MatCapLight0Color = Color(surface.Light0.ColorSrgb);
                }
                if (surface.LightCount > 1)
                {
                    MatCapLight1 = Light(surface.Light1);
                    MatCapLight1Color = Color(surface.Light1.ColorSrgb);
                }
                MatCapLightIntensities = new[]
                {
                    surface.LightCount > 0 ? surface.Light0.Intensity : 0f,
                    surface.LightCount > 1 ? surface.Light1.Intensity : 0f, 0f, 0f,
                };
            }
        }

        private static float[] Color(uint srgb) => new[]
        {
            ((srgb >> 16) & 0xFF) / 255f, ((srgb >> 8) & 0xFF) / 255f, (srgb & 0xFF) / 255f, 1f,
        };

        private static float[] Seed(uint seed) => new[] { (float)(seed & 0xFFFF), (float)(seed >> 16), 0f, 0f };

        private static float[] Light(Interop.SurfaceLight light) =>
            new[] { light.DirectionX, light.DirectionY, light.DirectionZ, light.CosWidth };
    }
}
