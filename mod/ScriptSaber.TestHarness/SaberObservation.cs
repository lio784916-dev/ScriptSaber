using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    /// <summary>
    /// One gameplay saber: the parts the product mod built, the trails, and the game's own blade.
    /// </summary>
    internal sealed class SaberObservation
    {
        private static readonly System.Reflection.FieldInfo? ColorManagerField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_colorManager");
        private static readonly System.Reflection.FieldInfo? SaberTrailField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");

        public bool StandardRenderersShown { get; private set; }
        public bool StandardRenderersHidden { get; private set; }
        public int ReplacementRendererCount { get; private set; }
        public PartObservation[] Parts { get; private set; } = Array.Empty<PartObservation>();
        public TrailObservation[]? Trails { get; private set; }
        public int? StockTrailRendererId { get; private set; }
        public float[]? PlayerColorRgba { get; private set; }
        public float[]? GameBladeBaseWorld { get; private set; }
        public float[]? GameBladeTipWorld { get; private set; }
        public float[]? GameBladeBaseViewport { get; private set; }
        public float[]? GameBladeTipViewport { get; private set; }
        public bool GameBladeInViewport { get; private set; }
        public bool GameBladeTracksMovement { get; private set; }
        public string GameBladePoseInput { get; private set; } = "";
        public float? GameBladeSpeedMetresPerSecond { get; private set; }
        public float? GameBladeMovementTimeSeconds { get; private set; }

        internal static SaberObservation Inspect(Saber saber, SaberModelController? stockModel, Camera camera,
            SaberExpectation? expected, bool gameUpdatedAtTargetPose, bool controllerPoseInput)
        {
            var observation = new SaberObservation();
            observation.GameBladePoseInput = controllerPoseInput ? "controller" : "saber";
            SaberVisual? visual = Plugin.GetGameplayBlade(saber);
            observation.InspectGameBlade(saber, camera, gameUpdatedAtTargetPose);
            SaberModelController? model = visual?.Model ?? stockModel;
            Color? playerColor = null;
            if (model != null && ColorManagerField?.GetValue(model) is ColorManager colors)
            {
                playerColor = colors.ColorForSaberType(saber.saberType);
                observation.PlayerColorRgba = PartObservation.Rgba(playerColor);
            }
            if (model != null)
            {
                // The game instantiates SaberTrailRenderer outside the saber model hierarchy in SaberTrail.Awake.
                MeshRenderer[] renderers = model.GetComponentsInChildren<MeshRenderer>(true);
                observation.ReplacementRendererCount = renderers.Count(SaberVisual.IsReplacementRenderer);
                observation.StandardRenderersShown = renderers.Any(renderer => !SaberVisual.IsReplacementRenderer(renderer)
                    && renderer.GetComponent<MeshFilter>()?.sharedMesh != null
                    && PartObservation.Shown(renderer, camera));
                observation.StockTrailRendererId = GetStockTrailRendererId(model);
            }

            if (visual == null || visual.Renderer == null)
                return observation;

            observation.StandardRenderersHidden = visual.StandardRenderersHidden;
            observation.Trails = visual.Trails.Select(trail => new TrailObservation(trail, saber)).ToArray();
            MaterialExpectation?[] materials = expected != null
                ? expected.MaterialsAt(observation.GameBladeSpeedMetresPerSecond)
                : Array.Empty<MaterialExpectation?>();
            observation.Parts = visual.Parts.Select((part, index) => new PartObservation(part,
                expected != null && index < expected.Parts.Count ? expected.Parts[index] : null,
                index < materials.Length ? materials[index] : null, playerColor, saber, camera)).ToArray();
            return observation;
        }

        internal int[] AppendTriangles(List<StripeProbe.Triangle> triangles)
        {
            var first = new int[Parts.Length];
            for (int index = 0; index < Parts.Length; index++)
                first[index] = Parts[index].AppendTriangles(triangles);
            return first;
        }

        internal void AttachStripes(CameraSnapshot camera, int width, int height, IReadOnlyList<StripeProbe.Triangle> occluders,
            int[] firstTriangles)
        {
            for (int index = 0; index < Parts.Length; index++)
                Parts[index].AttachStripes(camera, width, height, occluders, firstTriangles[index]);
        }

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height)
        {
            foreach (PartObservation part in Parts)
                part.MeasureDisplayPixels(pixels, width, height);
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
            if (PartObservation.Finite(bladeBase) && PartObservation.Finite(bladeTip) && PartObservation.Finite(viewportBase)
                && PartObservation.Finite(viewportTip))
            {
                GameBladeBaseWorld = PartObservation.Components(bladeBase);
                GameBladeTipWorld = PartObservation.Components(bladeTip);
                GameBladeBaseViewport = PartObservation.Components(viewportBase);
                GameBladeTipViewport = PartObservation.Components(viewportTip);
                GameBladeInViewport = PartObservation.Inside(viewportBase, camera)
                    && PartObservation.Inside(viewportTip, camera)
                    && (bladeTip - bladeBase).sqrMagnitude > 0.01f;
                GameBladeTracksMovement = gameUpdatedAtTargetPose && PartObservation.Finite(movement.time)
                    && Near(bladeBase, movement.bottomPos) && Near(bladeTip, movement.topPos);
            }
            if (PartObservation.Finite(movement.time))
                GameBladeMovementTimeSeconds = movement.time;
            float speed = saber.bladeSpeed;
            if (PartObservation.Finite(speed))
                GameBladeSpeedMetresPerSecond = speed;
        }

        private static bool Near(Vector3 actual, Vector3 expected) =>
            Math.Abs(actual.x - expected.x) <= PartObservation.GeometryTolerance
            && Math.Abs(actual.y - expected.y) <= PartObservation.GeometryTolerance
            && Math.Abs(actual.z - expected.z) <= PartObservation.GeometryTolerance;
    }
}
