using System;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Sabers
{
    /// <summary>
    /// One gameplay saber: the parts the product mod built and the game's own blade.
    /// </summary>
    internal sealed class SaberObservation
    {
        private static readonly System.Reflection.FieldInfo? ColorManagerField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_colorManager");
        internal bool StandardRenderersShown { get; private set; }
        internal bool StandardRenderersHidden { get; private set; }
        internal int ReplacementRendererCount { get; private set; }
        internal PartObservation[] Parts { get; private set; } = Array.Empty<PartObservation>();
        internal float[]? PlayerColorRgba { get; private set; }
        internal float[]? GameBladeBaseWorld { get; private set; }
        internal float[]? GameBladeTipWorld { get; private set; }
        internal float[]? GameBladeBaseViewport { get; private set; }
        internal float[]? GameBladeTipViewport { get; private set; }
        internal bool GameBladeInViewport { get; private set; }
        internal bool GameBladeTracksMovement { get; private set; }
        internal string GameBladePoseInput { get; private set; } = "";
        internal float? GameBladeSpeedMetresPerSecond { get; private set; }
        internal float? GameBladeMovementTimeSeconds { get; private set; }

        internal uint Hand { get; private set; }
        internal FrameContext? AppliedEventFrame { get; private set; }
        internal object? EventFrame => AppliedEventFrame.HasValue ? DescribeEvents(AppliedEventFrame.Value) : null;

        internal static object DescribeEvents(FrameContext context) => new
        {
            latest = context.Latest.ToString(),
            combo = context.Combo,
            noteCut = EventState(context.NoteCut),
            wrongDirection = EventState(context.WrongDirection),
            wrongHand = EventState(context.WrongHand),
            bombCut = EventState(context.BombCut),
            fullCombo = EventState(context.FullCombo),
        };

        private static object EventState(FrameEventState state) =>
            new { count = state.Count, elapsed = state.Count == 0 ? (double?)null : state.Elapsed };

        // Observers read the model, visual, and material during the same capture as the saber geometry.
        internal static SaberObservation Inspect(Saber saber, SaberModelController? stockModel, Camera camera,
            SaberExpectation? expected, bool gameUpdatedAtTargetPose, bool controllerPoseInput,
            Action<SaberModelController> observeStockTrails, Action<SaberVisual> observeCustomTrails,
            Action<PartObservation, Material?>? observeSurface)
        {
            var observation = new SaberObservation();
            observation.Hand = saber.saberType == SaberType.SaberA ? RuntimeSession.Left : RuntimeSession.Right;
            observation.GameBladePoseInput = controllerPoseInput ? "controller" : "saber";
            var visual = SaberFeature.GetGameplayBlade(saber);
            observation.InspectGameBlade(saber, camera, gameUpdatedAtTargetPose);
            SaberModelController? model = visual?.Model ?? stockModel;
            Color? playerColor = null;
            if (model != null && ColorManagerField?.GetValue(model) is ColorManager colors)
            {
                playerColor = colors.ColorForSaberType(saber.saberType);
                observation.PlayerColorRgba = UnityValues.Rgba(playerColor);
            }
            if (model != null)
            {
                // The game instantiates SaberTrailRenderer outside the saber model hierarchy in SaberTrail.Awake.
                MeshRenderer[] renderers = model.GetComponentsInChildren<MeshRenderer>(true);
                observation.ReplacementRendererCount = renderers.Count(SaberVisual.IsReplacementRenderer);
                observation.StandardRenderersShown = renderers.Any(renderer => !SaberVisual.IsReplacementRenderer(renderer)
                    && renderer.GetComponent<MeshFilter>()?.sharedMesh != null
                    && PartObservation.Shown(renderer, camera));
                observeStockTrails(model);
            }

            if (visual == null)
                return observation;

            observation.StandardRenderersHidden = visual.StandardRenderersHidden;
            if (visual.AppliedFrame is FrameSample frame)
                observation.AppliedEventFrame = visual.Runtime.SongContext(frame);
            observeCustomTrails(visual);
            MaterialExpectation?[] materials = expected != null
                ? expected.MaterialsAt(observation.GameBladeSpeedMetresPerSecond, observation.Hand)
                : Array.Empty<MaterialExpectation?>();
            var expectedParts = saber.saberType == SaberType.SaberA ? expected?.LeftParts : expected?.Parts;
            observation.Parts = visual.Parts.Select((part, index) => new PartObservation(part,
                expectedParts != null && index < expectedParts.Count ? expectedParts[index] : null,
                index < materials.Length ? materials[index] : null, playerColor, saber, camera, observeSurface)).ToArray();
            return observation;
        }

        internal object ToJson(object[] parts, object? trails, int? stockTrailRendererId, object? stockTrailAdjustment) => new
        {
            StandardRenderersShown,
            StandardRenderersHidden,
            ReplacementRendererCount,
            Parts = parts,
            Trails = trails,
            StockTrailRendererId = stockTrailRendererId,
            StockTrailAdjustment = stockTrailAdjustment,
            PlayerColorRgba,
            GameBladeBaseWorld,
            GameBladeTipWorld,
            GameBladeBaseViewport,
            GameBladeTipViewport,
            GameBladeInViewport,
            GameBladeTracksMovement,
            GameBladePoseInput,
            GameBladeSpeedMetresPerSecond,
            GameBladeMovementTimeSeconds,
            EventFrame,
        };

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height)
        {
            foreach (PartObservation part in Parts)
                part.MeasureDisplayPixels(pixels, width, height);
        }

        private void InspectGameBlade(Saber saber, Camera camera, bool gameUpdatedAtTargetPose)
        {
            Vector3 bladeBase = SaberMotion.VisualBottom(saber);
            Vector3 bladeTip = SaberMotion.VisualTop(saber);
            Vector3 viewportBase = camera.WorldToViewportPoint(bladeBase);
            Vector3 viewportTip = camera.WorldToViewportPoint(bladeTip);
            var movement = SaberMotion.VisualMovement(saber).lastAddedData;
            if (UnityValues.Finite(bladeBase) && UnityValues.Finite(bladeTip) && UnityValues.Finite(viewportBase)
                && UnityValues.Finite(viewportTip))
            {
                GameBladeBaseWorld = UnityValues.Components(bladeBase);
                GameBladeTipWorld = UnityValues.Components(bladeTip);
                GameBladeBaseViewport = UnityValues.Components(viewportBase);
                GameBladeTipViewport = UnityValues.Components(viewportTip);
                GameBladeInViewport = PartObservation.Inside(viewportBase, camera)
                    && PartObservation.Inside(viewportTip, camera)
                    && (bladeTip - bladeBase).sqrMagnitude > 0.01f;
                GameBladeTracksMovement = gameUpdatedAtTargetPose && UnityValues.Finite(movement.time)
                    && Near(bladeBase, movement.bottomPos) && Near(bladeTip, movement.topPos);
            }
            if (UnityValues.Finite(movement.time))
                GameBladeMovementTimeSeconds = movement.time;
            float speed = saber.bladeSpeed;
            if (UnityValues.Finite(speed))
                GameBladeSpeedMetresPerSecond = speed;
        }

        private static bool Near(Vector3 actual, Vector3 expected) =>
            Math.Abs(actual.x - expected.x) <= PartObservation.GeometryTolerance
            && Math.Abs(actual.y - expected.y) <= PartObservation.GeometryTolerance
            && Math.Abs(actual.z - expected.z) <= PartObservation.GeometryTolerance;
    }
}
