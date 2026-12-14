using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Newtonsoft.Json.Linq;
using ScriptSaber.TestHarness.Checks.Events;
using ScriptSaber.TestHarness.Checks.Gameplay;
using ScriptSaber.TestHarness.Checks.Handheld;
using ScriptSaber.TestHarness.Checks.Menu;
using ScriptSaber.TestHarness.Checks.Motion;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Surface;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Execution
{
    internal sealed partial class HarnessRun
    {
        private Func<object>? motionDiagnostics;
        private SaberMenuProbe.Measurements? menuDiagnostics;
        private ReflectionProbeCheck? reflectionCheck;
        private SurfaceReflectionProbe? surfaceReflectionCheck;
        private string? menuProbeMode;
        private RequiredPartPixels[] requirePixels = Array.Empty<RequiredPartPixels>();
        private bool measureSurface;
        private bool colorOverride;

        private static bool ReadingDiagnosticCube => ReflectionProbeCheck.ReadingCube;

        private void PublishError(string failurePhase, Exception failure) =>
            WriteJson("error.json", new
            {
                runId,
                caseId = CaseId,
                sessionId,
                processId,
                inputSha256,
                sourceHashes,
                phase = failurePhase,
                error = failure.ToString(),
                gameplayEvents = eventDiagnostics?.Invoke(),
                motion = motionDiagnostics?.Invoke(),
                menuCheck = menuDiagnostics,
                reflectionCheck,
                surfaceReflectionCheck = surfaceReflectionCheck?.Stages,
                gameErrors = FinishGameErrors(),
            });

        private IDisposable? SetUpChecks(JObject request, string? eventCheck)
        {
            requirePixels = SaberExpectation.ReadRequirePixels(request["requirePixels"]);
            measureSurface = (bool?)request["measureSurface"] == true;
            colorOverride = (bool?)request["colorOverride"] == true;
            if (measureSurface && (eventCheck != null || requirePixels.Length == 0))
                throw new InvalidDataException("Surface measurements require at least one named part and a motion case.");
            if (colorOverride && eventCheck != null)
                throw new InvalidDataException("ColorOverride requires a motion case.");
            menuProbeMode = Environment.GetEnvironmentVariable("SCRIPTSABER_VERIFY_MENU");
            return string.IsNullOrEmpty(menuProbeMode) ? null : new SaberMenuProbe.PeerTab();
        }

        private IEnumerable PrepareChecks(JObject request, byte[] input, CaseContext context, string? eventCheck)
        {
            if ((bool?)request["reflectionCheck"] == true)
            {
                reflectionCheck = new ReflectionProbeCheck(WriteImage);
                yield return new WaitForEndOfFrame();
                MeasureReflections(null);
            }
            if ((bool?)request["surfaceReflectionCheck"] == true)
            {
                if (measureSurface || eventCheck != null || !string.IsNullOrEmpty(menuProbeMode) && menuProbeMode != "handheld")
                    throw new InvalidDataException("SurfaceReflectionCheck requires a motion case or MenuCheck Handheld.");
                surfaceReflectionCheck = new SurfaceReflectionProbe(WriteImage, includeMenu: menuProbeMode == "handheld");
            }
            if (!string.IsNullOrEmpty(menuProbeMode))
            {
                phase = "menuProbe";
                menuDiagnostics = new SaberMenuProbe.Measurements();
                using var probe = new SaberMenuProbe();
                foreach (object? step in probe.Run(menuProbeMode!, input, context, menuDiagnostics,
                    surfaceReflectionCheck, (bool?)request["checkWidth"] == true))
                    yield return step;
            }
        }

        private SaberExpectation? OpenSaber(byte[] input) =>
            SaberExpectation.Open(menuDiagnostics?.AppliedSource ?? input, requirePixels);

        private IEnumerable StartChecks(MenuTransitionsHelper transitions, GameFlow flow, CaseContext context,
            SoloFixture fixture, GameplayModifiers modifiers, string? eventCheck, string expectedInputSha256,
            SaberExpectation? expectedSaber)
        {
            if (eventCheck != null)
            {
                foreach (object? step in GameplayEventProbe.RunCase(eventCheck, expectedInputSha256, expectedSaber != null,
                    flow, fixture, transitions, modifiers, context, reflectionCheck == null ? (Action<SaberManager>?)null
                        : MeasureReflections, StockTrailObservation.Inspect))
                    yield return step;
                yield break;
            }
            var menuMeasurements = menuDiagnostics;
            var playerOverride = colorOverride ? new MotionCapture.PlayerColorOverride() : null;

            (object Observation, bool Passed)? disabled = null;
            int? offScene = null;
            if (menuProbeMode == "save" && menuMeasurements != null)
            {
                const BeatmapDifficulty offDifficulty = BeatmapDifficulty.Hard;
                var offFixture = fixture.WithDifficulty(offDifficulty);
                SoloGameplay off = null!;
                foreach (object? step in StartSolo(flow, transitions, offFixture, modifiers,
                    playerOverride?.Scheme, null, value => off = value))
                    yield return step;
                offScene = off.Scene.handle;
                foreach (object? step in SaberMenuProbe.CheckDisabledGameplay(off, offDifficulty, context, value => disabled = value))
                    yield return step;

                yield return null;
                phase = "returnToMenu";
                var returnSteps = flow.ReturnToMenu();
                while (returnSteps.MoveNext()) yield return returnSteps.Current;
                transitions = flow.GetRestoredMenuTransitions();
                sources.Clear();
                sourceHashes.Clear();
                phase = "menuProbe";
                using var toggleProbe = new SaberMenuProbe();
                foreach (object? step in toggleProbe.EnableFromSolo(context, menuMeasurements))
                    yield return step;
            }

            using var firstGameplayTrail = menuMeasurements?.Handheld is MenuHandheldProbe.HandheldMeasurements handheld
                ? new FirstGameplayTrailPose(handheld.FirstGameplayPoses) : null;
            SoloGameplay solo = null!;
            foreach (object? step in StartSolo(flow, transitions, fixture, modifiers,
                playerOverride?.Scheme, offScene, value => solo = value))
                yield return step;

            Action? observeReflections = reflectionCheck == null ? (Action?)null : () => MeasureReflections(solo.Sabers);
            Func<SaberObservation, SaberObservation, Dictionary<string, bool>, bool?>? compareMenuGameplay = null;
            if (menuMeasurements != null)
                compareMenuGameplay = (left, right, assertions) =>
                    SaberMenuProbe.CompareGameplay(solo, left, right, expectedSaber, disabled, assertions);
            var steps = MotionCapture.RunCase(solo, context, expectedInputSha256, expectedSaber, requirePixels,
                measureSurface, playerOverride, menuMeasurements, disabled?.Observation,
                compareMenuGameplay, surfaceReflectionCheck, observeReflections, diagnostics => motionDiagnostics = diagnostics);
            foreach (object? step in Forward(steps))
                yield return step;
        }

        private void PublishChecks(CaseResult completed, GameError[] errors, string resultOutcome)
        {
            if (completed is EventCaseResult events)
            {
                PublishEvents(events, errors, resultOutcome, reflectionCheck);
                return;
            }

            var assertions = completed.Assertions;
            var motion = (MotionCaseResult)completed;
            var result = new Dictionary<string, object?>
            {
                ["runId"] = runId,
                ["caseId"] = CaseId,
                ["sessionId"] = sessionId,
                ["processId"] = processId,
                ["inputSha256"] = inputSha256,
                ["outcome"] = resultOutcome,
                ["screenshot"] = motion.Screenshot,
                ["assertions"] = assertions,
                ["observed"] = motion.Observed,
                ["frames"] = motion.Frames,
                ["warnings"] = motion.Warnings,
                ["gameErrors"] = errors,
            };
            if (motion.CustomTrailFailure is object trailFailure)
                result.Add("customTrailFailure", trailFailure);
            if (reflectionCheck != null)
                result.Add("reflectionCheck", reflectionCheck);
            if (surfaceReflectionCheck != null)
                result.Add("surfaceReflectionCheck", surfaceReflectionCheck.Stages);
            WriteJson("result.json", result);
            string failedChecks = string.Join(", ", assertions.Where(check => !check.Value).Select(check => check.Key));
            WriteLog(failedChecks.Length == 0 ? $"Case {CaseId} passed." : $"Case {CaseId} failed: {failedChecks}.");
        }

        private void MeasureReflections(SaberManager? sabers)
        {
            string previousPhase = phase;
            phase = "reflectionProbe";
            reflectionCheck!.Capture(sabers);
            phase = previousPhase;
        }
    }
}
