using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness
{
    internal sealed class MotionCapture : IDisposable
    {
        private const double SwingSeconds = 0.8;
        private const double SettleSeconds = 0.6;
        private const double SlowFrameMilliseconds = 1000.0 / 30;
        private const double HitchMilliseconds = 100.0;
        private const int MaximumRetriesPerView = 2;
        private static readonly float[] SamplePhases = { 0.22f, 0.50f, 0.78f };
        private static readonly string[] Views = { "front", "oblique" };
        private static readonly Vector3[] CameraPositions =
        {
            new Vector3(0f, 1.65f, -1.75f),
            new Vector3(1.02f, 1.65f, -1.66f),
        };
        private static readonly Vector3 CameraTarget = new Vector3(0f, 1.41f, 0.16f);
        internal static IReadOnlyList<string> ImageNames { get; } = Array.AsReadOnly(new[]
        {
            "front-01.png", "frame.png", "front-03.png", "oblique-01.png", "oblique-02.png", "oblique-03.png",
        });

        private static MotionCapture? activeCapture;
        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.MotionCapture");
        private readonly SaberManager sabers;
        private readonly Camera camera;
        private readonly MainEffectController effect;
        private readonly Pose originalCamera;
        private readonly ControlledSaber left;
        private readonly ControlledSaber right;
        private readonly Action<string, byte[]> writeImage;
        private readonly SaberExpectation? expectedSaber;
        private readonly List<MotionFrame> frames = new List<MotionFrame>(ImageNames.Count);
        private readonly List<string> warnings = new List<string>();
        private readonly List<double> frameIntervals = new List<double>();
        private int viewIndex;
        private int sampleIndex;
        private int posedFrame = -1;
        private int measuredFrame = -1;
        private int cameraFrame = -1;
        private int postprocessedFrame = -1;
        private double viewStartsAt = double.PositiveInfinity;
        private double elapsedMilliseconds;
        private double unscaledFrameMilliseconds;
        private double longestHitchMilliseconds;
        private float phase;
        private bool sampleDue;
        private bool hitchSinceCapture;

        internal MotionCapture(SaberManager sabers, Camera camera, MainEffectController effect,
            Action<string, byte[]> writeImage, SaberExpectation? expected)
        {
            this.sabers = sabers;
            this.camera = camera;
            this.effect = effect;
            this.writeImage = writeImage;
            expectedSaber = expected;
            originalCamera = LocalPose(camera.transform);
            var containers = Object.FindObjectsOfType<SaberModelContainer>();
            left = new ControlledSaber(sabers.leftSaber, containers);
            right = new ControlledSaber(sabers.rightSaber, containers);
            if (left.InputTransform == right.InputTransform)
                throw new InvalidOperationException("The left and right gameplay sabers share the same pose input.");
        }

        internal IReadOnlyList<MotionFrame> Frames => frames;
        internal IReadOnlyList<string> Warnings => warnings;
        internal MotionFrame Reference => frames[1];

        internal IEnumerator<object?> Run(float deadline)
        {
            if (activeCapture != null)
                throw new InvalidOperationException("Another motion capture is already active.");

            var screenshots = new List<Texture2D>(ImageNames.Count);
            try
            {
                activeCapture = this;
                harmony.Patch(UpdateMethod<SaberManager>(),
                    prefix: new HarmonyMethod(typeof(MotionCapture), nameof(ApplyControllerPoses)),
                    postfix: new HarmonyMethod(typeof(MotionCapture), nameof(RecordSaberUpdate)));
                if (left.Controller != null || right.Controller != null)
                    harmony.Patch(UpdateMethod<VRController>(),
                        prefix: new HarmonyMethod(typeof(MotionCapture), nameof(AllowControllerTracking)));
                Camera.onPreCull += SetCaptureCamera;
                effect.afterImageEffectEvent += RecordPostprocess;

                for (viewIndex = 0; viewIndex < Views.Length && Time.realtimeSinceStartup < deadline; viewIndex++)
                {
                    int retries = 0;
                    while (true)
                    {
                        viewStartsAt = double.PositiveInfinity;
                        sampleIndex = 0;
                        frameIntervals.Clear();
                        hitchSinceCapture = false;
                        longestHitchMilliseconds = 0d;
                        double settledAt = Time.realtimeSinceStartupAsDouble + SettleSeconds;
                        while (Time.realtimeSinceStartupAsDouble < settledAt && Time.realtimeSinceStartup < deadline)
                            yield return null;

                        viewStartsAt = Time.realtimeSinceStartupAsDouble;
                        bool restart = false;
                        while (sampleIndex < SamplePhases.Length && Time.realtimeSinceStartup < deadline)
                        {
                            yield return new WaitForEndOfFrame();
                            int frame = Time.frameCount;
                            if (!sampleDue || posedFrame != frame || cameraFrame != frame || postprocessedFrame != frame)
                                continue;

                            if (hitchSinceCapture && retries < MaximumRetriesPerView)
                            {
                                retries++;
                                warnings.Add(FormattableString.Invariant(
                                    $"{Views[viewIndex]}: a {longestHitchMilliseconds:F2} ms frame interval exceeded {HitchMilliseconds:F0} ms before sample {sampleIndex + 1}; discarded the attempt and restarted the swing ({retries} of {MaximumRetriesPerView} retries)."));
                                DiscardViewFrames(screenshots);
                                restart = true;
                                break;
                            }

                            var stopwatch = Stopwatch.StartNew();
                            var screenshot = ScreenCapture.CaptureScreenshotAsTexture()
                                ?? throw new InvalidOperationException("Unity did not return the composed gameplay frame.");
                            screenshots.Add(screenshot);
                            var cameraSnapshot = new CameraSnapshot(camera);
                            var leftObservation = Observe(left, frame);
                            var rightObservation = Observe(right, frame);
                            stopwatch.Stop();
                            frames.Add(new MotionFrame(ImageNames[frames.Count], Views[viewIndex], sampleIndex + 1,
                                phase, frame, unscaledFrameMilliseconds, elapsedMilliseconds,
                                stopwatch.Elapsed.TotalMilliseconds, screenshot.width, screenshot.height,
                                cameraSnapshot, leftObservation, rightObservation));
                            hitchSinceCapture = false;
                            longestHitchMilliseconds = 0d;
                            sampleIndex++;
                        }
                        if (!restart)
                            break;
                    }
                    RecordTimingWarning(Views[viewIndex]);
                }
            }
            finally
            {
                try
                {
                    Dispose();
                    // Defer pixel measurement and PNG encoding until the trajectory is over.
                    for (int index = 0; index < frames.Count; index++)
                        MeasureAndWriteFrame(frames[index], screenshots[index]);
                }
                finally
                {
                    foreach (var screenshot in screenshots)
                        Object.Destroy(screenshot);
                }
            }

            if (frames.Count != ImageNames.Count)
                throw new TimeoutException($"The FPFC burst captured {frames.Count} of {ImageNames.Count} postprocessed frames. "
                    + $"Last Unity frames: pose={posedFrame}, saber={measuredFrame}, camera={cameraFrame}, "
                    + $"postprocess={postprocessedFrame}.");
        }

        internal static int CountReplacementRenderers() =>
            Object.FindObjectsOfType<MeshRenderer>(true).Count(SaberVisual.IsReplacementRenderer);

        internal Dictionary<string, bool> BuildAssertions(int totalRendererCount)
        {
            MotionFrame[] front = frames.Where(frame => frame.View == Views[0]).ToArray();
            MotionFrame[] oblique = frames.Where(frame => frame.View == Views[1]).ToArray();
            bool complete = front.Length == SamplePhases.Length && oblique.Length == SamplePhases.Length
                && frames.Select(frame => frame.Image).SequenceEqual(ImageNames)
                && frames.Select(frame => frame.Frame).Distinct().Count() == ImageNames.Count
                && frames.All(frame => frame.Width > 0 && frame.Height > 0);
            IReadOnlyList<SaberExpectation.PartExpectation>? expected = expectedSaber?.Parts;
            int partCount = expected?.Count ?? 0;
            bool opened = expected != null;
            var assertions = new Dictionary<string, bool>
            {
                ["motionFrames"] = complete,
                ["motionTimingRecorded"] = complete && OrderedTiming(front) && OrderedTiming(oblique),
                ["motionViews"] = complete && Vector3.Distance(ToVector(front[0].CameraPositionWorld),
                    ToVector(oblique[0].CameraPositionWorld)) > 0.75f,
                ["motionPhasesMatched"] = complete && front.Zip(oblique, SamePhase).All(value => value),
                ["gameBladeTracking"] = complete && frames.All(frame => frame.Left.GameBladeTracksMovement
                    && frame.Right.GameBladeTracksMovement && frame.Left.GameBladeInViewport
                    && frame.Right.GameBladeInViewport),
                ["motionTrajectory"] = complete && Swept(front) && Swept(oblique),
                ["allFramesReplacementShown"] = complete && opened && frames.All(frame =>
                    AllPartsShown(frame.Left, partCount) && AllPartsShown(frame.Right, partCount)),
                ["replacementRendererCounts"] = complete && opened && totalRendererCount == 2 * partCount
                    && frames.All(frame => frame.Left.ReplacementRendererCount == partCount
                        && frame.Right.ReplacementRendererCount == partCount),
                ["allFramesPartPresence"] = complete && opened && frames.All(frame =>
                    HasExpectedParts(frame.Left, expected!) && HasExpectedParts(frame.Right, expected!)),
                ["allFramesPartGeometry"] = complete && opened && PartsMatchGeometry(expected!),
                ["allFramesPartPlacement"] = complete && opened && frames.All(frame =>
                    AllPartsPlaced(frame.Left) && AllPartsPlaced(frame.Right)),
                ["allFramesPartMaterial"] = complete && opened && PartsMatchMaterial(partCount),
                ["allFramesPartSurface"] = complete && opened && frames.All(frame =>
                    frame.Left.Parts.All(part => part.SurfaceMatches) && frame.Right.Parts.All(part => part.SurfaceMatches)),
                ["allFramesStripeContrast"] = complete && opened && frames.All(frame =>
                    StripesMatch(frame.Left) && StripesMatch(frame.Right)),
                ["handSpeedsDiffer"] = HandSpeedsDiffer(complete),
                ["requiredPartPixelsMeasured"] = RequiredPixelsMeasured(complete),
            };
            AddTrailAssertions(assertions, complete);
            return assertions;
        }

        private static bool AllPartsShown(SaberObservation side, int partCount) =>
            side.StandardRenderersHidden && side.Parts.Length == partCount
            && side.Parts.All(part => part.RendererShown);

        private static bool HasExpectedParts(SaberObservation side, IReadOnlyList<SaberExpectation.PartExpectation> expected) =>
            side.Parts.Length == expected.Count
            && side.Parts.Zip(expected, (observed, expectation) => observed.Name == expectation.Name
                && observed.Kind == (expectation.Kind == Interop.MeshKind.Blade ? "blade" : "grip")).All(matches => matches);

        private bool PartsMatchGeometry(IReadOnlyList<SaberExpectation.PartExpectation> expected)
        {
            PartObservation[] first = frames[0].Left.Parts;
            if (first.Length != expected.Count || !frames.All(frame => frame.Left.Parts.Length == expected.Count
                && frame.Right.Parts.Length == expected.Count))
                return false;

            var meshIds = new int?[expected.Count];
            for (int index = 0; index < expected.Count; index++)
            {
                if (!first[index].MeshInstanceId.HasValue)
                    return false;
                meshIds[index] = first[index].MeshInstanceId;
                if (!frames.All(frame => frame.Left.Parts[index].MeshInstanceId == meshIds[index]
                    && frame.Right.Parts[index].MeshInstanceId == meshIds[index]
                    && frame.Left.Parts[index].GeometryMatches && frame.Right.Parts[index].GeometryMatches))
                    return false;
            }
            return meshIds.Distinct().Count() == expected.Count;
        }

        private static bool AllPartsPlaced(SaberObservation side) => side.Parts.Length > 0 && side.Parts.All(part =>
            part.InViewport && part.OriginErrorMm.HasValue && part.OriginErrorMm <= PartObservation.OriginToleranceMm
            && part.DirectionErrorDegrees.HasValue
            && part.DirectionErrorDegrees <= PartObservation.DirectionToleranceDegrees
            && part.ScaleError.HasValue && part.ScaleError <= PartObservation.ScaleTolerance);

        private static bool StripesMatch(SaberObservation side) => side.Parts.All(part =>
            !part.NeedsStripes || (part.Stripes != null && (!part.Stripes.Applicable || part.Stripes.Matches)));

        private bool PartsMatchMaterial(int partCount)
        {
            PartObservation[] firstLeft = frames[0].Left.Parts;
            PartObservation[] firstRight = frames[0].Right.Parts;
            if (firstLeft.Length != partCount || firstRight.Length != partCount)
                return false;

            // Each part gets its own material and renderer on each hand, and they never change.
            int?[] materials = firstLeft.Concat(firstRight).Select(part => part.MaterialInstanceId).ToArray();
            if (materials.Any(id => !id.HasValue) || materials.Distinct().Count() != 2 * partCount
                || firstLeft.Concat(firstRight).Select(part => part.RendererInstanceId).Distinct().Count() != 2 * partCount)
                return false;

            for (int index = 0; index < partCount; index++)
            {
                foreach (MotionFrame frame in frames)
                {
                    PartObservation[] left = frame.Left.Parts;
                    PartObservation[] right = frame.Right.Parts;
                    if (left.Length != partCount || right.Length != partCount
                        || !left[index].MaterialMatches || !right[index].MaterialMatches
                        || left[index].MaterialInstanceId != firstLeft[index].MaterialInstanceId
                        || right[index].MaterialInstanceId != firstRight[index].MaterialInstanceId
                        || left[index].RendererInstanceId != firstLeft[index].RendererInstanceId
                        || right[index].RendererInstanceId != firstRight[index].RendererInstanceId)
                        return false;
                }
            }
            return true;
        }

        private bool HandSpeedsDiffer(bool complete)
        {
            if (expectedSaber == null)
                return false;
            if (expectedSaber.FrameProgram == null)
                return true;
            return complete && frames.Any(frame =>
                frame.Left.GameBladeSpeedMetresPerSecond is float leftSpeed
                && frame.Right.GameBladeSpeedMetresPerSecond is float rightSpeed
                && Math.Abs(leftSpeed - rightSpeed) > 0.1f);
        }

        private bool RequiredPixelsMeasured(bool complete)
        {
            if (expectedSaber == null)
                return false;
            IReadOnlyList<RequiredPartPixels> required = expectedSaber.RequiredPixels;
            if (required.Count == 0)
                return true;
            if (!complete)
                return false;

            return frames.All(frame => required.All(part =>
                PixelsMeasured(frame.Left.Parts, part) && PixelsMeasured(frame.Right.Parts, part)));
        }

        private bool PixelsMeasured(PartObservation[] parts, RequiredPartPixels required)
        {
            for (int index = 0; index < expectedSaber!.Parts.Count; index++)
            {
                SaberExpectation.PartExpectation part = expectedSaber.Parts[index];
                if (part.Kind != required.Kind || !string.Equals(part.Name, required.Name, StringComparison.Ordinal))
                    continue;
                return index < parts.Length && parts[index].Pixels?.SampleCount > 0;
            }
            return false;
        }

        private void AddTrailAssertions(Dictionary<string, bool> assertions, bool complete)
        {
            IReadOnlyList<TrailDefinition>? expectedTrails = expectedSaber?.Trails;
            if (expectedTrails == null)
            {
                assertions.Add("allFramesStockTrails", false);
                assertions.Add("allFramesCustomTrails", false);
                assertions.Add("customTrailMeasurements", false);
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
            assertions["allFramesStockTrails"] = stockFrames;

            bool customFrames = complete && frames.All(frame =>
                HasCustomTrails(frame.Left, expectedCustom, expectedTrails)
                && HasCustomTrails(frame.Right, expectedCustom, expectedTrails));
            assertions["allFramesCustomTrails"] = customFrames;
            bool orderMatches = customFrames && frames.All(frame => TrailOrderMatches(frame, expectedTrails));
            assertions["customTrailMeasurements"] = customFrames && orderMatches && frames.All(frame =>
                TrailMeasurementsMatch(frame.Left, frame.Left.GameBladeSpeedMetresPerSecond, expectedTrails)
                && TrailMeasurementsMatch(frame.Right, frame.Right.GameBladeSpeedMetresPerSecond, expectedTrails));
        }

        private static bool TrailOrderMatches(MotionFrame frame, IReadOnlyList<TrailDefinition> expected)
        {
            var camera = new Vector3(
                frame.CameraPositionWorld[0], frame.CameraPositionWorld[1], frame.CameraPositionWorld[2]);
            var entries = new List<(TrailObservation Trail, int Hand, int Definition, float Distance)>();
            for (int hand = 0; hand < 2; hand++)
            {
                SaberObservation blade = hand == 0 ? frame.Left : frame.Right;
                int definition = 0;
                foreach (TrailDefinition trail in expected)
                {
                    if (trail.Kind == Interop.TrailKind.Stock)
                        continue;
                    TrailObservation? observed = blade.Trails?.FirstOrDefault(candidate => candidate.Name == trail.Name);
                    if (observed == null)
                        return false;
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
                if (entries[order].Trail.SortingOrder != order)
                    return false;
            }
            return true;
        }

        private static bool HasCustomTrails(SaberObservation blade, int count, IReadOnlyList<TrailDefinition> expected)
        {
            if (blade.Trails == null || blade.Trails.Length != count)
                return false;
            return expected.Where(trail => trail.Kind != Interop.TrailKind.Stock).All(trail =>
                blade.Trails.Any(observed => observed.Name == trail.Name
                    && observed.Kind == trail.Kind.ToString().ToLowerInvariant()
                    && observed.RendererInstanceId != 0 && observed.MeshInstanceId != 0
                    && observed.RendererShown && observed.SampleCount >= 2 && observed.LengthMm > 20f));
        }

        private bool TrailMeasurementsMatch(
            SaberObservation blade,
            float? speed,
            IReadOnlyList<TrailDefinition> expected)
        {
            if (blade.Trails == null)
                return false;
            MaterialExpectation?[] materials = expectedSaber?.TrailMaterialsAt(speed)
                ?? Array.Empty<MaterialExpectation?>();
            FrameUpdate?[] frameUpdates = expectedSaber?.TrailUpdatesAt(speed)
                ?? Array.Empty<FrameUpdate?>();
            for (int index = 0; index < expected.Count; index++)
            {
                TrailDefinition trail = expected[index];
                if (trail.Kind == Interop.TrailKind.Stock)
                    continue;
                TrailObservation? observed = blade.Trails.FirstOrDefault(candidate => candidate.Name == trail.Name);
                if (observed == null)
                    return false;
                if (!BlendSetupMatches(trail, observed))
                    return false;
                float widthMm = trail.Kind == Interop.TrailKind.Line
                    ? trail.Width * 1000f
                    : (trail.Top - trail.Bottom) * 1000f;
                if (Math.Abs(observed.WidthMm - widthMm) > Math.Max(0.1f, widthMm * 0.01f))
                    return false;
                FrameUpdate? update = frameUpdates.ElementAtOrDefault(index);
                if (update is FrameUpdate current && current.ColorKind == 0)
                {
                    if (!TrailColorMatches(blade, materials.ElementAtOrDefault(index), observed.ColorRgba)
                        || !SolidCoverageMatches(trail, observed))
                        return false;
                }
                else if (update is FrameUpdate gradientUpdate)
                {
                    IReadOnlyList<TrailStop>? stops = SaberExpectation.TrailStops(gradientUpdate);
                    if (stops == null
                        || !GradientMaterialMatches(blade, trail, observed)
                        || !GradientTrailMatches(blade, trail, index, observed, stops))
                        return false;
                }
                else if (trail.Gradient != null)
                {
                    if (!GradientMaterialMatches(blade, trail, observed)
                        || !GradientTrailMatches(blade, trail, index, observed, null))
                        return false;
                }
                else if (!TrailColorMatches(blade, materials.ElementAtOrDefault(index), observed.ColorRgba)
                    || !SolidCoverageMatches(trail, observed))
                {
                    return false;
                }
            }
            return true;
        }

        private static bool BlendSetupMatches(TrailDefinition trail, TrailObservation observed)
        {
            bool alpha = trail.Blend == TrailBlend.Alpha;
            if (observed.Blend != (alpha ? "alpha" : "additive"))
                return false;
            if (alpha)
                return observed.ShaderName == "ScriptSaber/Trail" && observed.PassCount == 2;
            return (observed.ShaderName == "Hidden/Internal-Colored"
                || observed.ShaderName == "Sprites/Default") && observed.PassCount >= 1;
        }

        private static bool SolidCoverageMatches(
            TrailDefinition trail,
            TrailObservation observed)
        {
            if (trail.Blend != TrailBlend.Alpha)
                return true;
            bool line = trail.Kind == Interop.TrailKind.Line;
            int expectedVertices = line
                ? observed.SampleTimes.Length * 2
                : (observed.SampleTimes.Length - 1) * 4;
            if (observed.SampleTimes.Length < 2
                || observed.VertexColors.Length != expectedVertices
                || observed.VertexUvs.Length != expectedVertices)
                return false;
            float bloomAlpha = observed.ColorRgba.Length >= 4 ? observed.ColorRgba[3] : -1f;
            if (line)
            {
                for (int index = 0; index < observed.SampleTimes.Length; index++)
                {
                    float intensity = IntensityAt(trail, observed, index);
                    if (!VertexMatches(observed, index * 2, intensity, bloomAlpha)
                        || !VertexMatches(observed, index * 2 + 1, intensity, bloomAlpha))
                        return false;
                }
            }
            else
            {
                for (int index = 0; index + 1 < observed.SampleTimes.Length; index++)
                {
                    int slot = index * 4;
                    float first = IntensityAt(trail, observed, index);
                    float second = IntensityAt(trail, observed, index + 1);
                    if (!VertexMatches(observed, slot, first, bloomAlpha)
                        || !VertexMatches(observed, slot + 1, first, bloomAlpha)
                        || !VertexMatches(observed, slot + 2, second, bloomAlpha)
                        || !VertexMatches(observed, slot + 3, second, bloomAlpha))
                        return false;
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

        private static bool VertexMatches(
            TrailObservation observed,
            int slot,
            float intensity,
            float bloomAlpha)
        {
            return slot < observed.VertexColors.Length
                && slot < observed.VertexUvs.Length
                && Approximately(observed.VertexColors[slot][3], intensity)
                && Approximately(observed.VertexUvs[slot][0], bloomAlpha);
        }

        private static bool Approximately(float actual, float expected)
        {
            float tolerance = Math.Max(1f, Math.Abs(expected)) * 0.00001f;
            return Math.Abs(actual - expected) <= tolerance;
        }

        private static bool GradientMaterialMatches(
            SaberObservation blade,
            TrailDefinition trail,
            TrailObservation observed)
        {
            Color? playerColor = blade.PlayerColorRgba is float[] player && player.Length >= 3
                ? new Color(player[0], player[1], player[2]) : (Color?)null;
            float[]? expected = new MaterialExpectation(
                BladeColorSource.FixedSrgb, 255, 255, 255, trail.Material.Emission)
                .GetStoredMaterialColor(playerColor);
            if (expected == null)
                return false;
            expected[3] = 1f;
            return MaterialExpectation.Matches(observed.ColorRgba, expected);
        }

        private bool GradientTrailMatches(
            SaberObservation blade,
            TrailDefinition trail,
            int trailIndex,
            TrailObservation observed,
            IReadOnlyList<TrailStop>? stops)
        {
            bool line = trail.Kind == Interop.TrailKind.Line;
            int expectedVertices = line
                ? observed.SampleTimes.Length * 2
                : (observed.SampleTimes.Length - 1) * 4;
            if (expectedSaber == null || observed.SampleTimes.Length < 2
                || observed.VertexColors.Length != expectedVertices)
                return false;
            var ages = new float[observed.SampleTimes.Length];
            for (int index = 0; index < ages.Length; index++)
            {
                float newness = trail.Duration > 0f
                    ? Mathf.Clamp01((observed.SampleTimes[index] - (observed.Now - trail.Duration)) / trail.Duration)
                    : 1f;
                ages[index] = 1f - newness;
            }
            uint playerColorSrgb = PlayerColorSrgb(blade.PlayerColorRgba);
            NativeMethods.TrailColorSample[]? samples = expectedSaber.TrailSamplesAt(
                trailIndex, ages, playerColorSrgb, stops);
            if (samples == null)
                return false;
            bool alpha = trail.Blend == TrailBlend.Alpha;
            var expected = new float[samples.Length][];
            var expectedBloom = new float[samples.Length];
            for (int index = 0; index < samples.Length; index++)
            {
                float intensity = (1f - ages[index]) * trail.Opacity;
                Color color = new Color(
                    (samples[index].ColorSrgb >> 16 & 0xFF) / 255f,
                    (samples[index].ColorSrgb >> 8 & 0xFF) / 255f,
                    (samples[index].ColorSrgb & 0xFF) / 255f).linear;
                color.r *= intensity;
                color.g *= intensity;
                color.b *= intensity;
                expectedBloom[index] = samples[index].BloomAlpha;
                color.a = alpha ? intensity : samples[index].BloomAlpha * intensity;
                expected[index] = new[] { color.r, color.g, color.b, color.a };
            }
            if (line)
            {
                for (int index = 0; index < expected.Length; index++)
                {
                    if (!MaterialExpectation.Matches(observed.VertexColors[index * 2], expected[index])
                        || !MaterialExpectation.Matches(observed.VertexColors[index * 2 + 1], expected[index]))
                        return false;
                }
            }
            else
            {
                for (int index = 0; index + 1 < expected.Length; index++)
                {
                    int baseIndex = index * 4;
                    if (!MaterialExpectation.Matches(observed.VertexColors[baseIndex], expected[index])
                        || !MaterialExpectation.Matches(observed.VertexColors[baseIndex + 1], expected[index])
                        || !MaterialExpectation.Matches(observed.VertexColors[baseIndex + 2], expected[index + 1])
                        || !MaterialExpectation.Matches(observed.VertexColors[baseIndex + 3], expected[index + 1]))
                        return false;
                }
            }
            if (alpha)
            {
                if (observed.VertexUvs.Length != expectedVertices)
                    return false;
                for (int index = 0; index < expectedBloom.Length; index++)
                {
                    int count = line ? 2 : 4;
                    for (int vertex = 0; vertex < count; vertex++)
                    {
                        int slot = index * count + vertex;
                        if (slot >= observed.VertexUvs.Length
                            || !Approximately(observed.VertexUvs[slot][0], expectedBloom[index]))
                            return false;
                    }
                }
            }
            return true;
        }

        private static uint PlayerColorSrgb(float[]? rgba)
        {
            if (rgba == null || rgba.Length < 3)
                return 0;
            var color = new Color(rgba[0], rgba[1], rgba[2]);
            Color32 bytes = color;
            return ((uint)bytes.r << 16) | ((uint)bytes.g << 8) | bytes.b;
        }

        private static bool TrailColorMatches(
            SaberObservation side,
            MaterialExpectation? expectation,
            float[] actual)
        {
            Color? playerColor = side.PlayerColorRgba is float[] player && player.Length >= 3
                ? new Color(player[0], player[1], player[2]) : (Color?)null;
            float[]? expected = expectation?.GetStoredMaterialColor(playerColor);
            return MaterialExpectation.Matches(actual, expected);
        }

        public void Dispose()
        {
            if (activeCapture != this)
                return;

            activeCapture = null;
            effect.afterImageEffectEvent -= RecordPostprocess;
            Camera.onPreCull -= SetCaptureCamera;
            try
            {
                harmony.UnpatchSelf();
            }
            finally
            {
                Restore(camera != null ? camera.transform : null, originalCamera);
                left.Restore();
                right.Restore();
            }
        }

        private static void ApplyControllerPoses(SaberManager __instance)
        {
            var capture = activeCapture;
            if (capture?.sabers == __instance)
                capture.SetControllerPoses();
        }

        private static void RecordSaberUpdate(SaberManager __instance)
        {
            var capture = activeCapture;
            if (capture?.sabers == __instance && capture.posedFrame == Time.frameCount)
                capture.measuredFrame = Time.frameCount;
        }

        private static bool AllowControllerTracking(VRController __instance) =>
            activeCapture?.left.Controller != __instance && activeCapture?.right.Controller != __instance;

        private void SetControllerPoses()
        {
            if (viewIndex >= Views.Length || posedFrame == Time.frameCount)
                return;

            posedFrame = Time.frameCount;
            double seconds = Math.Max(0d, Time.realtimeSinceStartupAsDouble - viewStartsAt);
            elapsedMilliseconds = seconds * 1000d;
            unscaledFrameMilliseconds = Time.unscaledDeltaTime * 1000d;
            if (seconds > 0d && sampleIndex < SamplePhases.Length)
            {
                frameIntervals.Add(unscaledFrameMilliseconds);
                if (unscaledFrameMilliseconds >= HitchMilliseconds)
                {
                    hitchSinceCapture = true;
                    longestHitchMilliseconds = Math.Max(longestHitchMilliseconds, unscaledFrameMilliseconds);
                }
            }
            phase = Mathf.Clamp01((float)(seconds / SwingSeconds));
            sampleDue = sampleIndex < SamplePhases.Length && phase >= SamplePhases[sampleIndex];
            if (sampleDue)
                phase = SamplePhases[sampleIndex];
            left.Apply(SaberPose(-1f, phase));
            // Sample the same pose between camera views while giving each hand a different velocity.
            float rightPhase = expectedSaber?.FrameProgram != null ? phase + 0.2f * Mathf.Sin(Mathf.PI * phase) : phase;
            right.Apply(SaberPose(1f, rightPhase));
        }

        private void SetCaptureCamera(Camera renderingCamera)
        {
            if (renderingCamera != camera || viewIndex >= Views.Length)
                return;

            Vector3 position = CameraPositions[viewIndex];
            camera.transform.SetPositionAndRotation(position, Quaternion.LookRotation(CameraTarget - position));
            cameraFrame = Time.frameCount;
        }

        private void RecordPostprocess(RenderTexture destination) => postprocessedFrame = Time.frameCount;

        private SaberObservation Observe(ControlledSaber controlled, int frame) =>
            SaberObservation.Inspect(controlled.Saber, controlled.StockModel, camera, expectedSaber,
                measuredFrame == frame && controlled.SaberMatchesTarget(), controlled.Controller != null);

        private void DiscardViewFrames(List<Texture2D> screenshots)
        {
            string view = Views[viewIndex];
            for (int index = frames.Count - 1; index >= 0; index--)
            {
                if (frames[index].View != view)
                    continue;
                Object.Destroy(screenshots[index]);
                screenshots.RemoveAt(index);
                frames.RemoveAt(index);
            }
        }

        private void RecordTimingWarning(string view)
        {
            int slowFrames = frameIntervals.Count(milliseconds => milliseconds > SlowFrameMilliseconds);
            if (slowFrames > 0)
                warnings.Add(FormattableString.Invariant($"{view}: {slowFrames} of {frameIntervals.Count} trajectory frames exceeded {SlowFrameMilliseconds:F2} ms (30 FPS). The longest frame was {frameIntervals.Max():F2} ms."));
        }

        private static Pose SaberPose(float side, float phase)
        {
            float sweep = 2f * phase - 1f;
            var position = new Vector3(side * (0.47f + 0.15f * sweep),
                1.05f + 0.11f * Mathf.Cos(Mathf.PI * phase), 0.12f + 0.19f * phase);
            var direction = new Vector3(side * (0.18f + 0.78f * sweep),
                0.92f - 0.22f * Mathf.Abs(sweep), 0.32f + 0.28f * sweep);
            return new Pose(position, Quaternion.LookRotation(direction));
        }

        private static Pose LocalPose(Transform transform) => new Pose(transform.localPosition, transform.localRotation);

        private static void Restore(Transform? transform, Pose original)
        {
            if (transform != null)
                transform.SetLocalPositionAndRotation(original.position, original.rotation);
        }

        private static bool OrderedTiming(MotionFrame[] angle) =>
            angle.All(frame => frame.UnscaledFrameMilliseconds > 0 && !double.IsInfinity(frame.UnscaledFrameMilliseconds)
                && frame.ElapsedMilliseconds > 0 && !double.IsInfinity(frame.ElapsedMilliseconds))
            && angle.Zip(angle.Skip(1), (a, b) => a.Frame < b.Frame && a.ElapsedMilliseconds < b.ElapsedMilliseconds)
                .All(value => value);

        private static bool SamePhase(MotionFrame a, MotionFrame b) =>
            a.Sample == b.Sample && a.Phase == SamplePhases[a.Sample - 1] && a.Phase == b.Phase
            && MatchedEndpoints(a.Left, b.Left) && MatchedEndpoints(a.Right, b.Right);

        private static bool MatchedEndpoints(SaberObservation a, SaberObservation b) =>
            Distance(a.GameBladeBaseWorld, b.GameBladeBaseWorld) <= 0.001f
            && Distance(a.GameBladeTipWorld, b.GameBladeTipWorld) <= 0.001f;

        private static bool Swept(MotionFrame[] angle) => angle.Zip(angle.Skip(1), (a, b) =>
            Swept(a.Left, b.Left) && Swept(a.Right, b.Right)).All(value => value);

        private static bool Swept(SaberObservation a, SaberObservation b) =>
            a.GameBladeBaseWorld != null && b.GameBladeBaseWorld != null
            && a.GameBladeTipWorld != null && b.GameBladeTipWorld != null
            && Distance(a.GameBladeBaseWorld, b.GameBladeBaseWorld) > 0.015f
            && Distance(a.GameBladeTipWorld, b.GameBladeTipWorld) > 0.025f;

        private static Vector3 ToVector(float[] value) => new Vector3(value[0], value[1], value[2]);

        private static float Distance(float[]? a, float[]? b) =>
            a == null || b == null ? float.PositiveInfinity : Vector3.Distance(ToVector(a), ToVector(b));

        private static System.Reflection.MethodInfo UpdateMethod<T>() where T : MonoBehaviour =>
            AccessTools.DeclaredMethod(typeof(T), "Update", Type.EmptyTypes)
            ?? throw new MissingMethodException(typeof(T).Name, "Update");

        private void MeasureAndWriteFrame(MotionFrame frame, Texture2D screenshot)
        {
            frame.AttachStripes();
            Color32[] pixels = screenshot.GetPixels32();
            frame.Left.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);
            frame.Right.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);

            // The desktop presents the backbuffer RGB; its unused alpha would make the PNG transparent.
            var rgb = new byte[checked(pixels.Length * 3)];
            for (int index = 0; index < pixels.Length; index++)
            {
                rgb[index * 3] = pixels[index].r;
                rgb[index * 3 + 1] = pixels[index].g;
                rgb[index * 3 + 2] = pixels[index].b;
            }

            var opaque = new Texture2D(screenshot.width, screenshot.height, TextureFormat.RGB24, false);
            try
            {
                opaque.LoadRawTextureData(rgb);
                opaque.Apply(false, false);
                byte[] png = opaque.EncodeToPNG();
                if (png == null || png.Length == 0)
                    throw new InvalidOperationException("Unity did not encode the gameplay frame.");
                writeImage(frame.Image, png);
            }
            finally
            {
                Object.Destroy(opaque);
            }
        }

        private sealed class ControlledSaber
        {
            private readonly Pose original;
            private readonly SaberModelContainer? modelContainer;
            private Pose target;

            internal ControlledSaber(Saber saber, SaberModelContainer[] containers)
            {
                Saber = saber;
                Controller = saber.GetComponentInParent<VRController>(true);
                InputTransform = Controller != null ? Controller.transform : saber.transform;
                original = LocalPose(InputTransform);
                var sourceSaber = AccessTools.DeclaredField(typeof(SaberModelContainer), "_saber")
                    ?? throw new MissingFieldException(nameof(SaberModelContainer), "_saber");
                modelContainer = containers.SingleOrDefault(container => sourceSaber.GetValue(container) as Saber == saber);
            }

            internal Saber Saber { get; }
            internal VRController? Controller { get; }
            internal Transform InputTransform { get; }
            internal SaberModelController? StockModel => modelContainer != null
                ? modelContainer.GetComponentInChildren<SaberModelController>(true)
                : null;

            internal void Apply(Pose targetPose)
            {
                target = targetPose;
                Transform bladeRoot = Saber.transform;
                // Solve through the game's controller hierarchy, preserving its existing grip offset.
                var rotation = target.rotation * Quaternion.Inverse(bladeRoot.rotation);
                InputTransform.SetPositionAndRotation(target.position + rotation * (InputTransform.position - bladeRoot.position),
                    rotation * InputTransform.rotation);
            }

            internal bool SaberMatchesTarget() =>
                Vector3.Distance(Saber.transform.position, target.position) < 0.001f
                && Quaternion.Angle(Saber.transform.rotation, target.rotation) < 0.1f;

            internal void Restore() => MotionCapture.Restore(InputTransform, original);
        }
    }

    internal sealed class MotionFrame
    {
        internal MotionFrame(string image, string view, int sample, float phase, int frame,
            double unscaledFrameMilliseconds, double elapsedMilliseconds, double captureWorkMilliseconds,
            int width, int height, CameraSnapshot camera, SaberObservation left, SaberObservation right)
        {
            Image = image;
            View = view;
            Sample = sample;
            Phase = phase;
            Frame = frame;
            UnscaledFrameMilliseconds = unscaledFrameMilliseconds;
            ElapsedMilliseconds = elapsedMilliseconds;
            CaptureWorkMilliseconds = captureWorkMilliseconds;
            Width = width;
            Height = height;
            Camera = camera;
            Vector3 position = camera.Position;
            Quaternion rotation = camera.Rotation;
            CameraPositionWorld = new[] { position.x, position.y, position.z };
            CameraRotationWorld = new[] { rotation.x, rotation.y, rotation.z, rotation.w };
            Left = left;
            Right = right;
        }

        public string Image { get; }
        public string View { get; }
        public int Sample { get; }
        public float Phase { get; }
        public int Frame { get; }
        public double UnscaledFrameMilliseconds { get; }
        public double ElapsedMilliseconds { get; }
        public double CaptureWorkMilliseconds { get; }
        public int Width { get; }
        public int Height { get; }
        public float[] CameraPositionWorld { get; }
        public float[] CameraRotationWorld { get; }
        public SaberObservation Left { get; }
        public SaberObservation Right { get; }
        internal CameraSnapshot Camera { get; }

        internal void AttachStripes()
        {
            var occluders = new List<StripeProbe.Triangle>();
            int[] leftTriangles = Left.AppendTriangles(occluders);
            int[] rightTriangles = Right.AppendTriangles(occluders);
            Left.AttachStripes(Camera, Width, Height, occluders, leftTriangles);
            Right.AttachStripes(Camera, Width, Height, occluders, rightTriangles);
        }
    }
}
