using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.TestHarness.Checks.Gameplay;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Motion
{
    internal sealed class MotionTrailChecks
    {
        private readonly SaberExpectation? expectedSaber;
        private readonly bool requireTrailOverlap;
        private readonly int expectedFrameCount;
        private readonly IReadOnlyList<TrailFrame> frames;

        internal MotionTrailChecks(SaberExpectation? expectedSaber, bool requireTrailOverlap, int expectedFrameCount,
            IReadOnlyList<TrailFrame> frames)
        {
            this.expectedSaber = expectedSaber;
            this.requireTrailOverlap = requireTrailOverlap;
            this.expectedFrameCount = expectedFrameCount;
            this.frames = frames;
        }

        internal object? CustomTrailFailure { get; private set; }

        private bool FailTrail(string condition, object? expected, object? actual,
            TrailFrame? frame = null, string? hand = null, string? trail = null)
        {
            CustomTrailFailure ??= new { view = frame?.View, phase = frame?.Phase, hand, trail, condition, expected, actual };
            return false;
        }

        internal void AddAssertions(Dictionary<string, bool> assertions, bool complete)
        {
            IReadOnlyList<TrailDefinition>? expectedTrails = expectedSaber?.Trails;
            if (expectedTrails == null)
            {
                assertions.Add("allFramesStockTrails", false);
                assertions.Add("allFramesCustomTrails", false);
                assertions.Add("customTrailMeasurements", FailTrail("expectedTrails", "available", null));
                return;
            }

            bool expectStock = expectedTrails.Any(trail => trail.Kind == Interop.TrailKind.Stock);
            int expectedCustom = expectedTrails.Count(trail => trail.Kind != Interop.TrailKind.Stock);
            int? leftTrail = frames.FirstOrDefault()?.Left.StockTrailRendererId;
            int? rightTrail = frames.FirstOrDefault()?.Right.StockTrailRendererId;
            bool stockFrames = complete && frames.All(frame =>
                frame.Left.StockTrailRendererId.HasValue == expectStock
                && frame.Right.StockTrailRendererId.HasValue == expectStock)
                && (!expectStock || (leftTrail.HasValue && rightTrail.HasValue && leftTrail != rightTrail
                    && frames.All(frame => frame.Left.StockTrailRendererId == leftTrail
                        && frame.Right.StockTrailRendererId == rightTrail)));
            if (expectStock && expectedSaber?.StockTrail is TrailInfo stock && (stock.LengthScale != 1f
                || stock.DurationScale != 1f || stock.OpacityScale != 1f || stock.HasColorOverride != 0))
                stockFrames &= frames.All(frame => (frame.Left.StockTrailAdjustment as StockTrailObservation)?.Matches(stock) == true
                    && (frame.Right.StockTrailAdjustment as StockTrailObservation)?.Matches(stock) == true);
            else
                stockFrames &= frames.All(frame => frame.Left.StockTrailAdjustment == null
                    && frame.Right.StockTrailAdjustment == null);
            assertions["allFramesStockTrails"] = stockFrames;

            bool customFrames = (complete || FailTrail("completeFrames", expectedFrameCount, frames.Count))
                && frames.All(frame => HasCustomTrails(frame, "left", frame.Left, expectedCustom, expectedTrails)
                    && HasCustomTrails(frame, "right", frame.Right, expectedCustom, expectedTrails));
            assertions["allFramesCustomTrails"] = customFrames;
            assertions["customTrailMeasurements"] = customFrames
                && frames.All(frame => TrailOrderMatches(frame, expectedTrails))
                && OverlapMatches(expectedTrails)
                && frames.All(frame => TrailMeasurementsMatch(frame, "left", frame.Left, expectedTrails)
                    && TrailMeasurementsMatch(frame, "right", frame.Right, expectedTrails));
        }

        private bool OverlapMatches(IReadOnlyList<TrailDefinition> expected)
        {
            if (!requireTrailOverlap)
                return true;
            string trail = expected[0].Name;
            int count = frames.Sum(frame => frame.TrailOverlapPixels.Length);
            if (count < TrailOverlap.MinimumSamples)
                return FailTrail("overlapPixelCount", TrailOverlap.MinimumSamples, count, trail: trail);
            foreach (TrailFrame frame in frames)
            {
                foreach (TrailOverlap sample in frame.TrailOverlapPixels)
                {
                    if (!sample.Matches)
                        return FailTrail("overlapPixelColor", new { rgb = sample.Expected, tolerance = TrailOverlap.Tolerance },
                            new { sample.X, sample.Y, sample.Rgb, sample.Coverage }, frame, sample.Hand, trail);
                }
            }
            return true;
        }

        private bool TrailOrderMatches(TrailFrame frame, IReadOnlyList<TrailDefinition> expected)
        {
            Vector3 camera = frame.CameraPosition;
            var entries = new List<(TrailObservation Trail, int Hand, int Definition, float Distance)>();
            for (int hand = 0; hand < 2; hand++)
            {
                SaberTrailObservation blade = hand == 0 ? frame.Left : frame.Right;
                int definition = 0;
                foreach (TrailDefinition trail in expected)
                {
                    if (trail.Kind == Interop.TrailKind.Stock)
                        continue;
                    TrailObservation? observed = blade.Trails?.FirstOrDefault(candidate => candidate.Name == trail.Name);
                    if (observed == null)
                        return FailTrail("trailForSorting", trail.Name, null, frame, hand == 0 ? "left" : "right", trail.Name);
                    var center = new Vector3(
                        observed.BoundsCenter[0], observed.BoundsCenter[1], observed.BoundsCenter[2]);
                    entries.Add((observed, hand, definition++, (center - camera).sqrMagnitude));
                }
            }
            entries.Sort((first, second) =>
            {
                int comparison = second.Distance.CompareTo(first.Distance);
                if (comparison != 0)
                    return comparison;
                comparison = first.Hand.CompareTo(second.Hand);
                return comparison != 0 ? comparison : first.Definition.CompareTo(second.Definition);
            });
            for (int order = 0; order < entries.Count; order++)
            {
                var entry = entries[order];
                if (entry.Trail.SortingOrder != order)
                    return FailTrail("sortingOrder", order, new { entry.Trail.SortingOrder, distanceSquared = entry.Distance },
                        frame, entry.Hand == 0 ? "left" : "right", entry.Trail.Name);
            }
            return true;
        }

        private bool HasCustomTrails(TrailFrame frame, string hand, SaberTrailObservation blade, int count,
            IReadOnlyList<TrailDefinition> expected)
        {
            if (blade.Trails == null || blade.Trails.Length != count)
                return FailTrail("customTrailCount", count, blade.Trails?.Length, frame, hand);
            foreach (TrailDefinition trail in expected.Where(trail => trail.Kind != Interop.TrailKind.Stock))
            {
                string kind = trail.Kind.ToString().ToLowerInvariant();
                if (!blade.Trails.Any(observed => observed.Name == trail.Name && observed.Kind == kind
                    && observed.RendererInstanceId != 0 && observed.MeshInstanceId != 0
                    && observed.RendererShown && observed.SampleCount >= 2 && observed.LengthMm > 20f))
                {
                    bool Fail(string condition, object wanted, object? actual) =>
                        FailTrail(condition, wanted, actual, frame, hand, trail.Name);
                    TrailObservation? observed = blade.Trails.FirstOrDefault(candidate => candidate.Name == trail.Name);
                    if (observed == null)
                        return Fail("customTrailPresence", trail.Name, null);
                    if (observed.Kind != kind)
                        return Fail("customTrailKind", kind, observed.Kind);
                    if (observed.RendererInstanceId == 0)
                        return Fail("customTrailRendererInstanceId", "nonzero", observed.RendererInstanceId);
                    if (observed.MeshInstanceId == 0)
                        return Fail("customTrailMeshInstanceId", "nonzero", observed.MeshInstanceId);
                    if (!observed.RendererShown)
                        return Fail("customTrailRendererShown", true, observed.RendererShown);
                    if (observed.SampleCount < 2)
                        return Fail("customTrailSampleCount", 2, observed.SampleCount);
                    return Fail("customTrailLengthMm", new { greaterThan = 20f }, observed.LengthMm);
                }
            }
            return true;
        }

        private bool TrailMeasurementsMatch(TrailFrame frame, string hand, SaberTrailObservation side,
            IReadOnlyList<TrailDefinition> expected)
        {
            if (side.Trails == null)
                return FailTrail("trailObservations", "available", null, frame, hand);
            SaberObservation blade = side.Saber;
            float? speed = blade.GameBladeSpeedMetresPerSecond;
            MaterialExpectation?[] materials = expectedSaber?.TrailMaterialsAt(speed, blade.Hand)
                ?? Array.Empty<MaterialExpectation?>();
            PaintInfo?[] frameUpdates = expectedSaber?.TrailUpdatesAt(speed, blade.Hand)
                ?? Array.Empty<PaintInfo?>();
            for (int index = 0; index < expected.Count; index++)
            {
                TrailDefinition trail = expected[index];
                if (trail.Kind == Interop.TrailKind.Stock)
                    continue;
                TrailObservation? observed = side.Trails.FirstOrDefault(candidate => candidate.Name == trail.Name);
                bool Fail(string condition, object? wanted, object? actual) =>
                    FailTrail(condition, wanted, actual, frame, hand, trail.Name);
                if (observed == null)
                    return Fail("trailObservation", trail.Name, null);
                if (!BlendSetupMatches(trail, observed, Fail))
                    return false;
                float widthMm = trail.Kind == Interop.TrailKind.Line
                    ? trail.Width * 1000f
                    : (trail.Top - trail.Bottom) * 1000f;
                float widthToleranceMm = Math.Max(0.1f, widthMm * 0.01f);
                if (!observed.MeshAndTimesValid)
                    return Fail("meshAndTimesValid", true, new { observed.MeshAndTimesValid, observed.SampleCount,
                        observed.RawSampleCount, observed.IndexCount, observed.Now });
                if (!UnityValues.Finite(observed.HeadAlignmentErrorMm)
                    || observed.HeadAlignmentErrorMm < 0f || observed.HeadAlignmentErrorMm > 1f)
                    return Fail("headAlignmentErrorMm", new { minimum = 0f, maximum = 1f }, observed.HeadAlignmentErrorMm);
                if (observed.MinimumWidthMm < widthMm - widthToleranceMm)
                    return Fail("minimumWidthMm", widthMm - widthToleranceMm, observed.MinimumWidthMm);
                if (observed.MaximumWidthMm > widthMm + widthToleranceMm)
                    return Fail("maximumWidthMm", widthMm + widthToleranceMm, observed.MaximumWidthMm);
                PaintInfo? update = frameUpdates.ElementAtOrDefault(index);
                if (update is PaintInfo current && current.StopCount == 1)
                {
                    if (!SolidTrailMatches(blade, trail, materials.ElementAtOrDefault(index), observed, Fail))
                        return false;
                }
                else if (update is PaintInfo gradientUpdate)
                {
                    IReadOnlyList<ColorStop>? stops = TrailDefinition.Stops(gradientUpdate);
                    if (stops == null)
                        return Fail("frameGradientStops", "2 to 4 gradient stops",
                            new { speed, gradientUpdate.StopCount, observed.GradientStopPositions });
                    bool FailGradient(string condition, object? wanted, object? actual) =>
                        Fail(condition, new { value = wanted, speed, stopPositions = stops.Select(stop => stop.Age).ToArray() },
                            new { value = actual, stopPositions = observed.GradientStopPositions });
                    if (!GradientMaterialMatches(blade, trail, observed, FailGradient)
                        || !GradientTrailMatches(blade, trail, index, observed, stops, FailGradient))
                        return false;
                }
                else if (trail.Gradient != null)
                {
                    if (!GradientMaterialMatches(blade, trail, observed, Fail)
                        || !GradientTrailMatches(blade, trail, index, observed, null, Fail))
                        return false;
                }
                else if (!SolidTrailMatches(blade, trail, materials.ElementAtOrDefault(index), observed, Fail))
                {
                    return false;
                }
            }
            return true;
        }

        private static bool BlendSetupMatches(TrailDefinition trail, TrailObservation observed,
            Func<string, object?, object?, bool> fail)
        {
            bool alpha = trail.Blend == TrailBlend.Alpha;
            string blend = alpha ? "alpha" : "additive";
            return (observed.Blend == blend || fail("blend", blend, observed.Blend))
                && (observed.ShaderName == "ScriptSaber/Trail" || fail("shaderName", "ScriptSaber/Trail", observed.ShaderName))
                && (observed.PassCount == 2 || fail("passCount", 2, observed.PassCount))
                && (observed.BloomPassEnabled == alpha || fail("bloomPassEnabled", alpha, observed.BloomPassEnabled));
        }

        private static bool SolidTrailMatches(
            SaberObservation blade,
            TrailDefinition trail,
            MaterialExpectation? expectation,
            TrailObservation observed,
            Func<string, object?, object?, bool> fail)
        {
            Color? playerColor = blade.PlayerColorRgba is float[] player && player.Length >= 3
                ? new Color(player[0], player[1], player[2]) : (Color?)null;
            float[]? expected = expectation?.GetStoredMaterialColor(playerColor);
            if (expected == null)
                return fail("solidMaterialExpectation", "available", new { colorSource = expectation?.ColorSource, blade.PlayerColorRgba });
            bool alpha = trail.Blend == TrailBlend.Alpha;
            float bloomAlpha = expected[3];
            if (alpha)
                expected[3] = 1f;
            if (!MaterialExpectation.Matches(observed.ColorRgba, expected))
                return fail("solidMaterialColor", expected, observed.ColorRgba);
            if (!alpha)
                return true;
            int expectedVertices = observed.SampleTimes.Length * 2;
            if (observed.SampleTimes.Length < 2)
                return fail("solidSectionCount", 2, observed.SampleTimes.Length);
            if (observed.VertexColors.Length != expectedVertices)
                return fail("solidVertexColorCount", expectedVertices, observed.VertexColors.Length);
            if (observed.VertexUvs.Length != expectedVertices)
                return fail("solidVertexUvCount", expectedVertices, observed.VertexUvs.Length);
            for (int index = 0; index < observed.SampleTimes.Length; index++)
            {
                float intensity = IntensityAt(trail, observed, index);
                for (int slot = index * 2; slot < index * 2 + 2; slot++)
                {
                    if (!Approximately(observed.VertexColors[slot][3], intensity))
                        return fail("solidVertexAlpha", intensity, new { section = index, vertex = slot,
                            sampleTime = observed.SampleTimes[index], observed.Now, alpha = observed.VertexColors[slot][3] });
                    if (!Approximately(observed.VertexUvs[slot][0], bloomAlpha))
                        return fail("solidBloomAlpha", bloomAlpha, new { section = index, vertex = slot,
                            bloomAlpha = observed.VertexUvs[slot][0] });
                }
            }
            return true;
        }

        private static float IntensityAt(TrailDefinition trail, TrailObservation observed, int index)
        {
            float newness = trail.Duration > 0f
                ? Mathf.Clamp01((observed.SampleTimes[index] - (observed.Now - trail.Duration)) / trail.Duration)
                : 1f;
            return newness * trail.Opacity;
        }

        private const float FloatEpsilon = 1.1920929e-7f;

        private static bool Approximately(float actual, float expected)
        {
            float tolerance = Math.Max(1f, Math.Abs(expected)) * 0.00001f;
            return Math.Abs(actual - expected) <= tolerance;
        }

        private static bool GradientMaterialMatches(
            SaberObservation blade,
            TrailDefinition trail,
            TrailObservation observed,
            Func<string, object?, object?, bool> fail)
        {
            Color? playerColor = blade.PlayerColorRgba is float[] player && player.Length >= 3
                ? new Color(player[0], player[1], player[2]) : (Color?)null;
            float[]? expected = new MaterialExpectation(
                BladeColorSource.FixedSrgb, 255, 255, 255, trail.Material.Emission)
                .GetStoredMaterialColor(playerColor);
            if (expected == null)
                return fail("gradientMaterialExpectation", "available", blade.PlayerColorRgba);
            expected[3] = 1f;
            return MaterialExpectation.Matches(observed.ColorRgba, expected)
                || fail("gradientMaterialColor", expected, observed.ColorRgba);
        }

        private bool GradientTrailMatches(
            SaberObservation blade,
            TrailDefinition trail,
            int trailIndex,
            TrailObservation observed,
            IReadOnlyList<ColorStop>? stops,
            Func<string, object?, object?, bool> fail)
        {
            int expectedVertices = observed.SampleTimes.Length * 2;
            if (expectedSaber == null)
                return fail("gradientExpectation", "available", null);
            if (observed.SampleTimes.Length < 2)
                return fail("gradientSectionCount", 2, observed.SampleTimes.Length);
            if (observed.VertexColors.Length != expectedVertices)
                return fail("gradientVertexColorCount", expectedVertices, observed.VertexColors.Length);
            float[]? ages = observed.SampleAges;
            if (ages == null || ages.Length != observed.SampleTimes.Length)
                return fail("gradientAgeCount", observed.SampleTimes.Length, ages?.Length);
            for (int index = 0; index < ages.Length; index++)
            {
                float newness = trail.Duration > 0f
                    ? Mathf.Clamp01((observed.SampleTimes[index] - (observed.Now - trail.Duration)) / trail.Duration)
                    : 1f;
                float expectedAge = 1f - newness;
                // Mono and Rust may round `now - duration` differently, so allow a few f32 steps of the game time.
                float ageTolerance = trail.Duration > 0f
                    ? Math.Max(0.00001f, 4f * Math.Abs(observed.Now) * FloatEpsilon / trail.Duration)
                    : 0.00001f;
                if (Math.Abs(ages[index] - expectedAge) > ageTolerance)
                    return fail("gradientAge", expectedAge, new { value = ages[index], section = index,
                        sampleTime = observed.SampleTimes[index], observed.Now, duration = trail.Duration });
            }
            // Sampling at the observed age preserves the same sRGB byte rounding as the renderer.
            uint playerColorSrgb = PlayerColorSrgb(blade.PlayerColorRgba);
            TrailColorSample[] samples = expectedSaber.TrailSamplesAt(
                trailIndex, ages, playerColorSrgb, blade.GameBladeSpeedMetresPerSecond ?? 0f, blade.Hand);
            bool alpha = trail.Blend == TrailBlend.Alpha;
            var expected = new float[samples.Length][];
            var expectedBloom = new float[samples.Length];
            for (int index = 0; index < samples.Length; index++)
            {
                float intensity = (1f - ages[index]) * trail.Opacity;
                Color color = new Color(
                    (samples[index].Color & 0xFF) / 255f,
                    (samples[index].Color >> 8 & 0xFF) / 255f,
                    (samples[index].Color >> 16 & 0xFF) / 255f);
                if (QualitySettings.activeColorSpace == ColorSpace.Linear) color = color.linear;
                color.r *= intensity;
                color.g *= intensity;
                color.b *= intensity;
                expectedBloom[index] = samples[index].BloomAlpha;
                color.a = alpha ? intensity : samples[index].BloomAlpha * intensity;
                expected[index] = new[] { color.r, color.g, color.b, color.a };
            }
            for (int index = 0; index < expected.Length; index++)
            {
                for (int slot = index * 2; slot < index * 2 + 2; slot++)
                {
                    if (!MaterialExpectation.Matches(observed.VertexColors[slot], expected[index]))
                        return GradientVertexFailure("gradientVertexColor", index, slot, expected[index], observed.VertexColors[slot]);
                }
            }
            if (alpha)
            {
                if (observed.VertexUvs.Length != expectedVertices)
                    return fail("gradientVertexUvCount", expectedVertices, observed.VertexUvs.Length);
                for (int index = 0; index < expectedBloom.Length; index++)
                {
                    for (int vertex = 0; vertex < 2; vertex++)
                    {
                        int slot = index * 2 + vertex;
                        if (!Approximately(observed.VertexUvs[slot][0], expectedBloom[index]))
                            return GradientVertexFailure("gradientBloomAlpha", index, slot, expectedBloom[index],
                                observed.VertexUvs[slot][0]);
                    }
                }
            }
            return true;

            bool GradientVertexFailure(string condition, int index, int slot, object expectedValue, object actualValue) =>
                fail(condition, expectedValue,
                    new { value = actualValue, section = index, vertex = slot, age = ages[index],
                        sampleTime = observed.SampleTimes[index], observed.Now });
        }

        private static uint PlayerColorSrgb(float[]? rgba)
        {
            if (rgba == null || rgba.Length < 3)
                return 0;
            var color = new Color(rgba[0], rgba[1], rgba[2]);
            Color32 bytes = color;
            return (uint)bytes.r | ((uint)bytes.g << 8) | ((uint)bytes.b << 16) | 0xFF000000u;
        }

        internal sealed class TrailFrame
        {
            internal TrailFrame(string view, float phase, Vector3 cameraPosition, SaberTrailObservation left,
                SaberTrailObservation right, TrailOverlap[] trailOverlapPixels)
            {
                View = view;
                Phase = phase;
                CameraPosition = cameraPosition;
                Left = left;
                Right = right;
                TrailOverlapPixels = trailOverlapPixels;
            }

            internal string View { get; }
            internal float Phase { get; }
            internal Vector3 CameraPosition { get; }
            internal SaberTrailObservation Left { get; }
            internal SaberTrailObservation Right { get; }
            internal TrailOverlap[] TrailOverlapPixels { get; }
        }
    }
}
