using System;
using System.Collections;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Gameplay
{
    internal static class GameplaySaberChecks
    {
        internal static ColorScheme MakeColorScheme(string id, Color left, Color right) =>
            new ColorScheme(id, id, true, id, true, true, left, right, false,
                Color.red, Color.blue, Color.white, false, Color.red, Color.blue, Color.white, Color.red);

        internal static bool ColorMatches(Color actual, Color expected) =>
            Mathf.Abs(actual.r - expected.r) <= 1f / 255f + 1e-4f
            && Mathf.Abs(actual.g - expected.g) <= 1f / 255f + 1e-4f
            && Mathf.Abs(actual.b - expected.b) <= 1f / 255f + 1e-4f;

        internal static bool RgbaMatches(float[]? actual, Color expected) =>
            actual != null && actual.Length >= 3
            && ColorMatches(new Color(actual[0], actual[1], actual[2], 1f), expected);

        private static bool BaseColorMatches(SaberVisual visual, Color expectedSrgb)
        {
            SaberPartVisual? playerPart = visual.Parts.FirstOrDefault(
                part => part.Settings.ColorSource == BladeColorSource.PlayerColor);
            if (playerPart == null)
                return false;
            Vector4 actual = playerPart.Material.GetVector("_BaseColorLinear");
            Color expectedLinear = expectedSrgb.linear;
            return Mathf.Abs(actual.x - expectedLinear.r) <= 0.002f
                && Mathf.Abs(actual.y - expectedLinear.g) <= 0.002f
                && Mathf.Abs(actual.z - expectedLinear.b) <= 0.002f;
        }

        internal static IEnumerable VerifyDynamicSaberColors(SaberManager sabers, Action<bool, object> report)
        {
            var left = SaberFeature.GetGameplayBlade(sabers.leftSaber);
            var right = SaberFeature.GetGameplayBlade(sabers.rightSaber);
            if (left == null || right == null)
            {
                report(false, new { error = "Missing gameplay SaberVisual." });
                yield break;
            }
            var colorManagerField = AccessTools.DeclaredField(typeof(SaberModelController), "_colorManager");
            var trailField = AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");
            var trailColorField = AccessTools.DeclaredField(typeof(SaberTrail), "_color");
            var colors = colorManagerField?.GetValue(left.Model) as ColorManager;
            var leftTrail = trailField?.GetValue(left.Model) as SaberTrail;
            var rightTrail = trailField?.GetValue(right.Model) as SaberTrail;
            if (colors == null || leftTrail == null || rightTrail == null || trailColorField == null)
            {
                report(false, new { error = "Missing ColorManager or SaberTrail." });
                yield break;
            }

            Color schemeLeft = new Color32(0x20, 0xE0, 0xFF, 0xFF);
            Color schemeRight = new Color32(0xFF, 0xB0, 0x20, 0xFF);
            colors.SetColorScheme(MakeColorScheme("HarnessDynamicScheme", schemeLeft, schemeRight));
            bool setSchemeOk = ColorMatches(left.PlayerColor, schemeLeft)
                && ColorMatches(right.PlayerColor, schemeRight)
                && BaseColorMatches(left, schemeLeft)
                && BaseColorMatches(right, schemeRight);

            // Swap only InitColor's argument. A scheme notification must not supply the expected color.
            left.Model.InitColor(SaberType.SaberB);
            right.Model.InitColor(SaberType.SaberA);
            Color initLeft = left.PlayerColor;
            Color initRight = right.PlayerColor;
            bool initColorOk = ColorMatches(initLeft, schemeRight)
                && ColorMatches(initRight, schemeLeft)
                && BaseColorMatches(left, schemeRight)
                && BaseColorMatches(right, schemeLeft);
            left.Model.InitColor(SaberType.SaberA);
            right.Model.InitColor(SaberType.SaberB);
            initColorOk &= ColorMatches(left.PlayerColor, schemeLeft)
                && ColorMatches(right.PlayerColor, schemeRight)
                && BaseColorMatches(left, schemeLeft)
                && BaseColorMatches(right, schemeRight);

            Color externalLeft = new Color32(0x30, 0xFF, 0x80, 0xFF);
            Color externalRight = new Color32(0xFF, 0x40, 0xC0, 0xFF);
            Color leftAlpha = (Color)trailColorField.GetValue(leftTrail);
            Color rightAlpha = (Color)trailColorField.GetValue(rightTrail);
            trailColorField.SetValue(leftTrail, new Color(externalLeft.r, externalLeft.g, externalLeft.b, leftAlpha.a));
            trailColorField.SetValue(rightTrail, new Color(externalRight.r, externalRight.g, externalRight.b, rightAlpha.a));
            yield return null;
            yield return null;
            bool trailSyncOk = ColorMatches(left.PlayerColor, externalLeft)
                && ColorMatches(right.PlayerColor, externalRight)
                && BaseColorMatches(left, externalLeft)
                && BaseColorMatches(right, externalRight);

            report(setSchemeOk && initColorOk && trailSyncOk, new
            {
                setSchemeOk,
                initColorOk,
                initLeft = SaberShaders.FormatRgb(initLeft),
                initRight = SaberShaders.FormatRgb(initRight),
                trailSyncOk,
                finalLeft = SaberShaders.FormatRgb(left.PlayerColor),
                finalRight = SaberShaders.FormatRgb(right.PlayerColor),
            });
        }

        internal static int CountReplacementRenderers() =>
            UnityEngine.Object.FindObjectsOfType<MeshRenderer>(true).Count(SaberVisual.IsReplacementRenderer);
    }
}
