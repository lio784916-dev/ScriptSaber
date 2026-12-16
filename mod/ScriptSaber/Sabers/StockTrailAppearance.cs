using System;
using System.Collections.Generic;
using System.Reflection;
using System.Reflection.Emit;
using HarmonyLib;
using ScriptSaber.Game;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber.Sabers
{
    /// <summary>Runs the game's stock renderer with visual-only settings, keeping the original trail intact.</summary>
    internal sealed class StockTrailAppearance : IDisposable
    {
        private static readonly Dictionary<SaberTrailRenderer, (float Opacity, float Emission)> VertexScales =
            new Dictionary<SaberTrailRenderer, (float, float)>();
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
                && stock.OpacityScale == 1f && stock.Emission == 1f && stock.HasColorOverride == 0) return null;
            if (native == null) return null;
            var adjustment = new StockTrailAppearance(native);
            try
            {
                native.enabled = false;
                if (appearance.HasValue && adjustment.wasEnabled)
                    adjustment.Create(native, native.transform, movement, appearance.Value, GameMembers.BaseColor(native));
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
            GameMembers.RendererPrefab(adjusted) = GameMembers.RendererPrefab(template);
            GameMembers.Duration(adjusted) = Mathf.Min(2f, GameMembers.Duration(template) * appearance.DurationScale);
            GameMembers.Frequency(adjusted) = GameMembers.Frequency(template);
            GameMembers.Granularity(adjusted) = GameMembers.Granularity(template);
            GameMembers.WhiteDuration(adjusted) = hasColorOverride ? 0f : GameMembers.WhiteDuration(template);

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
            renderer = GameMembers.TrailRenderer(adjusted);
            if (renderer == null) throw new InvalidOperationException("The stock trail renderer was not created.");
            if (appearance.OpacityScale != 1f || appearance.Emission != 1f)
                VertexScales.Add(renderer, (appearance.OpacityScale, appearance.Emission));
        }

        internal void SyncColor(Color srgbPlayerColor)
        {
            if (hasColorOverride || adjusted == null) return;
            Color current = GameMembers.BaseColor(adjusted);
            Color updated = srgbPlayerColor.linear;
            updated.a = current.a;
            GameMembers.BaseColor(adjusted) = updated;
        }

        internal static void Patch(Harmony harmony)
        {
            harmony.Patch(GameMembers.UpdateVertices,
                postfix: new HarmonyMethod(typeof(StockTrailAppearance), nameof(ApplyVertexScales)),
                transpiler: new HarmonyMethod(typeof(StockTrailAppearance), nameof(UseTrailClock)));
        }

        private static IEnumerable<CodeInstruction> UseTrailClock(IEnumerable<CodeInstruction> instructions)
        {
            MethodInfo trailClock = AccessTools.DeclaredMethod(typeof(StockTrailAppearance), nameof(TrailClock));
            // SaberTrail records the supplied sample times; its renderer compares them with the game clock.
            foreach (var instruction in instructions)
            {
                if (instruction.Calls(GameMembers.GameClock))
                {
                    yield return new CodeInstruction(OpCodes.Ldarg_0).MoveLabelsFrom(instruction);
                    yield return new CodeInstruction(OpCodes.Call, trailClock);
                }
                else yield return instruction;
            }
        }

        private static float TrailClock(SaberTrailRenderer renderer) =>
            MenuRenderers.Contains(renderer) ? Time.unscaledTime : TimeHelper.time;

        private static void ApplyVertexScales(SaberTrailRenderer __instance)
        {
            if (!VertexScales.TryGetValue(__instance, out var scales)) return;
            float rgb = scales.Opacity * scales.Emission;
            Color[] colors = GameMembers.VertexColors(__instance);
            // Apply the factor to the generated ribbon, including its native white section.
            for (int index = 0; index < colors.Length; index++)
            {
                Color color = colors[index] * rgb;
                color.a = Mathf.Clamp01(colors[index].a * scales.Opacity);
                colors[index] = color;
            }
        }

        public void Dispose()
        {
            if (renderer is SaberTrailRenderer active)
            {
                MenuRenderers.Remove(active);
                VertexScales.Remove(active);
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
