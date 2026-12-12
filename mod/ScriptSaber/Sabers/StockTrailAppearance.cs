using System;
using System.Collections.Generic;
using System.Reflection;
using System.Reflection.Emit;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber.Sabers
{
    /// <summary>Runs the game's stock renderer with visual-only settings, keeping the original trail intact.</summary>
    internal sealed class StockTrailAppearance : IDisposable
    {
        private static readonly FieldInfo RendererPrefab = Field("_trailRendererPrefab");
        private static readonly FieldInfo Duration = Field("_trailDuration");
        private static readonly FieldInfo Frequency = Field("_samplingFrequency");
        private static readonly FieldInfo Granularity = Field("_granularity");
        private static readonly FieldInfo WhiteDuration = Field("_whiteSectionMaxDuration");
        private static readonly FieldInfo BaseColor = Field("_color");
        private static readonly FieldInfo TrailRenderer = Field("_trailRenderer");
        private static readonly Dictionary<SaberTrailRenderer, float> Opacities = new Dictionary<SaberTrailRenderer, float>();
        private static readonly HashSet<SaberTrailRenderer> MenuRenderers = new HashSet<SaberTrailRenderer>();

        private readonly SaberTrail? original;
        private readonly bool wasEnabled;
        private bool hasColorOverride;
        private GameObject? root;
        private SaberTrail? adjusted;
        private SaberTrailRenderer? renderer;

        private StockTrailAppearance(SaberTrail? original)
        {
            this.original = original;
            wasEnabled = original != null && original.enabled;
        }

        internal static StockTrailAppearance? Apply(SaberTrail? native, IBladeMovementData movement, TrailInfo? appearance)
        {
            if (appearance is TrailInfo stock && stock.LengthScale == 1f && stock.DurationScale == 1f
                && stock.OpacityScale == 1f && stock.HasColorOverride == 0) return null;
            if (native == null) return null;
            var adjustment = new StockTrailAppearance(native);
            try
            {
                native.enabled = false;
                if (appearance.HasValue && adjustment.wasEnabled)
                    adjustment.Create(native, native.transform, movement, appearance.Value, (Color)BaseColor.GetValue(native));
                return adjustment;
            }
            catch
            {
                adjustment.Dispose();
                throw;
            }
        }

        internal static StockTrailAppearance Preview(SaberTrail template, Transform anchor, IBladeMovementData movement,
            TrailInfo appearance, Color srgbPlayerColor)
        {
            var result = new StockTrailAppearance(null);
            try
            {
                result.Create(template, anchor, movement, appearance, srgbPlayerColor.linear);
                MenuRenderers.Add(result.renderer!);
                return result;
            }
            catch
            {
                result.Dispose();
                throw;
            }
        }

        private void Create(SaberTrail template, Transform parent, IBladeMovementData movement, TrailInfo appearance,
            Color color)
        {
            hasColorOverride = appearance.HasColorOverride != 0;
            root = new GameObject("ScriptSaber adjusted stock trail") { layer = parent.gameObject.layer };
            root.SetActive(false);
            adjusted = root.AddComponent<SaberTrail>();
            RendererPrefab.SetValue(adjusted, RendererPrefab.GetValue(template));
            Duration.SetValue(adjusted, (float)Duration.GetValue(template) * appearance.DurationScale);
            Frequency.SetValue(adjusted, Frequency.GetValue(template));
            Granularity.SetValue(adjusted, Granularity.GetValue(template));
            WhiteDuration.SetValue(adjusted, hasColorOverride ? 0f : WhiteDuration.GetValue(template));

            if (hasColorOverride)
            {
                float alpha = color.a;
                color = SaberShaders.ColorFromSrgb(appearance.Paint.First.Color).linear;
                color.a = alpha;
            }
            adjusted.Setup(color, appearance.LengthScale == 1f ? movement : new ScaledMovement(movement, appearance.LengthScale));

            // Awake copies the stock renderer before parenting, even if the model is still
            // inactive. The normal Init then sizes both history and renderer on the first frames.
            root.SetActive(true);
            root.transform.SetParent(parent, false);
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
                postfix: new HarmonyMethod(typeof(StockTrailAppearance), nameof(ApplyOpacity)),
                transpiler: new HarmonyMethod(typeof(StockTrailAppearance), nameof(UseTrailClock)));
        }

        private static IEnumerable<CodeInstruction> UseTrailClock(IEnumerable<CodeInstruction> instructions)
        {
            MethodInfo gameClock = AccessTools.PropertyGetter(typeof(TimeHelper), nameof(TimeHelper.time));
            MethodInfo trailClock = AccessTools.DeclaredMethod(typeof(StockTrailAppearance), nameof(TrailClock));
            // SaberTrail records the supplied sample times; its renderer compares them with the game clock.
            foreach (var instruction in instructions)
            {
                if (instruction.Calls(gameClock))
                {
                    yield return new CodeInstruction(OpCodes.Ldarg_0).MoveLabelsFrom(instruction);
                    yield return new CodeInstruction(OpCodes.Call, trailClock);
                }
                else yield return instruction;
            }
        }

        private static float TrailClock(SaberTrailRenderer renderer) =>
            MenuRenderers.Contains(renderer) ? Time.unscaledTime : TimeHelper.time;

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
            if (renderer is SaberTrailRenderer active)
            {
                MenuRenderers.Remove(active);
                Opacities.Remove(active);
            }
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
