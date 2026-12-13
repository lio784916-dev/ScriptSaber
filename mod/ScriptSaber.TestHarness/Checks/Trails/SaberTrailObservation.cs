using System;
using System.Linq;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Trails
{
    internal delegate (int? RendererId, object? Adjustment) ObserveStockTrail(SaberModelController model);

    internal sealed class SaberTrailObservation
    {
        private SaberTrailObservation(SaberObservation saber, TrailObservation[]? trails, int? stockTrailRendererId,
            object? stockTrailAdjustment)
        {
            Saber = saber;
            Trails = trails;
            StockTrailRendererId = stockTrailRendererId;
            StockTrailAdjustment = stockTrailAdjustment;
        }

        internal SaberObservation Saber { get; }
        internal TrailObservation[]? Trails { get; }
        internal int? StockTrailRendererId { get; }
        internal object? StockTrailAdjustment { get; }

        internal static SaberTrailObservation Inspect(Saber saber, SaberModelController? stockModel, Camera camera,
            SaberExpectation? expected, bool gameUpdatedAtTargetPose, bool controllerPoseInput, ObserveStockTrail? observeStockTrail,
            Action<PartObservation, Material?>? observeSurface = null)
        {
            TrailObservation[]? trails = null;
            int? stockTrailRendererId = null;
            object? stockTrailAdjustment = null;
            var observation = SaberObservation.Inspect(saber, stockModel, camera, expected, gameUpdatedAtTargetPose,
                controllerPoseInput, ObserveStock, ObserveCustom, observeSurface);
            return new SaberTrailObservation(observation, trails, stockTrailRendererId, stockTrailAdjustment);

            void ObserveStock(SaberModelController model)
            {
                if (observeStockTrail != null)
                    (stockTrailRendererId, stockTrailAdjustment) = observeStockTrail(model);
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
    }
}
