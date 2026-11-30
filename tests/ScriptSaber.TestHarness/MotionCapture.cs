using System;
using System.Collections.Generic;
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
        private readonly Vector3 expectedBoundsMm;
        private readonly BladeMaterialExpectation expectedMaterial;
        private readonly BladeProfileExpectation? expectedProfile;
        private readonly HandleExpectation? expectedHandle;
        private readonly EtchedSaberExpectation? expectedEtched;
        private readonly IReadOnlyList<TrailDefinition>? expectedTrails;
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
        private float phase;
        private bool sampleDue;

        internal MotionCapture(SaberManager sabers, Camera camera, MainEffectController effect,
            Action<string, byte[]> writeImage, Vector3 expectedBoundsMm, BladeMaterialExpectation expectedMaterial,
            BladeProfileExpectation? expectedProfile, HandleExpectation? expectedHandle, EtchedSaberExpectation? expectedEtched,
            IReadOnlyList<TrailDefinition>? expectedTrails)
        {
            this.sabers = sabers;
            this.camera = camera;
            this.effect = effect;
            this.writeImage = writeImage;
            this.expectedBoundsMm = expectedBoundsMm;
            this.expectedMaterial = expectedMaterial;
            this.expectedProfile = expectedProfile;
            this.expectedHandle = expectedHandle;
            this.expectedEtched = expectedEtched;
            this.expectedTrails = expectedTrails;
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
                    viewStartsAt = double.PositiveInfinity;
                    sampleIndex = 0;
                    frameIntervals.Clear();
                    double settledAt = Time.realtimeSinceStartupAsDouble + SettleSeconds;
                    while (Time.realtimeSinceStartupAsDouble < settledAt && Time.realtimeSinceStartup < deadline)
                        yield return null;

                    viewStartsAt = Time.realtimeSinceStartupAsDouble;
                    while (sampleIndex < SamplePhases.Length && Time.realtimeSinceStartup < deadline)
                    {
                        yield return new WaitForEndOfFrame();
                        int frame = Time.frameCount;
                        if (!sampleDue || posedFrame != frame || cameraFrame != frame || postprocessedFrame != frame)
                            continue;

                        var screenshot = ScreenCapture.CaptureScreenshotAsTexture()
                            ?? throw new InvalidOperationException("Unity did not return the composed gameplay frame.");
                        screenshots.Add(screenshot);
                        var leftObservation = Observe(left, frame);
                        var rightObservation = Observe(right, frame);
                        frames.Add(new MotionFrame(ImageNames[frames.Count], Views[viewIndex], sampleIndex + 1,
                            phase, frame, unscaledFrameMilliseconds, elapsedMilliseconds, screenshot.width,
                            screenshot.height, camera.transform, leftObservation, rightObservation));
                        sampleIndex++;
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

        internal static (int Blade, int Handle, int Total) CountReplacementRenderers()
        {
            MeshRenderer[] renderers = Object.FindObjectsOfType<MeshRenderer>(true)
                .Where(SaberVisual.IsReplacementRenderer).ToArray();
            return (renderers.Count(renderer => renderer.name == SaberVisual.BladeObjectName),
                renderers.Count(renderer => renderer.name == SaberVisual.HandleObjectName), renderers.Length);
        }

        internal Dictionary<string, bool> BuildAssertions(int bladeRendererCount, int handleRendererCount, int totalRendererCount)
        {
            MotionFrame[] front = frames.Where(frame => frame.View == Views[0]).ToArray();
            MotionFrame[] oblique = frames.Where(frame => frame.View == Views[1]).ToArray();
            bool complete = front.Length == SamplePhases.Length && oblique.Length == SamplePhases.Length
                && frames.Select(frame => frame.Image).SequenceEqual(ImageNames)
                && frames.Select(frame => frame.Frame).Distinct().Count() == ImageNames.Count
                && frames.All(frame => frame.Width > 0 && frame.Height > 0);
            int? mesh = frames.FirstOrDefault()?.Left.MeshInstanceId;
            int? handleMesh = frames.FirstOrDefault()?.Left.Handle?.MeshInstanceId;
            bool withHandle = expectedHandle != null;
            int expectedHandleCountPerSaber = withHandle ? 1 : 0;
            int expectedRendererCountPerSaber = expectedEtched?.Parts.Length ?? (1 + expectedHandleCountPerSaber);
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
                ["allFramesReplacementShown"] = complete && frames.All(frame => frame.Left.RendererShown
                    && frame.Right.RendererShown && frame.Left.StandardRenderersHidden && frame.Right.StandardRenderersHidden),
                ["allFramesMesh"] = complete && mesh.HasValue && frames.All(frame => frame.Left.MeshMatches(mesh.Value)
                    && frame.Right.MeshMatches(mesh.Value)),
                ["allFramesInViewport"] = complete && frames.All(frame => frame.Left.InViewport && frame.Right.InViewport),
                ["allFramesRenderedBladeTracksGame"] = complete && frames.All(frame => frame.Left.RenderedBladeTracksGame
                    && frame.Right.RenderedBladeTracksGame),
                ["allFramesLeftMaterial"] = complete && frames.All(frame => frame.Left.MaterialMatches),
                ["allFramesRightMaterial"] = complete && frames.All(frame => frame.Right.MaterialMatches),
                ["requiredBladePixelsMeasured"] = !expectedMaterial.RequirePixels || (complete && frames.All(frame =>
                    frame.Left.BladePixels != null && frame.Right.BladePixels != null)),
                ["bladeRendererCounts"] = complete && bladeRendererCount == 2 && frames.All(frame =>
                    frame.Left.BladeRendererCount == 1 && frame.Right.BladeRendererCount == 1
                    && frame.Left.RendererInstanceId != frame.Right.RendererInstanceId),
                ["replacementRendererCounts"] = complete && totalRendererCount == 2 * expectedRendererCountPerSaber
                    && frames.All(frame => frame.Left.ReplacementRendererCount == expectedRendererCountPerSaber
                        && frame.Right.ReplacementRendererCount == expectedRendererCountPerSaber),
                ["allFramesHandlePresence"] = complete && handleRendererCount == 2 * expectedHandleCountPerSaber
                    && frames.All(frame => HandlePresence(frame.Left, expectedHandleCountPerSaber)
                        && HandlePresence(frame.Right, expectedHandleCountPerSaber)),
                ["allFramesHandleMesh"] = !withHandle || (complete && handleMesh.HasValue && handleMesh != mesh
                    && frames.All(frame => frame.Left.Handle?.MeshMatches(handleMesh.Value) == true
                        && frame.Right.Handle?.MeshMatches(handleMesh.Value) == true)),
                ["allFramesHandleInViewport"] = !withHandle || (complete && frames.All(frame =>
                    frame.Left.Handle?.InViewport == true && frame.Right.Handle?.InViewport == true)),
                ["allFramesRenderedHandleTracksGame"] = !withHandle || (complete && frames.All(frame =>
                    frame.Left.Handle?.RenderedTracksGame == true && frame.Right.Handle?.RenderedTracksGame == true)),
                ["allFramesLeftHandleMaterial"] = !withHandle || (complete && frames.All(frame => HandleMaterialMatches(frame.Left))),
                ["allFramesRightHandleMaterial"] = !withHandle || (complete && frames.All(frame => HandleMaterialMatches(frame.Right))),
                ["requiredHandlePixelsMeasured"] = expectedHandle?.Material.RequirePixels != true || (complete && frames.All(frame =>
                    frame.Left.Handle?.Pixels != null && frame.Right.Handle?.Pixels != null)),
            };
            if (expectedProfile != null)
                assertions.Add("bladeProfile", complete && frames.All(frame =>
                    frame.Left.ExpectedProfile == true && frame.Right.ExpectedProfile == true));
            if (expectedEtched != null)
                AddNamedMeshAssertions(assertions, complete, expectedEtched);
            AddTrailAssertions(assertions, complete);
            return assertions;
        }

        private void AddTrailAssertions(Dictionary<string, bool> assertions, bool complete)
        {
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
            assertions["customTrailMeasurements"] = customFrames && frames.All(frame =>
                TrailMeasurementsMatch(frame.Left, expectedTrails)
                && TrailMeasurementsMatch(frame.Right, expectedTrails));
        }

        private static bool HasCustomTrails(BladeObservation blade, int count, IReadOnlyList<TrailDefinition> expected)
        {
            if (blade.Trails == null || blade.Trails.Length != count)
                return false;
            return expected.Where(trail => trail.Kind != Interop.TrailKind.Stock).All(trail =>
                blade.Trails.Any(observed => observed.Name == trail.Name
                    && observed.Kind == trail.Kind.ToString().ToLowerInvariant()
                    && observed.RendererInstanceId != 0 && observed.MeshInstanceId != 0
                    && observed.RendererShown && observed.SampleCount >= 2 && observed.LengthMm > 20f));
        }

        private static bool TrailMeasurementsMatch(BladeObservation blade, IReadOnlyList<TrailDefinition> expected)
        {
            if (blade.Trails == null)
                return false;
            foreach (var trail in expected.Where(trail => trail.Kind != Interop.TrailKind.Stock))
            {
                TrailObservation? observed = blade.Trails.FirstOrDefault(candidate => candidate.Name == trail.Name);
                if (observed == null)
                    return false;
                float widthMm = trail.Kind == Interop.TrailKind.Line
                    ? trail.Width * 1000f
                    : (trail.Top - trail.Bottom) * 1000f;
                if (Math.Abs(observed.WidthMm - widthMm) > Math.Max(0.1f, widthMm * 0.01f))
                    return false;
                if (!TrailColorMatches(blade, trail, observed.ColorRgba))
                    return false;
            }
            return true;
        }

        private static bool TrailColorMatches(BladeObservation blade, TrailDefinition trail, float[] actual)
        {
            bool usePlayerColor = trail.Material.ColorSource == Interop.BladeColorSource.PlayerColor;
            Color baseColor;
            if (usePlayerColor)
            {
                if (!(blade.PlayerColorRgba is float[] player) || player.Length < 3)
                    return false;
                baseColor = new Color(player[0], player[1], player[2]);
            }
            else
            {
                baseColor = new Color32(trail.Material.Red, trail.Material.Green, trail.Material.Blue, 255);
            }
            Color expected = SaberVisual.ApplyEmission(baseColor, trail.Material.Emission, usePlayerColor);
            float[] channels = { expected.r, expected.g, expected.b, expected.a };
            for (int index = 0; index < channels.Length; index++)
            {
                if (float.IsNaN(actual[index]) || float.IsInfinity(actual[index]))
                    return false;
                float tolerance = Math.Max(1f, Math.Abs(channels[index])) * 0.00001f;
                if (Math.Abs(actual[index] - channels[index]) > tolerance)
                    return false;
            }
            return true;
        }

        private void AddNamedMeshAssertions(Dictionary<string, bool> assertions, bool complete, EtchedSaberExpectation expected)
        {
            int partCount = expected.Parts.Length;
            bool correctPresence = complete && frames.All(frame => HasExpectedNamedMeshes(frame.Left, expected)
                    && HasExpectedNamedMeshes(frame.Right, expected));
            assertions.Add("allFramesNamedMeshPresence", correctPresence);

            NamedMeshObservation[] firstLeft = frames.FirstOrDefault()?.Left.NamedMeshes ?? Array.Empty<NamedMeshObservation>();
            NamedMeshObservation[] firstRight = frames.FirstOrDefault()?.Right.NamedMeshes ?? Array.Empty<NamedMeshObservation>();
            assertions.Add("allFramesNamedMeshGeometry", correctPresence
                && firstLeft.Select(part => part.MeshInstanceId).Distinct().Count() == partCount
                && Enumerable.Range(0, partCount).All(index => firstLeft[index].MeshInstanceId is int meshId
                    && frames.All(frame => frame.Left.NamedMeshes![index].MeshMatches(meshId)
                        && frame.Right.NamedMeshes![index].MeshMatches(meshId))));

            assertions.Add("allFramesNamedMeshPlacement", correctPresence && frames.All(frame =>
                frame.Left.NamedMeshes!.Concat(frame.Right.NamedMeshes!).All(part =>
                    part.RendererShown && part.InViewport && part.TracksSaber)));
            assertions.Add("allFramesNamedMeshMaterial", correctPresence
                && firstLeft.Concat(firstRight).Select(part => part.MaterialInstanceId).Distinct().Count() == 2 * partCount
                && firstLeft.Concat(firstRight).Select(part => part.RendererInstanceId).Distinct().Count() == 2 * partCount
                && frames.All(frame => SameNamedRenderers(firstLeft, frame.Left.NamedMeshes!)
                    && SameNamedRenderers(firstRight, frame.Right.NamedMeshes!)));

            if (expected.Motion)
            {
                assertions.Add("allFramesMotionRibPixels", correctPresence && frames.All(frame =>
                    frame.Left.NamedMeshes![1].Pixels?.SampleCount > 0 && frame.Right.NamedMeshes![1].Pixels?.SampleCount > 0));
                assertions.Add("motionRibVariesWithSpeed", correctPresence
                    && HasVaryingColors(frames.Select(frame => frame.Left), 1)
                    && HasVaryingColors(frames.Select(frame => frame.Right), 1));
                assertions.Add("motionRibDiffersBetweenHands", correctPresence && HasDifferentHandColors(1));
            }
            if (expected.Full)
            {
                assertions.Add("motionBodyVariesWithSpeed", correctPresence
                    && HasVaryingColors(frames.Select(frame => frame.Left), 0)
                    && HasVaryingColors(frames.Select(frame => frame.Right), 0));
                assertions.Add("motionBodyDiffersBetweenHands", correctPresence && HasDifferentHandColors(0));
                assertions.Add("allFramesEtchedSurfaceUniforms", correctPresence && frames.All(frame =>
                    frame.Left.NamedMeshes!.Concat(frame.Right.NamedMeshes!).All(part => part.Surface?.Matches == true)));
                assertions.Add("allFramesGripStripeContrast", correctPresence && frames.All(frame =>
                    frame.Left.NamedMeshes![2].GripStripes?.Matches == true
                    && frame.Right.NamedMeshes![2].GripStripes?.Matches == true));
            }
        }

        private static bool HasVaryingColors(IEnumerable<BladeObservation> blades, int partIndex) =>
            blades.Select(blade => blade.NamedMeshes![partIndex].ExpectedColor)
                .OfType<string>().Distinct(StringComparer.Ordinal).Skip(1).Any();

        private bool HasDifferentHandColors(int partIndex) => frames.Any(frame =>
            frame.Left.GameBladeSpeedMetresPerSecond is float leftSpeed
            && frame.Right.GameBladeSpeedMetresPerSecond is float rightSpeed
            && Math.Abs(leftSpeed - rightSpeed) > 0.1f
            && frame.Left.NamedMeshes![partIndex].ExpectedColor != frame.Right.NamedMeshes![partIndex].ExpectedColor);

        private static bool HasExpectedNamedMeshes(BladeObservation blade, EtchedSaberExpectation expected) =>
            blade.NamedMeshes is NamedMeshObservation[] parts && parts.Length == expected.Parts.Length
            && parts.Zip(expected.Parts, (part, expectation) => part.Name == expectation.Name
                && part.Kind == (expectation.Kind == Interop.MeshKind.Blade ? "blade" : "grip")).All(matches => matches);

        private static bool SameNamedRenderers(NamedMeshObservation[] first, NamedMeshObservation[] current) =>
            first.Zip(current, (original, part) => part.MaterialMatches && part.MaterialInstanceId.HasValue
                && part.MaterialInstanceId == original.MaterialInstanceId
                && part.RendererInstanceId == original.RendererInstanceId).All(matches => matches);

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
                frameIntervals.Add(unscaledFrameMilliseconds);
            phase = Mathf.Clamp01((float)(seconds / SwingSeconds));
            sampleDue = sampleIndex < SamplePhases.Length && phase >= SamplePhases[sampleIndex];
            if (sampleDue)
                phase = SamplePhases[sampleIndex];
            left.Apply(SaberPose(-1f, phase));
            // Sample the same pose between camera views while giving each hand a different velocity.
            float rightPhase = expectedEtched?.Motion == true ? phase + 0.2f * Mathf.Sin(Mathf.PI * phase) : phase;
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

        private BladeObservation Observe(ControlledSaber controlled, int frame) =>
            BladeObservation.Inspect(controlled.Saber, controlled.StockModel, camera, expectedBoundsMm, expectedMaterial,
                expectedProfile, expectedHandle, expectedEtched, measuredFrame == frame && controlled.SaberMatchesTarget(),
                controlled.Controller != null);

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

        private static bool MatchedEndpoints(BladeObservation a, BladeObservation b) =>
            Distance(a.GameBladeBaseWorld, b.GameBladeBaseWorld) <= 0.001f
            && Distance(a.GameBladeTipWorld, b.GameBladeTipWorld) <= 0.001f;

        private static bool Swept(MotionFrame[] angle) => angle.Zip(angle.Skip(1), (a, b) =>
            Swept(a.Left, b.Left) && Swept(a.Right, b.Right)).All(value => value);

        private static bool Swept(BladeObservation a, BladeObservation b) =>
            a.GameBladeBaseWorld != null && b.GameBladeBaseWorld != null
            && a.GameBladeTipWorld != null && b.GameBladeTipWorld != null
            && Distance(a.GameBladeBaseWorld, b.GameBladeBaseWorld) > 0.015f
            && Distance(a.GameBladeTipWorld, b.GameBladeTipWorld) > 0.025f;

        private static bool HandlePresence(BladeObservation blade, int expectedCount) => blade.HandleRendererCount == expectedCount
            && (blade.Handle != null) == (expectedCount > 0);

        private static bool HandleMaterialMatches(BladeObservation blade) => blade.Handle?.MaterialMatches == true
            && blade.Handle.MaterialInstanceId != blade.MaterialInstanceId;

        private static Vector3 ToVector(float[] value) => new Vector3(value[0], value[1], value[2]);

        private static float Distance(float[]? a, float[]? b) =>
            a == null || b == null ? float.PositiveInfinity : Vector3.Distance(ToVector(a), ToVector(b));

        private static System.Reflection.MethodInfo UpdateMethod<T>() where T : MonoBehaviour =>
            AccessTools.DeclaredMethod(typeof(T), "Update", Type.EmptyTypes)
            ?? throw new MissingMethodException(typeof(T).Name, "Update");

        private void MeasureAndWriteFrame(MotionFrame frame, Texture2D screenshot)
        {
            Color32[] pixels = screenshot.GetPixels32();
            frame.Left.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);
            frame.Right.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);
            frame.Left.Handle?.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);
            frame.Right.Handle?.MeasureDisplayPixels(pixels, screenshot.width, screenshot.height);
            if (expectedEtched != null)
            {
                foreach (var part in (frame.Left.NamedMeshes ?? Array.Empty<NamedMeshObservation>())
                    .Concat(frame.Right.NamedMeshes ?? Array.Empty<NamedMeshObservation>()))
                    part.MeasureNamedPixels(pixels, screenshot.width, screenshot.height);
            }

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
            double unscaledFrameMilliseconds, double elapsedMilliseconds, int width, int height,
            Transform camera, BladeObservation left, BladeObservation right)
        {
            Image = image;
            View = view;
            Sample = sample;
            Phase = phase;
            Frame = frame;
            UnscaledFrameMilliseconds = unscaledFrameMilliseconds;
            ElapsedMilliseconds = elapsedMilliseconds;
            Width = width;
            Height = height;
            Vector3 position = camera.position;
            Quaternion rotation = camera.rotation;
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
        public int Width { get; }
        public int Height { get; }
        public float[] CameraPositionWorld { get; }
        public float[] CameraRotationWorld { get; }
        public BladeObservation Left { get; }
        public BladeObservation Right { get; }
    }
}
