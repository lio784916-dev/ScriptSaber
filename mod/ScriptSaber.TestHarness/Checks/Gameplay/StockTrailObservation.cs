using System;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Gameplay
{
    internal sealed class StockTrailObservation
    {
        private static readonly System.Reflection.FieldInfo? SaberTrailField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");

        internal static (int? RendererId, object? Adjustment) Inspect(SaberModelController model)
        {
            Behaviour? original = GetStockTrail(model);
            Behaviour? adjusted = GetAdjustedStockTrail(original);
            int? rendererId = GetStockTrailRendererId(adjusted ?? original);
            return (rendererId, original != null && adjusted != null ? new StockTrailObservation(original, adjusted) : null);
        }

        internal static (bool StandardBody, int? StandardTrailRendererId) ObserveStandard(Saber saber, Camera camera)
        {
            var controlled = new ControlledSaber(saber, UnityEngine.Object.FindObjectsOfType<SaberModelContainer>());
            var model = controlled.StockModel;
            var original = model == null ? null : GetStockTrail(model);
            var observation = SaberTrailObservation.Inspect(saber, model, camera, null, false, false, Inspect);
            bool untouched = SaberFeature.GetGameplayBlade(saber) == null && observation.Saber.ReplacementRendererCount == 0;
            return (untouched && observation.Saber.StandardRenderersShown,
                untouched && GetAdjustedStockTrail(original) == null
                    ? GetStockTrailRendererId(original) : null);
        }

        private static Behaviour? GetStockTrail(SaberModelController model)
        {
            return SaberTrailField?.GetValue(model) as Behaviour
                ?? model.GetComponentsInChildren<MonoBehaviour>(true).FirstOrDefault(
                    behaviour => behaviour != null && behaviour.GetType().Name == "SaberTrail");
        }

        private static SaberTrail? GetAdjustedStockTrail(Behaviour? original) =>
            original?.GetComponentsInChildren<SaberTrail>().FirstOrDefault(trail =>
                trail != original && trail.gameObject.name == "ScriptSaber adjusted stock trail"
                    && trail.isActiveAndEnabled);

        private static int? GetStockTrailRendererId(Behaviour? trail)
        {
            if (trail == null || !trail.isActiveAndEnabled)
                return null;

            var trailRenderer = AccessTools.Field(trail.GetType(), "_trailRenderer")?.GetValue(trail) as Component;
            if (trailRenderer == null)
                return null;

            var meshRenderer = AccessTools.Field(trailRenderer.GetType(), "_meshRenderer")?.GetValue(trailRenderer)
                as MeshRenderer;
            return meshRenderer != null && meshRenderer.enabled && meshRenderer.gameObject.activeInHierarchy
                && !meshRenderer.forceRenderingOff && meshRenderer.sharedMaterial != null
                ? meshRenderer.GetInstanceID() : (int?)null;
        }

        internal static bool RestoresStockTrail(Saber saber)
        {
            var visual = SaberFeature.GetGameplayBlade(saber);
            Behaviour? original = visual != null ? GetStockTrail(visual.Model) : null;
            if (visual == null || original == null) return false;
            float originalDuration = Read<float>(original, "_trailDuration");
            Color originalColor = Read<Color>(original, "_color");
            Vector3 logicRoot = SaberMotion.LogicBottom(saber);
            Vector3 logicTip = SaberMotion.LogicTop(saber);
            visual.Hide();
            try
            {
                return original.isActiveAndEnabled && GetAdjustedStockTrail(original) == null
                    && Read<float>(original, "_trailDuration") == originalDuration
                    && Read<Color>(original, "_color") == originalColor
                    && SaberMotion.LogicBottom(saber) == logicRoot && SaberMotion.LogicTop(saber) == logicTip;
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
                || !RenderedDuration.HasValue || Math.Abs(RenderedDuration.Value - Mathf.Min(2f, DefaultDuration * trail.DurationScale)) > 0.0001f
                || RenderedColor == null || OriginalColor == null)
                return false;
            float opacity = trail.OpacityScale;
            if (Math.Abs(RenderedColor[3] - Mathf.Clamp01(OriginalColor[3] * opacity)) > 0.01f)
                return false;
            if (trail.HasColorOverride == 0) return true;
            Color color = SaberShaders.ColorFromSrgb(trail.Paint.First.Color).linear;
            float rgbScale = opacity * trail.Emission;
            return Math.Abs(RenderedColor[0] - color.r * rgbScale) <= 0.01f
                && Math.Abs(RenderedColor[1] - color.g * rgbScale) <= 0.01f
                && Math.Abs(RenderedColor[2] - color.b * rgbScale) <= 0.01f;
        }

        internal static T Read<T>(Component component, string name) =>
            (T)AccessTools.Field(component.GetType(), name).GetValue(component);
    }
}
