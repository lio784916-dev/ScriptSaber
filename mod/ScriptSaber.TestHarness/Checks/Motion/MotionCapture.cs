using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Gameplay;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Surface;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Checks.Motion
{
    internal sealed class MotionCapture : IDisposable
    {
        internal sealed class PlayerColorOverride
        {
            internal PlayerColorOverride()
            {
                Scheme = GameplaySaberChecks.MakeColorScheme("HarnessColorOverride", Left, Right);
            }

            internal Color Left { get; } = new Color32(0xFF, 0x32, 0xB4, 0xFF);
            internal Color Right { get; } = new Color32(0x11, 0xFF, 0x24, 0xFF);
            internal ColorScheme Scheme { get; }
        }

        internal static IEnumerator RunCase(SoloGameplay solo, CaseContext context, string expectedInputSha256,
            SaberExpectation? expectedSaber, RequiredPartPixels[] requirePixels, bool measureSurface,
            PlayerColorOverride? playerOverride, string? menuProbeMode, object? menuMeasurements, object? modOff,
            Func<SaberObservation, SaberObservation, Dictionary<string, bool>, bool?>? compareMenuGameplay,
            SurfaceReflectionProbe? surfaceReflectionCheck, Action? observeFinalFrame)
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
                    && GameplaySaberChecks.ColorMatches(leftVisual.PlayerColor, playerOverride.Left)
                    && GameplaySaberChecks.ColorMatches(rightVisual.PlayerColor, playerOverride.Right)
                    && GameplaySaberChecks.RgbaMatches(reference.LeftSaber.PlayerColorRgba, playerOverride.Left)
                    && GameplaySaberChecks.RgbaMatches(reference.RightSaber.PlayerColorRgba, playerOverride.Right);
                foreach (object? step in GameplaySaberChecks.VerifyDynamicSaberColors(sabers,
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
            int replacementRendererCount = GameplaySaberChecks.CountReplacementRenderers();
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
            bool? enabledEvents = compareMenuGameplay?.Invoke(reference.LeftSaber, reference.RightSaber, assertions);

            string? appliedInputSha256 = assertions["allFramesPartPresence"]
                && assertions["replacementRendererCounts"] && sourceReads == 1 ? inputSha256 : null;
            var frames = capture.Frames;
            var warnings = capture.Warnings;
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
                modOff,
                modOnEventsApplied = enabledEvents,
                appliedInputSha256,
                sourceReads,
                expectedParts = expectedSaber?.Parts.Select((part, index) => part.ToJson(capture.rightSurfaces[index])).ToArray(),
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
                    && frames.All(frame => frame.LeftSaber.ReplacementRendererCount == 0
                        && frame.RightSaber.ReplacementRendererCount == 0
                        && frame.LeftSaber.StandardRenderersShown && frame.RightSaber.StandardRenderersShown),
                fpfc = true,
                camera = camera.name,
                frame = reference.Frame,
                width = reference.Width,
                height = reference.Height,
                left = reference.Left,
                right = reference.Right,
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
        private readonly SurfaceExpectation[] leftSurfaces;
        private readonly SurfaceExpectation[] rightSurfaces;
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
            leftSurfaces = expected?.LeftParts.Select(part => new SurfaceExpectation(part.Material)).ToArray()
                ?? Array.Empty<SurfaceExpectation>();
            rightSurfaces = expected?.Parts.Select(part => new SurfaceExpectation(part.Material)).ToArray()
                ?? Array.Empty<SurfaceExpectation>();
            if (measureSurface)
                surfaceProbe = new SurfacePixelProbe();
            requireTrailOverlap = expected != null && TrailOverlap.Applies(expected);
            originalCamera = TransformPose.Local(camera.transform);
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
            var screenshots = new List<Screenshot>(ImageNames.Count);
            try
            {
                activeCapture = this;
                PatchMotion(new HarmonyMethod(typeof(MotionCapture), nameof(RecordSaberUpdate)));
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
                            var screenshot = Screenshot.Capture();
                            if (!screenshot.HasImage)
                                throw new InvalidOperationException("Unity did not return the composed gameplay frame.");
                            screenshots.Add(screenshot);
                            var cameraSnapshot = new CameraSnapshot(camera);
                            var leftObservation = Observe(left, frame);
                            var rightObservation = Observe(right, frame);
                            stopwatch.Stop();
                            frames.Add(new MotionFrame(ImageNames[frames.Count], Views[viewIndex], sampleIndex + 1,
                                phase, frame, unscaledFrameMilliseconds, elapsedMilliseconds,
                                stopwatch.Elapsed.TotalMilliseconds, screenshot.Width, screenshot.Height,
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
                        screenshot.Dispose();
                }
            }

            if (frames.Count != ImageNames.Count)
                throw new TimeoutException($"The FPFC burst captured {frames.Count} of {ImageNames.Count} postprocessed frames. "
                    + $"Last Unity frames: pose={posedFrame}, saber={measuredFrame}, camera={cameraFrame}, "
                    + $"postprocess={postprocessedFrame}.");
        }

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
                ["gameBladeTracking"] = complete && frames.All(frame => frame.LeftSaber.GameBladeTracksMovement
                    && frame.RightSaber.GameBladeTracksMovement && frame.LeftSaber.GameBladeInViewport
                    && frame.RightSaber.GameBladeInViewport),
                ["motionTrajectory"] = complete && Swept(front) && Swept(oblique),
                ["allFramesReplacementShown"] = complete && opened && frames.All(frame =>
                    AllPartsShown(frame.LeftSaber, partCount) && AllPartsShown(frame.RightSaber, partCount)),
                ["replacementRendererCounts"] = complete && opened && totalRendererCount == 2 * partCount
                    && frames.All(frame => frame.LeftSaber.ReplacementRendererCount == partCount
                        && frame.RightSaber.ReplacementRendererCount == partCount),
                ["allFramesPartPresence"] = complete && opened && frames.All(frame =>
                    HasExpectedParts(frame.LeftSaber, expected!) && HasExpectedParts(frame.RightSaber, expected!)),
                ["allFramesPartGeometry"] = complete && opened && PartsMatchGeometry(expected!),
                ["allFramesPartPlacement"] = complete && opened && frames.All(frame =>
                    AllPartsPlaced(frame.LeftSaber) && AllPartsPlaced(frame.RightSaber)),
                ["allFramesPartMaterial"] = complete && opened && PartsMatchMaterial(partCount),
                ["allFramesPartSurface"] = complete && opened && frames.All(frame =>
                    frame.LeftCapture.Surfaces.All(part => part.SurfaceMatches) && frame.RightCapture.Surfaces.All(part => part.SurfaceMatches)),
                ["allFramesStripeContrast"] = complete && opened && frames.All(frame =>
                    frame.LeftCapture.Surfaces.All(part => part.StripesMatch) && frame.RightCapture.Surfaces.All(part => part.StripesMatch)),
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
            var trailCheck = new MotionTrailChecks(expectedSaber, requireTrailOverlap, ImageNames.Count,
                frames.Select(frame => new MotionTrailChecks.TrailFrame(frame.View, frame.Phase, frame.Camera.Position,
                    frame.LeftCapture.Trails, frame.RightCapture.Trails, frame.TrailOverlapPixels)).ToArray());
            trailCheck.AddAssertions(assertions, complete);
            CustomTrailFailure = trailCheck.CustomTrailFailure;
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
            PartObservation[] first = frames[0].LeftSaber.Parts;
            if (first.Length != expected.Count || !frames.All(frame => frame.LeftSaber.Parts.Length == expected.Count
                && frame.RightSaber.Parts.Length == expected.Count))
                return false;

            var meshIds = new int?[expected.Count];
            var rightMeshIds = new int?[expected.Count];
            for (int index = 0; index < expected.Count; index++)
            {
                if (!first[index].MeshInstanceId.HasValue || !frames[0].RightSaber.Parts[index].MeshInstanceId.HasValue)
                    return false;
                meshIds[index] = first[index].MeshInstanceId;
                rightMeshIds[index] = frames[0].RightSaber.Parts[index].MeshInstanceId;
                if (!frames.All(frame => frame.LeftSaber.Parts[index].MeshInstanceId == meshIds[index]
                    && frame.RightSaber.Parts[index].MeshInstanceId == rightMeshIds[index]
                    && frame.LeftSaber.Parts[index].GeometryMatches && frame.RightSaber.Parts[index].GeometryMatches))
                    return false;
            }
            return meshIds.Concat(rightMeshIds).Distinct().Count() == expected.Count * 2;
        }

        private static bool AllPartsPlaced(SaberObservation side) => side.Parts.Length > 0 && side.Parts.All(part =>
            part.InViewport && part.OriginErrorMm.HasValue && part.OriginErrorMm <= PartObservation.OriginToleranceMm
            && part.DirectionErrorDegrees.HasValue
            && part.DirectionErrorDegrees <= PartObservation.DirectionToleranceDegrees
            && part.ScaleError.HasValue && part.ScaleError <= PartObservation.ScaleTolerance);

        private bool PartsMatchMaterial(int partCount)
        {
            PartObservation[] firstLeft = frames[0].LeftSaber.Parts;
            PartObservation[] firstRight = frames[0].RightSaber.Parts;
            if (firstLeft.Length != partCount || firstRight.Length != partCount)
                return false;

            if (expectedSaber?.HasFrame == true && frames.Any(frame =>
                !(frame.LeftSaber.AppliedEventFrame is FrameContext left && frame.RightSaber.AppliedEventFrame is FrameContext right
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
                    PartObservation[] left = frame.LeftSaber.Parts;
                    PartObservation[] right = frame.RightSaber.Parts;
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
                frame.LeftSaber.GameBladeSpeedMetresPerSecond is float leftSpeed
                && frame.RightSaber.GameBladeSpeedMetresPerSecond is float rightSpeed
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
                PixelsMeasured(frame.LeftSaber.Parts, part) && PixelsMeasured(frame.RightSaber.Parts, part)));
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
                TransformPose.RestoreLocal(camera != null ? camera.transform : null, originalCamera);
                left.Restore();
                right.Restore();
            }
        }

        private void PatchMotion(HarmonyMethod recordUpdate)
        {
            harmony.Patch(UpdateMethod<SaberManager>(),
                prefix: new HarmonyMethod(typeof(MotionCapture), nameof(ApplyMotion)), postfix: recordUpdate);
            if (left.Controller != null || right.Controller != null)
                harmony.Patch(UpdateMethod<VRController>(),
                    prefix: new HarmonyMethod(typeof(MotionCapture), nameof(AllowMotionTracking)));
        }

        private static System.Reflection.MethodInfo UpdateMethod<T>() where T : MonoBehaviour =>
            AccessTools.DeclaredMethod(typeof(T), "Update", Type.EmptyTypes)
            ?? throw new MissingMethodException(typeof(T).Name, "Update");

        private static void ApplyMotion(SaberManager __instance)
        {
            var capture = activeCapture;
            if (capture != null && capture.sabers == __instance)
                capture.AdvanceSwing();
        }

        private static bool AllowMotionTracking(VRController __instance) =>
            activeCapture?.left.Controller != __instance && activeCapture?.right.Controller != __instance;

        private static void RecordSaberUpdate(SaberManager __instance)
        {
            var capture = activeCapture;
            if (capture?.sabers == __instance && capture.posedFrame == Time.frameCount)
                capture.measuredFrame = Time.frameCount;
        }

        private void AdvanceSwing()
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
            left.Apply(SaberSweepPose.At(-1f, phase));
            // Sample the same pose between camera views while giving each hand a different velocity.
            float rightPhase = expectedSaber?.HasFrame == true ? phase + 0.2f * Mathf.Sin(Mathf.PI * phase) : phase;
            right.Apply(SaberSweepPose.At(1f, rightPhase));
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

        private MotionSaberObservation Observe(ControlledSaber controlled, int frame)
        {
            var expectedSurfaces = controlled.Saber.saberType == SaberType.SaberA ? leftSurfaces : rightSurfaces;
            var surfaces = new List<PartSurfaceObservation>();
            var trails = SaberTrailObservation.Inspect(controlled.Saber, controlled.StockModel, camera, expectedSaber,
                measuredFrame == frame && Vector3.Distance(controlled.Saber.transform.position, controlled.Target.position) < 0.001f
                    && Quaternion.Angle(controlled.Saber.transform.rotation, controlled.Target.rotation) < 0.1f,
                controlled.Controller != null, StockTrailObservation.Inspect, (part, material) =>
                    surfaces.Add(new PartSurfaceObservation(part, material, expectedSurfaces.ElementAtOrDefault(surfaces.Count))));
            return new MotionSaberObservation(trails, surfaces.ToArray());
        }

        private void DiscardViewFrames(List<Screenshot> screenshots)
        {
            string view = Views[viewIndex];
            for (int index = frames.Count - 1; index >= 0; index--)
            {
                if (frames[index].View != view)
                    continue;
                screenshots[index].Dispose();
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

        private static bool OrderedTiming(MotionFrame[] angle) =>
            angle.All(frame => frame.UnscaledFrameMilliseconds > 0 && !double.IsInfinity(frame.UnscaledFrameMilliseconds)
                && frame.ElapsedMilliseconds > 0 && !double.IsInfinity(frame.ElapsedMilliseconds))
            && angle.Zip(angle.Skip(1), (a, b) => a.Frame < b.Frame && a.ElapsedMilliseconds < b.ElapsedMilliseconds)
                .All(value => value);

        private static bool SamePhase(MotionFrame a, MotionFrame b) =>
            a.Sample == b.Sample && a.Phase == SamplePhases[a.Sample - 1] && a.Phase == b.Phase
            && MatchedEndpoints(a.LeftSaber, b.LeftSaber) && MatchedEndpoints(a.RightSaber, b.RightSaber);

        private static bool MatchedEndpoints(SaberObservation a, SaberObservation b) =>
            Distance(a.GameBladeBaseWorld, b.GameBladeBaseWorld) <= 0.001f
            && Distance(a.GameBladeTipWorld, b.GameBladeTipWorld) <= 0.001f;

        private static bool Swept(MotionFrame[] angle) => angle.Zip(angle.Skip(1), (a, b) =>
            Swept(a.LeftSaber, b.LeftSaber) && Swept(a.RightSaber, b.RightSaber)).All(value => value);

        private static bool Swept(SaberObservation a, SaberObservation b) =>
            a.GameBladeBaseWorld != null && b.GameBladeBaseWorld != null
            && a.GameBladeTipWorld != null && b.GameBladeTipWorld != null
            && Distance(a.GameBladeBaseWorld, b.GameBladeBaseWorld) > 0.015f
            && Distance(a.GameBladeTipWorld, b.GameBladeTipWorld) > 0.025f;

        private static Vector3 ToVector(float[] value) => new Vector3(value[0], value[1], value[2]);

        private static float Distance(float[]? a, float[]? b) =>
            a == null || b == null ? float.PositiveInfinity : Vector3.Distance(ToVector(a), ToVector(b));

        private void MeasureAndWriteFrame(MotionFrame frame, Screenshot screenshot)
        {
            frame.AttachStripes();
            Color32[] pixels = screenshot.GetPixels32();
            if (expectedSaber != null && surfaceProbe?.Frame == frame.Frame)
            {
                frame.SurfacePixels = surfaceProbe.Measure(frame.Frame, frame.Camera, frame.Width, frame.Height,
                    frame.LeftCapture.Surfaces, frame.RightCapture.Surfaces, pixels, expectedSaber.RequiredPixels);
                frame.SurfaceWinding = SurfacePixelProbe.MeasureWinding();
            }
            if (requireTrailOverlap && expectedSaber != null)
                frame.TrailOverlapPixels = TrailOverlap.Measure(frame.Camera, frame.Width, frame.Height,
                    frame.LeftCapture.Trails, frame.RightCapture.Trails, expectedSaber, pixels);
            frame.LeftCapture.MeasureDisplayPixels(pixels, screenshot.Width, screenshot.Height);
            frame.RightCapture.MeasureDisplayPixels(pixels, screenshot.Width, screenshot.Height);

            writeImage(frame.Image, screenshot.EncodePng(pixels));
        }
    }
}
