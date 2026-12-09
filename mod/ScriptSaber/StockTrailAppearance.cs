using System;
using System.Collections.Generic;
using System.Reflection;
using HarmonyLib;
using ScriptSaber.Interop;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber
{
    /// <summary>Runs the game's stock renderer with visual-only settings, keeping the original trail intact.</summary>
    internal sealed class StockTrailAppearance : IDisposable
    {
        private static readonly FieldInfo ModelTrail = AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");
        private static readonly FieldInfo RendererPrefab = Field("_trailRendererPrefab");
        private static readonly FieldInfo Duration = Field("_trailDuration");
        private static readonly FieldInfo Frequency = Field("_samplingFrequency");
        private static readonly FieldInfo Granularity = Field("_granularity");
        private static readonly FieldInfo WhiteDuration = Field("_whiteSectionMaxDuration");
        private static readonly FieldInfo BaseColor = Field("_color");
        private static readonly FieldInfo TrailRenderer = Field("_trailRenderer");
        private static readonly Dictionary<SaberTrailRenderer, float> Opacities = new Dictionary<SaberTrailRenderer, float>();

        private readonly SaberTrail original;
        private readonly bool wasEnabled;
        private bool hasColorOverride;
        private GameObject? root;
        private SaberTrail? adjusted;
        private SaberTrailRenderer? renderer;

        private StockTrailAppearance(SaberTrail original)
        {
            this.original = original;
            wasEnabled = original.enabled;
        }

        internal static StockTrailAppearance? Apply(SaberModelController model, Saber saber, TrailInfo? appearance)
        {
            if (appearance is TrailInfo stock && stock.LengthScale == 1f && stock.DurationScale == 1f
                && stock.OpacityScale == 1f && stock.HasColorOverride == 0) return null;
            SaberTrail? native = ModelTrail.GetValue(model) as SaberTrail;
            if (native == null) return null;
            var adjustment = new StockTrailAppearance(native);
            try
            {
                adjustment.original.enabled = false;
                if (appearance.HasValue && adjustment.wasEnabled)
                    adjustment.Create(saber, appearance.Value);
                return adjustment;
            }
            catch
            {
                adjustment.Dispose();
                throw;
            }
        }

        private void Create(Saber saber, TrailInfo appearance)
        {
            hasColorOverride = appearance.HasColorOverride != 0;
            root = new GameObject("ScriptSaber adjusted stock trail") { layer = original.gameObject.layer };
            root.SetActive(false);
            adjusted = root.AddComponent<SaberTrail>();
            RendererPrefab.SetValue(adjusted, RendererPrefab.GetValue(original));
            Duration.SetValue(adjusted, (float)Duration.GetValue(original) * appearance.DurationScale);
            Frequency.SetValue(adjusted, Frequency.GetValue(original));
            Granularity.SetValue(adjusted, Granularity.GetValue(original));
            WhiteDuration.SetValue(adjusted, hasColorOverride ? 0f : WhiteDuration.GetValue(original));

            Color color = (Color)BaseColor.GetValue(original);
            if (hasColorOverride)
            {
                float alpha = color.a;
                color = SaberShaders.ColorFromSrgb(appearance.Paint.First.Color).linear;
                color.a = alpha;
            }
            IBladeMovementData movement = saber.movementDataForVisualEffects;
            adjusted.Setup(color, appearance.LengthScale == 1f ? movement : new ScaledMovement(movement, appearance.LengthScale));

            // Awake copies the stock renderer before parenting, even if the model is still
            // inactive. The normal Init then sizes both history and renderer on the first frames.
            root.SetActive(true);
            root.transform.SetParent(original.transform, false);
            renderer = (SaberTrailRenderer)TrailRenderer.GetValue(adjusted);
            if (renderer == null) throw new InvalidOperationException("The stock trail renderer was not created.");
            if (appearance.OpacityScale != 1f)
                Opacities.Add(renderer, appearance.OpacityScale);
        }

        internal void SyncColor(Color srgbPlayerColor)
        {
            if (hasColorOverride || adjusted == null) return;
            Color current = (Color)BaseColor.GetValue(adjusted);
            Color updated = srgbPlayerColor.linear;
            updated.a = current.a;
            BaseColor.SetValue(adjusted, updated);
        }

        internal static void Patch(Harmony harmony)
        {
            harmony.Patch(AccessTools.DeclaredMethod(typeof(SaberTrailRenderer), "UpdateVertices"),
                postfix: new HarmonyMethod(typeof(StockTrailAppearance), nameof(ApplyOpacity)));
        }

        private static void ApplyOpacity(SaberTrailRenderer __instance, Color[] ____colors)
        {
            if (!Opacities.TryGetValue(__instance, out float opacity)) return;
            // Apply the factor to the generated ribbon, including its native white section.
            for (int index = 0; index < ____colors.Length; index++)
            {
                Color color = ____colors[index] * opacity;
                color.a = Mathf.Clamp01(color.a);
                ____colors[index] = color;
            }
        }

        public void Dispose()
        {
            if (renderer is SaberTrailRenderer active) Opacities.Remove(active);
            if (root != null)
            {
                root.SetActive(false);
                Object.Destroy(root);
                root = null;
            }
            adjusted = null;
            renderer = null;
            if (original != null) original.enabled = wasEnabled;
        }

        private static FieldInfo Field(string name) => AccessTools.DeclaredField(typeof(SaberTrail), name)
            ?? throw new MissingFieldException(nameof(SaberTrail), name);

        private sealed class ScaledMovement : IBladeMovementData
        {
            private readonly IBladeMovementData source;
            private readonly float length;
            internal ScaledMovement(IBladeMovementData source, float length)
            {
                this.source = source;
                this.length = length;
            }

            public float bladeSpeed => source.bladeSpeed;
            public BladeMovementDataElement lastAddedData => Scale(source.lastAddedData);
            public BladeMovementDataElement prevAddedData => Scale(source.prevAddedData);

            private BladeMovementDataElement Scale(BladeMovementDataElement sample)
            {
                sample.topPos = sample.bottomPos + (sample.topPos - sample.bottomPos) * length;
                return sample;
            }
        }
    }
}
