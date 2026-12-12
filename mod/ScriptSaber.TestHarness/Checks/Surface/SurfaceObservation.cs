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
            Near(actual.StripeParams, expected.StripeParams)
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

    /// <summary>The static surface properties the product mod sets on the ScriptSaber surface shader.</summary>
    internal sealed class SurfaceObservation
    {
        internal const string ShaderName = "ScriptSaber/Surface";
        internal static readonly string[] PropertyNames =
        {
            "_StripeParams", "_StripeColorA", "_StripeColorB", "_NoiseColorParams", "_NoiseColorSeed",
            "_NoiseNormalParams", "_NoiseNormalSeed", "_Unlit", "_Optics", "_Emission", "_Bloom",
        };

        internal SurfaceObservation(Material material)
        {
            StripeParams = Values(material.GetVector("_StripeParams"));
            StripeColorA = Values(material.GetVector("_StripeColorA"));
            StripeColorB = Values(material.GetVector("_StripeColorB"));
            ColorNoiseParams = Values(material.GetVector("_NoiseColorParams"));
            ColorNoiseSeed = Values(material.GetVector("_NoiseColorSeed"));
            NormalNoiseParams = Values(material.GetVector("_NoiseNormalParams"));
            NormalNoiseSeed = Values(material.GetVector("_NoiseNormalSeed"));
            Unlit = material.GetFloat("_Unlit");
            Emission = material.GetFloat("_Emission");
            Bloom = material.GetFloat("_Bloom");
            Optics = Values(material.GetVector("_Optics"));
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

        private static float[] Values(Vector4 value) => new[] { value.x, value.y, value.z, value.w };
    }

    /// <summary>
    /// The surface properties the product mod should set for one part, derived from the core's
    /// <see cref="Interop.MeshMaterial"/>. Effects that are off keep the shader's default values.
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
        public float Unlit { get; }
        public float Emission { get; }
        public float Bloom { get; }
        public float[] Optics { get; }

        internal SurfaceExpectation(Interop.MeshMaterial material)
        {
            StripeParams = new[] { 0f, 0f, 0f, 0f };
            StripeColorA = Color(0xFFFFFFu);
            StripeColorB = Color(0xFFFFFFu);
            ColorNoiseParams = new[] { 0f, 1f, 1f, 0f };
            ColorNoiseSeed = new[] { 0f, 0f, 0f, 0f };
            NormalNoiseParams = new[] { 0f, 0f, 0f, 0f };
            NormalNoiseSeed = new[] { 0f, 0f, 0f, 0f };
            Unlit = material.Unlit;
            Emission = material.Emission;
            Bloom = material.Bloom;
            Optics = new[] { material.Metallic, material.Roughness, material.Fresnel, 0f };

            if (material.TextureKind == Interop.ColorTextureKind.Stripes)
            {
                StripeParams = new[] { (float)material.StripeRepeat, (float)material.StripeAxis, 0f, 0f };
                StripeColorA = Color(material.StripeColorA);
                StripeColorB = Color(material.StripeColorB);
            }
            if (material.TextureKind == Interop.ColorTextureKind.Noise)
            {
                ColorNoiseParams = new[] { material.ColorNoiseScale, material.NoiseRangeMin, material.NoiseRangeMax, 0f };
                ColorNoiseSeed = Seed(material.ColorNoiseSeed);
            }
            if (material.NormalKind != 0)
            {
                NormalNoiseParams = new[] { material.NormalNoiseScale, material.NormalHeight, 0f, 0f };
                NormalNoiseSeed = Seed(material.NormalNoiseSeed);
            }
        }

        private static float[] Color(uint srgb) => new[]
        {
            MaterialExpectation.Linear(((srgb >> 16) & 0xFF) / 255f),
            MaterialExpectation.Linear(((srgb >> 8) & 0xFF) / 255f),
            MaterialExpectation.Linear((srgb & 0xFF) / 255f),
            0f,
        };

        private static float[] Seed(uint seed) => new[] { (float)(seed & 0xFFFF), (float)(seed >> 16), 0f, 0f };
    }
}
