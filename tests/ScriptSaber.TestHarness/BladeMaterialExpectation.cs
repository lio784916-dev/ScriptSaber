using System;
using System.IO;
using System.Text.RegularExpressions;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class BladeMaterialExpectation
    {
        private const string PlayerColor = "context.playerColor";
        private readonly Color? fixedColor;

        internal BladeMaterialExpectation(JObject request, string pixelKey = "requireBladePixels")
        {
            JToken? requestedColor = request["expectedColor"];
            ColorSource = requestedColor == null ? PlayerColor : (requestedColor.Type == JTokenType.String
                ? (string)requestedColor! : "");
            if (ColorSource != PlayerColor)
            {
                if (!Regex.IsMatch(ColorSource, @"\A#[0-9A-Fa-f]{6}\z")
                    || !ColorUtility.TryParseHtmlString(ColorSource, out Color color))
                    throw new InvalidDataException("Expected color must be context.playerColor or #RRGGBB.");
                fixedColor = color;
                ColorSource = ColorSource.ToUpperInvariant();
            }

            JToken? requestedEmission = request["expectedEmission"];
            if (requestedEmission != null && requestedEmission.Type != JTokenType.Float
                && requestedEmission.Type != JTokenType.Integer)
                throw new InvalidDataException("Expected emission must be a number from 0 through 8.");
            double emission = requestedEmission == null ? 1d : (double)requestedEmission;
            if (!(emission >= 0d && emission <= 8d))
                throw new InvalidDataException("Expected emission must be a number from 0 through 8.");

            JToken? requiredPixels = request[pixelKey];
            if (requiredPixels != null && requiredPixels.Type != JTokenType.Boolean)
                throw new InvalidDataException($"{pixelKey} must be a Boolean.");

            Emission = (float)emission;
            RequirePixels = requiredPixels != null && (bool)requiredPixels;
            ColorSpace = QualitySettings.activeColorSpace;
        }

        internal string ColorSource { get; }
        internal float Emission { get; }
        internal bool RequirePixels { get; }
        internal ColorSpace ColorSpace { get; }

        internal Color? GetStoredMaterialColor(Color? playerColor)
        {
            Color? baseColor = fixedColor ?? playerColor;
            if (!baseColor.HasValue)
                return null;

            Color color = baseColor.Value;
            if (Emission != 1f)
            {
                // The shader receives a regular Unity color property in the active rendering color space.
                color = ColorSpace == ColorSpace.Linear ? (color.linear * Emission).gamma : color * Emission;
            }

            // The framebuffer alpha drives the game's Bloom pass, while the blade surface stays opaque.
            color.a = fixedColor.HasValue ? 0f : Mathf.Clamp01(Emission);
            return color;
        }

        internal static bool Matches(float[]? actual, float[]? expected)
        {
            if (actual == null || expected == null)
                return false;

            for (int index = 0; index < expected.Length; index++)
            {
                float tolerance = Math.Max(1f, Math.Abs(expected[index])) * 0.00001f;
                if (Math.Abs(actual[index] - expected[index]) > tolerance)
                    return false;
            }
            return true;
        }
    }

    internal sealed class HandleExpectation
    {
        internal HandleExpectation(Vector3 boundsMm, JObject request)
        {
            BoundsMm = boundsMm;
            Material = new BladeMaterialExpectation(request, "requirePixels");
        }

        internal Vector3 BoundsMm { get; }
        internal BladeMaterialExpectation Material { get; }
        public float[] ExpectedBoundsMm => new[] { BoundsMm.x, BoundsMm.y, BoundsMm.z };
        public string ExpectedColor => Material.ColorSource;
        public float ExpectedEmission => Material.Emission;
        public bool RequirePixels => Material.RequirePixels;
    }
}
