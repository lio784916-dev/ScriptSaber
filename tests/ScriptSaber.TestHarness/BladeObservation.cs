using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class BladeObservation : MeshObservation
    {
        private static readonly System.Reflection.FieldInfo? ColorManagerField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_colorManager");
        private static readonly System.Reflection.FieldInfo? SaberTrailField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");

        public bool StandardRenderersShown { get; private set; }
        public bool StandardRenderersHidden { get; private set; }
        public int BladeRendererCount { get; private set; }
        public int HandleRendererCount { get; private set; }
        public HandleObservation? Handle { get; private set; }
        public int ReplacementRendererCount { get; private set; }
        public NamedMeshObservation[]? NamedMeshes { get; private set; }
        public TrailObservation[]? Trails { get; private set; }
        public int? StockTrailRendererId { get; private set; }
        public BladePixelMeasurement? BladePixels => DisplayPixels;
        public float[]? GameBladeBaseWorld { get; private set; }
        public float[]? GameBladeTipWorld { get; private set; }
        public float[]? GameBladeBaseViewport { get; private set; }
        public float[]? GameBladeTipViewport { get; private set; }
        public bool GameBladeInViewport { get; private set; }
        public bool GameBladeTracksMovement { get; private set; }
        public string GameBladePoseInput { get; private set; } = "";
        public float? GameBladeSpeedMetresPerSecond { get; private set; }
        public float? GameBladeMovementTimeSeconds { get; private set; }
        public float[]? RenderedBladeBaseWorld => RootWorld;
        public float[]? RenderedBladeTipWorld => EndWorld;
        public float? RenderedBladeLengthMm => LengthMm;
        public float? RenderedBladeBaseErrorMm => RootErrorMm;
        public float? RenderedBladeDirectionErrorDegrees => DirectionErrorDegrees;
        public bool RenderedBladeTracksGame => TracksGame;
        public bool? ExpectedProfile => Profile?.Matches;
        public bool? ContourMatches => Profile?.ContourMatches;
        public float[]? BaseBoundsMinMm => Profile?.BaseBoundsMinMm;
        public float[]? BaseBoundsMaxMm => Profile?.BaseBoundsMaxMm;
        public float[]? TipBoundsMinMm => Profile?.TipBoundsMinMm;
        public float[]? TipBoundsMaxMm => Profile?.TipBoundsMaxMm;
        public float[]? MeasuredEndScale => Profile?.MeasuredEndScale;

        internal static BladeObservation Inspect(Saber saber, SaberModelController? stockModel, Camera camera,
            Vector3 expectedBoundsMm, BladeMaterialExpectation expectedMaterial, BladeProfileExpectation? expectedProfile,
            HandleExpectation? expectedHandle, EtchedSaberExpectation? expectedEtched,
            bool gameUpdatedAtTargetPose, bool controllerPoseInput)
        {
            var observation = new BladeObservation();
            observation.GameBladePoseInput = controllerPoseInput ? "controller" : "saber";
            var visual = Plugin.GetGameplayBlade(saber);
            observation.InspectGameBlade(saber, camera, gameUpdatedAtTargetPose);
            SaberModelController? model = visual?.Model ?? stockModel;
            Color? playerColor = model != null && ColorManagerField?.GetValue(model) is ColorManager colors
                ? colors.ColorForSaberType(saber.saberType) : (Color?)null;
            if (model != null)
            {
                // The game instantiates SaberTrailRenderer outside the saber model hierarchy in SaberTrail.Awake.
                MeshRenderer[] renderers = model.GetComponentsInChildren<MeshRenderer>(true);
                observation.BladeRendererCount = renderers.Count(renderer => renderer.name == SaberVisual.BladeObjectName);
                observation.HandleRendererCount = renderers.Count(renderer => renderer.name == SaberVisual.HandleObjectName);
                observation.ReplacementRendererCount = renderers.Count(SaberVisual.IsReplacementRenderer);
                observation.StandardRenderersShown = renderers.Any(renderer => !SaberVisual.IsReplacementRenderer(renderer)
                    && renderer.GetComponent<MeshFilter>()?.sharedMesh != null
                    && Shown(renderer, camera));
                observation.StockTrailRendererId = GetStockTrailRendererId(model);
            }

            if (visual?.HandleRenderer is MeshRenderer handle && handle != null)
            {
                observation.Handle = new HandleObservation(saber, handle, camera, playerColor, expectedHandle,
                    observation.GameBladeTracksMovement, expectedEtched?.Handle);
            }

            if (visual == null || visual.Renderer == null)
            {
                observation.RecordExpectedMaterial(playerColor, expectedMaterial);
                return observation;
            }

            observation.StandardRenderersHidden = visual.StandardRenderersHidden;
            observation.Trails = visual.Trails.Select(trail => new TrailObservation(trail)).ToArray();
            if (expectedEtched != null)
            {
                observation.NamedMeshes = visual.Parts.Select(part =>
                {
                    NamedMeshExpectation? expected = expectedEtched.Parts.FirstOrDefault(candidate =>
                        candidate.Kind == part.Kind && string.Equals(candidate.Name, part.Name, StringComparison.Ordinal));
                    return new NamedMeshObservation(saber, part, camera, playerColor, expected,
                        expectedEtched.MaterialAtSpeed(expected, observation.GameBladeSpeedMetresPerSecond),
                        observation.GameBladeTracksMovement, expectedEtched.Full);
                }).ToArray();
            }
            var bodyMaterial = expectedEtched?.Full == true
                ? expectedEtched.MaterialAtSpeed(expectedEtched.Parts[0], observation.GameBladeSpeedMetresPerSecond)
                : expectedMaterial;
            observation.InspectMesh(saber, visual.Renderer, camera, playerColor, expectedBoundsMm, bodyMaterial,
                extendsBackwards: false, poseIsCurrent: observation.GameBladeTracksMovement, expectedProfile: expectedProfile);
            return observation;
        }

        private static int? GetStockTrailRendererId(SaberModelController model)
        {
            var trail = SaberTrailField?.GetValue(model) as Behaviour
                ?? model.GetComponentsInChildren<MonoBehaviour>(true).FirstOrDefault(
                    behaviour => behaviour != null && behaviour.GetType().Name == "SaberTrail");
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

        private void InspectGameBlade(Saber saber, Camera camera, bool gameUpdatedAtTargetPose)
        {
            Vector3 bladeBase = saber.saberBladeBottomPosForVisualEffects;
            Vector3 bladeTip = saber.saberBladeTopPosForVisualEffects;
            Vector3 viewportBase = camera.WorldToViewportPoint(bladeBase);
            Vector3 viewportTip = camera.WorldToViewportPoint(bladeTip);
            var movement = saber.movementDataForVisualEffects.lastAddedData;
            if (Finite(bladeBase) && Finite(bladeTip) && Finite(viewportBase) && Finite(viewportTip))
            {
                GameBladeBaseWorld = Components(bladeBase);
                GameBladeTipWorld = Components(bladeTip);
                GameBladeBaseViewport = Components(viewportBase);
                GameBladeTipViewport = Components(viewportTip);
                GameBladeInViewport = Inside(viewportBase, camera) && Inside(viewportTip, camera)
                    && (bladeTip - bladeBase).sqrMagnitude > 0.01f;
                GameBladeTracksMovement = gameUpdatedAtTargetPose && Finite(movement.time)
                    && Near(bladeBase, movement.bottomPos) && Near(bladeTip, movement.topPos);
            }
            if (Finite(movement.time))
                GameBladeMovementTimeSeconds = movement.time;
            float speed = saber.bladeSpeed;
            if (Finite(speed))
                GameBladeSpeedMetresPerSecond = speed;
        }
    }
}
