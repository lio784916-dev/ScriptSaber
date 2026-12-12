using System;
using System.Linq;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Trails
{
    internal sealed class SaberTrailObservation
    {
        private SaberTrailObservation(SaberObservation saber, TrailObservation[]? trails, int? stockTrailRendererId,
            StockTrailObservation? stockTrailAdjustment)
        {
            Saber = saber;
            Trails = trails;
            StockTrailRendererId = stockTrailRendererId;
            StockTrailAdjustment = stockTrailAdjustment;
        }

        internal SaberObservation Saber { get; }
        internal TrailObservation[]? Trails { get; }
        internal int? StockTrailRendererId { get; }
        internal StockTrailObservation? StockTrailAdjustment { get; }

        internal static SaberTrailObservation Inspect(Saber saber, SaberModelController? stockModel, Camera camera,
            SaberExpectation? expected, bool gameUpdatedAtTargetPose, bool controllerPoseInput,
            Action<PartObservation, Material?>? observeSurface = null)
        {
            TrailObservation[]? trails = null;
            int? stockTrailRendererId = null;
            StockTrailObservation? stockTrailAdjustment = null;
            var observation = SaberObservation.Inspect(saber, stockModel, camera, expected, gameUpdatedAtTargetPose,
                controllerPoseInput, ObserveStock, ObserveCustom, observeSurface);
            return new SaberTrailObservation(observation, trails, stockTrailRendererId, stockTrailAdjustment);

            void ObserveStock(SaberModelController model)
            {
                Behaviour? original = StockTrailObservation.GetStockTrail(model);
                Behaviour? adjusted = StockTrailObservation.GetAdjustedStockTrail(original);
                stockTrailRendererId = StockTrailObservation.GetStockTrailRendererId(adjusted ?? original);
                if (original != null && adjusted != null)
                    stockTrailAdjustment = new StockTrailObservation(original, adjusted);
            }

            void ObserveCustom(SaberVisual visual)
            {
                trails = visual.Trails.Select(trail =>
                    new TrailObservation(trail, saber, visual.Runtime.PoseCount(visual.HandIndex, trail.Index))).ToArray();
            }
        }

        internal object ToJson(object[]? parts = null) =>
            Saber.ToJson(parts ?? Saber.Parts.Select(part => part.ToJson()).ToArray(),
                Trails, StockTrailRendererId, StockTrailAdjustment);

        internal static (bool StandardBody, int? StandardTrailRendererId) ObserveStandard(Saber saber, Camera camera)
        {
            var controlled = new ControlledSaber(saber, UnityEngine.Object.FindObjectsOfType<SaberModelContainer>());
            var model = controlled.StockModel;
            var original = model == null ? null : StockTrailObservation.GetStockTrail(model);
            var observation = Inspect(saber, model, camera, null, false, false);
            bool untouched = SaberFeature.GetGameplayBlade(saber) == null && observation.Saber.ReplacementRendererCount == 0;
            return (untouched && observation.Saber.StandardRenderersShown,
                untouched && StockTrailObservation.GetAdjustedStockTrail(original) == null
                    ? StockTrailObservation.GetStockTrailRendererId(original) : null);
        }
    }
}
