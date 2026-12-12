using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness
{
    internal sealed class MotionCapture : IDisposable
    {
        internal sealed class PlayerColorOverride
        {
            internal PlayerColorOverride()
            {
                Scheme = SaberObservation.MakeColorScheme("HarnessColorOverride", Left, Right);
            }

            internal Color Left { get; } = new Color32(0xFF, 0x32, 0xB4, 0xFF);
            internal Color Right { get; } = new Color32(0x11, 0xFF, 0x24, 0xFF);
            internal ColorScheme Scheme { get; }
        }

        internal static IEnumerator RunCase(SoloGameplay solo, CaseContext context, string expectedInputSha256,
            SaberExpectation? expectedSaber, RequiredPartPixels[] requirePixels, bool measureSurface,
            PlayerColorOverride? playerOverride, string? menuProbeMode, SaberMenuProbe.Measurements? menuMeasurements,
            (object Observation, bool Passed)? disabled, SurfaceReflectionProbe? surfaceReflectionCheck, Action? observeFinalFrame)
        {
            var gameplay = solo.Scene;
            var loadedKey = solo.Setup.beatmapKey;
            Camera camera = solo.Camera;
            SaberManager sabers = solo.Sabers;
            IReadOnlyList<TrailDefinition>? expectedTrails = expectedSaber?.Trails;
            using var capture = new MotionCapture(sabers, camera, solo.Effect, context.WriteImage, expectedSaber, measureSurface);
            var captureSteps = capture.Run(context.Deadline, observeFinalFrame);
            try
            {
                while (captureSteps.MoveNext())
                    yield return captureSteps.Current;
            }
            finally
            {
                (captureSteps as IDisposable)?.Dispose();
            }
            surfaceReflectionCheck?.Capture("gameplay", SurfaceReflectionProbe.GameplayRenderers(sabers));

            var reference = capture.Reference;
            object? colorOverrideObserved = null;
            bool colorOverrideApplied = false;
            bool dynamicSaberColorTracked = false;
            if (playerOverride != null)
            {
                SaberVisual? leftVisual = SaberFeature.GetGameplayBlade(sabers.leftSaber);
                SaberVisual? rightVisual = SaberFeature.GetGameplayBlade(sabers.rightSaber);
                colorOverrideApplied = leftVisual != null && rightVisual != null
                    && SaberObservation.ColorMatches(leftVisual.PlayerColor, playerOverride.Left)
                    && SaberObservation.ColorMatches(rightVisual.PlayerColor, playerOverride.Right)
                    && SaberObservation.RgbaMatches(reference.Left.PlayerColorRgba, playerOverride.Left)
                    && SaberObservation.RgbaMatches(reference.Right.PlayerColorRgba, playerOverride.Right);
                foreach (object? step in SaberObservation.VerifyDynamicSaberColors(sabers,
                    (passed, details) =>
                    {
                        dynamicSaberColorTracked = passed;
                        colorOverrideObserved = details;
                    }))
                    yield return step;
            }
            var (sourceReads, inputSha256) = context.FinishSourceRead();
            var assertions = new Dictionary<string, bool>
            {
                ["inputMatchesRequest"] = sourceReads == 1 && inputSha256 == expectedInputSha256,
                ["expectedDefinitionOpened"] = expectedSaber != null,
            };
            int replacementRendererCount = MotionCapture.CountReplacementRenderers();
            foreach (var assertion in capture.BuildAssertions(replacementRendererCount))
                assertions.Add(assertion.Key, assertion.Value);
            if (surfaceReflectionCheck != null)
            {
                var stages = surfaceReflectionCheck.Stages;
                string[] expectedStages = menuProbeMode == "handheld"
                    ? new[] { "menu-model", "menu-handheld", "gameplay" } : new[] { "gameplay" };
                assertions["surfaceNotesReflectionBound"] = expectedStages.All(stage =>
                    stages.TryGetValue(stage, out var sample) && sample.NotesReflectionBound);
                assertions["surfaceReflectionPattern"] = QualitySettings.activeColorSpace == ColorSpace.Linear
                    && expectedStages.All(stage => stages.TryGetValue(stage, out var sample) && sample.PatternVisible);
            }
            if (playerOverride != null)
            {
                assertions["colorOverrideApplied"] = colorOverrideApplied;
                assertions["dynamicSaberColorTracked"] = dynamicSaberColorTracked;
            }
            bool? enabledEvents = menuMeasurements == null ? null
                : SaberMenuProbe.CompareGameplay(solo, reference, expectedSaber, disabled, assertions);

            string? appliedInputSha256 = assertions["allFramesPartPresence"]
                && assertions["replacementRendererCounts"] && sourceReads == 1 ? inputSha256 : null;
            var frames = capture.Frames;
            var warnings = capture.Warnings;
            SaberObservation left = reference.Left;
            SaberObservation right = reference.Right;
            var observed = new
            {
                scene = gameplay.name,
                gameplaySceneHandle = gameplay.handle,
                mode = solo.Setup.gameMode,
                levelId = loadedKey.levelId,
                song = solo.Setup.beatmapLevel.songName,
                characteristic = loadedKey.beatmapCharacteristic.serializedName,
                difficulty = loadedKey.difficulty.ToString(),
                environment = solo.Setup.targetEnvironmentInfo.serializedName,
                environmentScene = solo.Setup.targetEnvironmentInfo.sceneInfo.sceneName,
                processId = context.ProcessId,
                inputSha256,
                expectedInputSha256,
                menuCheck = menuMeasurements,
                colorOverride = colorOverrideObserved,
                modOff = disabled?.Observation,
                modOnEventsApplied = enabledEvents,
                appliedInputSha256,
                sourceReads,
                expectedParts = expectedSaber?.ExpectedPartsJson,
                requirePixels = requirePixels.Select(part => part.ToString()).ToArray(),
                expectedTrails = expectedTrails?.Select(trail => new
                {
                    name = trail.Name,
                    kind = trail.Kind.ToString().ToLowerInvariant(),
                    bottomMm = trail.Bottom * 1000f,
                    topMm = trail.Top * 1000f,
                    zMm = trail.Z * 1000f,
                    widthMm = trail.Width * 1000f,
                    durationMs = trail.Duration * 1000f,
                    opacity = trail.Opacity,
                    colorSource = trail.Material.ColorSource == BladeColorSource.PlayerColor
                        ? "context.playerColor" : "fixedSrgb",
                    colorRgb = trail.Material.ColorSource == BladeColorSource.PlayerColor
                        ? null : new[] { (int)trail.Material.Red, (int)trail.Material.Green, (int)trail.Material.Blue },
                    emission = trail.Material.Emission,
                }),
                stockTrailExpected = expectedTrails?.Any(trail => trail.Kind == TrailKind.Stock),
                activeColorSpace = QualitySettings.activeColorSpace.ToString(),
                replacementRendererCount,
                standardFallbackShown = replacementRendererCount == 0
                    && frames.All(frame => frame.Left.ReplacementRendererCount == 0
                        && frame.Right.ReplacementRendererCount == 0
                        && frame.Left.StandardRenderersShown && frame.Right.StandardRenderersShown),
                fpfc = true,
                camera = camera.name,
                frame = reference.Frame,
                width = reference.Width,
                height = reference.Height,
                left,
                right,
            };

            context.Complete(new MotionCaseResult(assertions, reference.Image, observed, frames, warnings, capture.CustomTrailFailure));
        }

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
        private readonly bool requireTrailOverlap;
        private readonly SurfacePixelProbe? surfaceProbe;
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
            Action<string, byte[]> writeImage, SaberExpectation? expected, bool measureSurface)
        {
            this.sabers = sabers;
            this.camera = camera;
            this.effect = effect;
            this.writeImage = writeImage;
            expectedSaber = expected;
            if (measureSurface)
                surfaceProbe = new SurfacePixelProbe();
            requireTrailOverlap = expected != null && TrailOverlap.Applies(expected);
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

        internal IEnumerator<object?> Run(float deadline, Action? observeFinalFrame = null)
        {
            if (activeCapture != null)
                throw new InvalidOperationException("Another motion capture is already active.");

            using var hemisphere = surfaceProbe != null ? new SurfaceReflectionProbe.Hemisphere(sabers) : null;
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
                if (surfaceProbe != null)
                {
                    var renderImage = AccessTools.DeclaredMethod(typeof(MainEffectController), "ImageEffectControllerCallback",
                        new[] { typeof(RenderTexture), typeof(RenderTexture) })
                        ?? throw new MissingMethodException(nameof(MainEffectController), "ImageEffectControllerCallback");
                    harmony.Patch(renderImage, prefix: new HarmonyMethod(typeof(MotionCapture), nameof(CaptureSurfaceInput)));
                }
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
                if (frames.Count == ImageNames.Count)
                    observeFinalFrame?.Invoke();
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
                    surfaceProbe?.Dispose();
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
            if (surfaceProbe != null)
            {
                MotionFrame last = frames[frames.Count - 1];
                assertions["surfacePixelsMeasured"] = complete && QualitySettings.activeColorSpace == ColorSpace.Linear
                    && last.SurfacePixels?.Length == 2 * expectedSaber?.RequiredPixels.Count;
                assertions["surfaceBackFaceCulled"] = last.SurfaceWinding is float[] winding
                    && winding[0] > 0.01f && winding[1] == 0f;
            }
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
            var rightMeshIds = new int?[expected.Count];
            for (int index = 0; index < expected.Count; index++)
            {
                if (!first[index].MeshInstanceId.HasValue || !frames[0].Right.Parts[index].MeshInstanceId.HasValue)
                    return false;
                meshIds[index] = first[index].MeshInstanceId;
                rightMeshIds[index] = frames[0].Right.Parts[index].MeshInstanceId;
                if (!frames.All(frame => frame.Left.Parts[index].MeshInstanceId == meshIds[index]
                    && frame.Right.Parts[index].MeshInstanceId == rightMeshIds[index]
                    && frame.Left.Parts[index].GeometryMatches && frame.Right.Parts[index].GeometryMatches))
                    return false;
            }
            return meshIds.Concat(rightMeshIds).Distinct().Count() == expected.Count * 2;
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

            if (expectedSaber?.HasFrame == true && frames.Any(frame =>
                !(frame.Left.AppliedEventFrame is FrameContext left && frame.Right.AppliedEventFrame is FrameContext right
                    && left.Combo == right.Combo && left.FullCombo.Count == right.FullCombo.Count
                    && left.FullCombo.Elapsed == right.FullCombo.Elapsed)))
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
            if (!expectedSaber.HasFrame)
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

        internal object? CustomTrailFailure { get; private set; }

        private bool FailTrail(string condition, object? expected, object? actual,
            MotionFrame? frame = null, string? hand = null, string? trail = null)
        {
            CustomTrailFailure ??= new { view = frame?.View, phase = frame?.Phase, hand, trail, condition, expected, actual };
            return false;
        }

        private void AddTrailAssertions(Dictionary<string, bool> assertions, bool complete)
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
                stockFrames &= frames.All(frame => frame.Left.StockTrailAdjustment?.Matches(stock) == true
                    && frame.Right.StockTrailAdjustment?.Matches(stock) == true);
            else
                stockFrames &= frames.All(frame => frame.Left.StockTrailAdjustment == null
                    && frame.Right.StockTrailAdjustment == null);
            assertions["allFramesStockTrails"] = stockFrames;

            bool customFrames = (complete || FailTrail("completeFrames", ImageNames.Count, frames.Count))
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
            foreach (MotionFrame frame in frames)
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

        private bool TrailOrderMatches(MotionFrame frame, IReadOnlyList<TrailDefinition> expected)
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

        private bool HasCustomTrails(MotionFrame frame, string hand, SaberObservation blade, int count,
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

        private bool TrailMeasurementsMatch(MotionFrame frame, string hand, SaberObservation blade,
            IReadOnlyList<TrailDefinition> expected)
        {
            if (blade.Trails == null)
                return FailTrail("trailObservations", "available", null, frame, hand);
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
                TrailObservation? observed = blade.Trails.FirstOrDefault(candidate => candidate.Name == trail.Name);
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
                if (!PartObservation.Finite(observed.HeadAlignmentErrorMm)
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
            float rightPhase = expectedSaber?.HasFrame == true ? phase + 0.2f * Mathf.Sin(Mathf.PI * phase) : phase;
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

        private static void CaptureSurfaceInput(MainEffectController __instance, RenderTexture __0)
        {
            var capture = activeCapture;
            if (capture?.effect == __instance && capture.surfaceProbe != null
                && capture.sampleDue && capture.viewIndex == Views.Length - 1
                && capture.sampleIndex == SamplePhases.Length - 1 && capture.cameraFrame == Time.frameCount)
                capture.surfaceProbe.Capture(__0);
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

        internal static Pose SaberPose(float side, float phase)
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
            if (expectedSaber != null && surfaceProbe?.Frame == frame.Frame)
            {
                frame.SurfacePixels = surfaceProbe.Measure(frame, pixels, expectedSaber.RequiredPixels);
                frame.SurfaceWinding = SurfacePixelProbe.MeasureWinding();
            }
            if (requireTrailOverlap && expectedSaber != null)
                frame.TrailOverlapPixels = TrailOverlap.Measure(frame, expectedSaber, pixels);
            frame.Left.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);
            frame.Right.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);

            writeImage(frame.Image, EncodeDisplayPng(screenshot, pixels));
        }

        internal static byte[] EncodeDisplayPng(Texture2D screenshot, Color32[] pixels) =>
            EncodeDisplayPng(pixels, screenshot.width, screenshot.height);

        internal static byte[] EncodeDisplayPng(Color32[] pixels, int width, int height)
        {
            // The desktop presents the backbuffer RGB; its unused alpha would make the PNG transparent.
            var rgb = new byte[checked(pixels.Length * 3)];
            for (int index = 0; index < pixels.Length; index++)
            {
                rgb[index * 3] = pixels[index].r;
                rgb[index * 3 + 1] = pixels[index].g;
                rgb[index * 3 + 2] = pixels[index].b;
            }

            var opaque = new Texture2D(width, height, TextureFormat.RGB24, false);
            try
            {
                opaque.LoadRawTextureData(rgb);
                opaque.Apply(false, false);
                byte[] png = opaque.EncodeToPNG();
                if (png == null || png.Length == 0)
                    throw new InvalidOperationException("Unity did not encode the gameplay frame.");
                return png;
            }
            finally
            {
                Object.Destroy(opaque);
            }
        }

        internal sealed class ControlledSaber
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
        public object[]? SurfacePixels { get; internal set; }
        public float[]? SurfaceWinding { get; internal set; }
        public TrailOverlap[] TrailOverlapPixels { get; internal set; } = Array.Empty<TrailOverlap>();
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
