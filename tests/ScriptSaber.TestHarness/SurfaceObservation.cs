using System;
using System.Linq;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class SurfaceObservation
    {
        private const string SurfaceShaderName = "ScriptSaber/Surface";
        private static readonly string[] PropertyNames =
        {
            "_StripeParams", "_StripeColorA", "_StripeColorB", "_NoiseColorParams", "_NoiseColorSeed",
            "_NoiseNormalParams", "_NoiseNormalSeed", "_MatCapEnabled", "_MatCapColor", "_MatCapLight0",
            "_MatCapLight0Color", "_MatCapLight1", "_MatCapLight1Color", "_MatCapLightIntensities",
        };

        internal SurfaceObservation(Material material, bool grip)
        {
            if (material.shader == null || material.shader.name != SurfaceShaderName
                || !PropertyNames.All(material.HasProperty))
                return;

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
            MatCapIntensities = Values(material.GetVector("_MatCapLightIntensities"));

            Matches = grip
                ? Near(StripeParams, 12f, 1f, 0f, 0f) && NearColor(StripeColorA, 255, 255, 255)
                    && NearColor(StripeColorB, 128, 128, 128) && Near(ColorNoiseParams, 0f, 1f, 1f, 0f)
                    && Near(NormalNoiseParams, 0f, 0f, 0f, 0f) && MatCapEnabled == 0f
                : Near(StripeParams, 0f, 0f, 0f, 0f) && Near(ColorNoiseParams, 0.0015f, 0.82f, 1f, 0f)
                    && Near(ColorNoiseSeed, 7f, 0f, 0f, 0f)
                    && Near(NormalNoiseParams, 0.0015f, 0.00008f, 0f, 0f) && Near(NormalNoiseSeed, 7f, 0f, 0f, 0f)
                    && MatCapEnabled == 1f && NearColor(MatCapColor, 0x25, 0x30, 0x43)
                    && Near(MatCapLight0, Light(135d, 35d, 12d)) && NearColor(MatCapLight0Color, 255, 255, 255)
                    && Near(MatCapLight1, Light(310d, 55d, 25d)) && NearColor(MatCapLight1Color, 0xA3, 0xCF, 0xFF)
                    && Near(MatCapIntensities, 1f, 0.4f, 0f, 0f);
        }

        public bool Matches { get; }
        public float[]? StripeParams { get; }
        public float[]? StripeColorA { get; }
        public float[]? StripeColorB { get; }
        public float[]? ColorNoiseParams { get; }
        public float[]? ColorNoiseSeed { get; }
        public float[]? NormalNoiseParams { get; }
        public float[]? NormalNoiseSeed { get; }
        public float? MatCapEnabled { get; }
        public float[]? MatCapColor { get; }
        public float[]? MatCapLight0 { get; }
        public float[]? MatCapLight0Color { get; }
        public float[]? MatCapLight1 { get; }
        public float[]? MatCapLight1Color { get; }
        public float[]? MatCapIntensities { get; }

        private static bool NearColor(float[]? actual, int red, int green, int blue) =>
            Near(actual, red / 255f, green / 255f, blue / 255f, 1f);

        private static bool Near(float[]? actual, params float[] expected)
        {
            if (actual == null)
                return false;

            for (int index = 0; index < expected.Length; index++)
            {
                float tolerance = Math.Max(Math.Abs(expected[index]) * 0.00001f, 0.0000001f);
                if (!MeshObservation.Finite(actual[index]) || Math.Abs(actual[index] - expected[index]) > tolerance)
                    return false;
            }
            return true;
        }

        private static float[] Values(Vector4 value) => new[] { value.x, value.y, value.z, value.w };

        private static float[] Light(double angle, double tilt, double width)
        {
            const double toRadians = Math.PI / 180;
            return new[]
            {
                (float)(Math.Sin(tilt * toRadians) * Math.Cos(angle * toRadians)),
                (float)(Math.Sin(tilt * toRadians) * Math.Sin(angle * toRadians)),
                (float)Math.Cos(tilt * toRadians), (float)Math.Cos(width * toRadians),
            };
        }
    }
}
