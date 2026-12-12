using System;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class StockTrailObservation
    {
        internal static bool RestoresStockTrail(Saber saber)
        {
            var visual = SaberFeature.GetGameplayBlade(saber);
            Behaviour? original = visual != null ? SaberObservation.GetStockTrail(visual.Model) : null;
            if (visual == null || original == null) return false;
            float originalDuration = Read<float>(original, "_trailDuration");
            Color originalColor = Read<Color>(original, "_color");
            Vector3 logicRoot = saber.saberBladeBottomPosForLogic;
            Vector3 logicTip = saber.saberBladeTopPosForLogic;
            visual.Hide();
            try
            {
                return original.isActiveAndEnabled && SaberObservation.GetAdjustedStockTrail(original) == null
                    && Read<float>(original, "_trailDuration") == originalDuration
                    && Read<Color>(original, "_color") == originalColor
                    && saber.saberBladeBottomPosForLogic == logicRoot && saber.saberBladeTopPosForLogic == logicTip;
            }
            finally { visual.Show(); }
        }

        internal StockTrailObservation(Behaviour original, Behaviour adjusted)
        {
            OriginalEnabled = original.enabled;
            DefaultDuration = Read<float>(original, "_trailDuration");
            OriginalColor = UnityValues.Rgba(Read<Color>(original, "_color"));
            if (Read<Component>(adjusted, "_trailRenderer") is Component renderer && renderer != null)
            {
                float inverse = Read<float>(renderer, "_inverseTrailDuration");
                if (UnityValues.Finite(inverse) && inverse > 0f)
                    RenderedDuration = 1f / inverse;
                Mesh? mesh = Read<Mesh>(renderer, "_mesh");
                Color[]? colors = mesh != null ? mesh.colors : null;
                if (colors != null && colors.Length > 0)
                    RenderedColor = UnityValues.Rgba(colors[0]);
            }
        }

        public bool OriginalEnabled { get; }
        public float DefaultDuration { get; }
        public float? RenderedDuration { get; }
        public float[]? OriginalColor { get; }
        public float[]? RenderedColor { get; }

        internal bool Matches(TrailInfo trail)
        {
            if (OriginalEnabled || !(DefaultDuration > 0f)
                || !RenderedDuration.HasValue || Math.Abs(RenderedDuration.Value - DefaultDuration * trail.DurationScale) > 0.0001f
                || RenderedColor == null || OriginalColor == null)
                return false;
            float opacity = trail.OpacityScale;
            if (Math.Abs(RenderedColor[3] - Mathf.Clamp01(OriginalColor[3] * opacity)) > 0.01f)
                return false;
            if (trail.HasColorOverride == 0) return true;
            Color color = SaberShaders.ColorFromSrgb(trail.Paint.First.Color).linear;
            return Math.Abs(RenderedColor[0] - color.r * opacity) <= 0.01f
                && Math.Abs(RenderedColor[1] - color.g * opacity) <= 0.01f
                && Math.Abs(RenderedColor[2] - color.b * opacity) <= 0.01f;
        }

        internal static T Read<T>(Component component, string name) =>
            (T)AccessTools.Field(component.GetType(), name).GetValue(component);
    }
}
