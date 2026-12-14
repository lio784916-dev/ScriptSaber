using System;
using System.Linq;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Smoke
{
    internal sealed class Sweep
    {
        internal Sweep(uint hand, TrailObservation? trail, float[]? game, Camera camera,
            Color32[] pixels, int width, int height)
        {
            Hand = hand;
            if (trail == null || game == null) return;
            MeshMatches = trail.Name == "ribbon" && trail.RendererShown && trail.MeshAndTimesValid
                && trail.SampleCount >= 2 && trail.IndexCount >= 6 && trail.LengthMm > 20f
                && Enumerable.Range(0, 3).All(i => Math.Abs(trail.TintLinear[i] - MaterialExpectation.Linear(game[i])) <= 1f / 255f);
            var region = PixelRegion.ProjectTriangles(camera, trail.PlaneVertices, trail.PlaneIndices);
            var result = region?.Measure(pixels, width, height);
            if (!result.HasValue) return;
            var value = result.Value;
            SampleCount = value.Samples;
            MeanRgb = new[] { value.Red, value.Green, value.Blue };
            int high = Array.IndexOf(game, game.Take(3).Max());
            int low = Array.IndexOf(game, game.Take(3).Min());
            PixelsMatch = SampleCount >= 64 && MeanRgb[high] >= 0.15
                && (game[high] - game[low] < 0.1f || MeanRgb[high] - MeanRgb[low] >= 0.05);
        }

        public uint Hand { get; }
        public bool MeshMatches { get; }
        public int SampleCount { get; }
        public double[]? MeanRgb { get; }
        public bool PixelsMatch { get; }
    }
}
