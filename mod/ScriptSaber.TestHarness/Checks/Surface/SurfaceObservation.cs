using System;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Surface
{
    /// <summary>
    /// The surface properties of one part's material, compared with the expectation derived from the
    /// core's <see cref="Interop.MeshMaterial"/>.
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
            actual.ColorNoise == (expected.ColorNoiseParams[0] > 0f)
            && actual.NormalNoise == (expected.Unlit == 0f && expected.NormalNoiseParams[0] > 0f && expected.NormalNoiseParams[1] > 0f)
            && Near(actual.StripeParams, expected.StripeParams)
            && Near(actual.StripeColorA, expected.StripeColorA)
            && Near(actual.StripeColorB, expected.StripeColorB)
            && Near(actual.ColorNoiseParams, expected.ColorNoiseParams)
            && Near(actual.ColorNoiseSeed, expected.ColorNoiseSeed)
            && Near(actual.NormalNoiseParams, expected.NormalNoiseParams)
            && Near(actual.NormalNoiseSeed, expected.NormalNoiseSeed)
            && Near(actual.Optics, expected.Optics)
            && Near(actual.Unlit, expected.Unlit)
            && Near(actual.Emission, expected.Emission)
            && Near(actual.Bloom, expected.Bloom);

        private static bool Near(float actual, float expected) =>
            UnityValues.Finite(actual)
            && Math.Abs(actual - expected) <= Math.Max(Math.Abs(expected) * 0.00001f, 0.0000001f);

        private static bool Near(float[]? actual, float[] expected)
        {
            if (actual == null || actual.Length < expected.Length)
                return false;

            for (int index = 0; index < expected.Length; index++)
            {
                if (!Near(actual[index], expected[index]))
                    return false;
            }
            return true;
        }
    }

    internal abstract class SurfaceValues
    {
        protected SurfaceValues(float[] stripeParams, float[] stripeColorA, float[] stripeColorB,
            float[] colorNoiseParams, float[] colorNoiseSeed, float[] normalNoiseParams, float[] normalNoiseSeed,
            float unlit, float emission, float bloom, float[] optics)
        {
            StripeParams = stripeParams;
            StripeColorA = stripeColorA;
            StripeColorB = stripeColorB;
            ColorNoiseParams = colorNoiseParams;
            ColorNoiseSeed = colorNoiseSeed;
            NormalNoiseParams = normalNoiseParams;
            NormalNoiseSeed = normalNoiseSeed;
            Unlit = unlit;
            Emission = emission;
            Bloom = bloom;
            Optics = optics;
        }

        public float[] StripeParams { get; }
        public float[] StripeColorA { get; }
        public float[] StripeColorB { get; }
        public float[] ColorNoiseParams { get; }
        public float[] ColorNoiseSeed { get; }
        public float[] NormalNoiseParams { get; }
        public float[] NormalNoiseSeed { get; }
        public float Unlit { get; }
        public float Emission { get; }
        public float Bloom { get; }
        public float[] Optics { get; }
    }

    internal sealed class SurfaceObservation : SurfaceValues
    {
        internal const string ShaderName = "ScriptSaber/Surface";
        internal static readonly string[] PropertyNames =
        {
            "_StripeParams", "_StripeColorA", "_StripeColorB", "_NoiseColorParams", "_NoiseColorSeed",
            "_NoiseNormalParams", "_NoiseNormalSeed", "_Optics", "_Emission", "_Bloom",
        };

        internal SurfaceObservation(Material material) : base(
            stripeParams: Values(material.GetVector("_StripeParams")),
            stripeColorA: Values(material.GetVector("_StripeColorA")),
            stripeColorB: Values(material.GetVector("_StripeColorB")),
            colorNoiseParams: Values(material.GetVector("_NoiseColorParams")),
            colorNoiseSeed: Values(material.GetVector("_NoiseColorSeed")),
            normalNoiseParams: Values(material.GetVector("_NoiseNormalParams")),
            normalNoiseSeed: Values(material.GetVector("_NoiseNormalSeed")),
            unlit: material.IsKeywordEnabled("SS_UNLIT") ? 1f : 0f,
            emission: material.GetFloat("_Emission"),
            bloom: material.GetFloat("_Bloom"),
            optics: Values(material.GetVector("_Optics")))
        {
            ColorNoise = material.IsKeywordEnabled("SS_COLOR_NOISE");
            NormalNoise = material.IsKeywordEnabled("SS_NORMAL_NOISE");
        }

        public bool ColorNoise { get; }
        public bool NormalNoise { get; }

        private static float[] Values(Vector4 value) => new[] { value.x, value.y, value.z, value.w };
    }

    /// <summary>Effects that are off keep the shader's default values.</summary>
    internal sealed class SurfaceExpectation : SurfaceValues
    {
        internal SurfaceExpectation(Interop.MeshMaterial material) : base(
            stripeParams: material.TextureKind == Interop.ColorTextureKind.Stripes
                ? new[] { (float)material.StripeRepeat, (float)material.StripeAxis, 0f, 0f } : new float[4],
            stripeColorA: Color(material.TextureKind == Interop.ColorTextureKind.Stripes ? material.StripeColorA : 0xFFFFFFu),
            stripeColorB: Color(material.TextureKind == Interop.ColorTextureKind.Stripes ? material.StripeColorB : 0xFFFFFFu),
            colorNoiseParams: material.TextureKind == Interop.ColorTextureKind.Noise
                ? new[] { material.ColorNoiseScale, material.NoiseRangeMin, material.NoiseRangeMax, 0f } : new[] { 0f, 1f, 1f, 0f },
            colorNoiseSeed: material.TextureKind == Interop.ColorTextureKind.Noise ? Seed(material.ColorNoiseSeed) : new float[4],
            normalNoiseParams: material.NormalKind != 0
                ? new[] { material.NormalNoiseScale, material.NormalHeight, 0f, 0f } : new float[4],
            normalNoiseSeed: material.NormalKind != 0 ? Seed(material.NormalNoiseSeed) : new float[4],
            unlit: material.Unlit,
            emission: material.Emission,
            bloom: material.Bloom,
            optics: new[] { material.Metallic, material.Roughness, material.Fresnel, 0f })
        {
        }

        private static float[] Color(uint srgb) => new[]
        {
            MaterialExpectation.Linear((srgb & 0xFF) / 255f),
            MaterialExpectation.Linear(((srgb >> 8) & 0xFF) / 255f),
            MaterialExpectation.Linear(((srgb >> 16) & 0xFF) / 255f),
            0f,
        };

        private static float[] Seed(uint seed) => new[] { (float)(seed & 0xFFFF), (float)(seed >> 16), 0f, 0f };
    }
}
