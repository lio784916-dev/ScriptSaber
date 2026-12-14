using System;
using ScriptSaber.Interop;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Sabers
{
    /// <summary>
    /// The stored material color of one part at one moment, derived from the core material and the
    /// part's own emission. The product mod's conversion functions are not used.
    /// </summary>
    internal sealed class MaterialExpectation
    {
        private const string PlayerColor = "context.playerColor";
        private readonly Color? fixedColor;

        internal MaterialExpectation(TrailMaterial material)
            : this(material.ColorSource, material.Red, material.Green, material.Blue, material.Emission)
        {
        }

        internal MaterialExpectation(BladeColorSource colorSource, int red, int green, int blue, float emission)
        {
            if (colorSource == BladeColorSource.PlayerColor)
            {
                ColorSource = PlayerColor;
            }
            else
            {
                fixedColor = new Color32((byte)red, (byte)green, (byte)blue, 255);
                ColorSource = $"#{red:X2}{green:X2}{blue:X2}";
            }
            Emission = emission;
        }

        internal MaterialExpectation(MeshMaterial material)
            : this(material.ColorSource, (byte)material.Color, (byte)(material.Color >> 8), (byte)(material.Color >> 16), material.Emission)
        {
        }

        internal float[]? GetLinearVector(Color? playerColor)
        {
            Color? baseColor = fixedColor ?? playerColor;
            if (!baseColor.HasValue)
                return null;
            Color color = baseColor.Value;
            return new[] { Linear(color.r), Linear(color.g), Linear(color.b), 0f };
        }

        internal static float Linear(float srgb) =>
            (float)(srgb <= 0.04045 ? srgb / 12.92 : Math.Pow((srgb + 0.055) / 1.055, 2.4));

        internal string ColorSource { get; }
        internal float Emission { get; }

        internal float[]? TrailTint(Color? playerColor)
        {
            var tint = GetLinearVector(playerColor);
            if (tint != null) tint[3] = Emission;
            return tint;
        }

        internal static bool Matches(float[]? actual, float[]? expected)
        {
            if (actual == null || expected == null || actual.Length != expected.Length)
                return false;

            for (int index = 0; index < expected.Length; index++)
            {
                float tolerance = Math.Max(1f, Math.Abs(expected[index])) * 0.00001f;
                if (!UnityValues.Finite(actual[index]) || Math.Abs(actual[index] - expected[index]) > tolerance)
                    return false;
            }
            return true;
        }
    }
}
