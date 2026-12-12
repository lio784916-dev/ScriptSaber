using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using Newtonsoft.Json.Linq;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Events;
using ScriptSaber.TestHarness.Checks.Handheld;
using ScriptSaber.TestHarness.Checks.Menu;
using ScriptSaber.TestHarness.Checks.Motion;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Surface;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.TestHarness.Execution
{
    internal sealed class HarnessRun
    {
        private const string CaseId = "01";
        private readonly List<GameError> gameErrors = new List<GameError>();
        private bool gameErrorsClosed;
        private readonly Stopwatch elapsed = Stopwatch.StartNew();
        private readonly string directory;
        private readonly string runId;
        private readonly string? sessionId;
        private readonly int processId;
        private readonly Logger logger;
        private volatile string phase = "request";
        private ReadOnlyCollection<byte>? sourceRead;
        private string? inputSha256;
        private int sourceReads;
        private CaseResult? result;
        private Func<object>? eventDiagnostics;
        private SaberMenuProbe.Measurements? menuDiagnostics;
        private ReflectionProbeCheck? reflectionCheck;
        private SurfaceReflectionProbe? surfaceReflectionCheck;
        private string outcome = "error";

        internal HarnessRun(string runDirectory, string id, string? session, int pid, Logger log)
        {
            directory = runDirectory;
            runId = id;
            sessionId = session;
            processId = pid;
            logger = log;
        }

        internal bool HasError => outcome == "error";
        internal bool MenuRestored { get; private set; }

        internal IEnumerator Execute(JObject request, GameScenesManager scenes, MenuTransitionsHelper transitions, int defaultTimeout)
        {
            float deadline;
            try
            {
                deadline = Time.realtimeSinceStartup + RequestTimeout(request, defaultTimeout);
            }
            catch (InvalidDataException error)
            {
                MenuRestored = GameFlow.TryGetMenu(out _, out _);
                Publish(phase, error);
                yield break;
            }

            var context = new CaseContext(deadline, processId, value => phase = value, WriteLog, WriteAtomic,
                ReadInputSource, diagnostics => eventDiagnostics = diagnostics, completed => result = completed);
            var flow = new GameFlow(scenes, context);
            Exception? failure;
            string failurePhase;
            using var ipaErrors = new IpaErrorObserver(RecordIpaError);
            Application.logMessageReceivedThreaded += RecordUnityError;
            try
            {
                var steps = RunCase(request, transitions, flow, context);
                SaberFeature.GameplaySourceRead += RecordGameplaySource;
                scenes.transitionDidFinishEvent += flow.RecordTransition;
                try
                {
                    while (HarnessSession.Advance(steps, out failure))
                        yield return steps.Current;
                }
                finally
                {
                    scenes.transitionDidFinishEvent -= flow.RecordTransition;
                    SaberFeature.GameplaySourceRead -= RecordGameplaySource;
                    (steps as IDisposable)?.Dispose();
                }

                failurePhase = phase;
                if (sessionId != null)
                {
                    phase = "returnToMenu";
                    var returnSteps = flow.ReturnToMenu();
                    Exception? returnFailure;
                    try
                    {
                        while (HarnessSession.Advance(returnSteps, out returnFailure))
                            yield return returnSteps.Current;
                    }
                    finally
                    {
                        (returnSteps as IDisposable)?.Dispose();
                    }

                    if (returnFailure != null)
                    {
                        failurePhase = phase;
                        failure = failure == null ? returnFailure : new AggregateException(failure, returnFailure);
                    }
                }
            }
            finally
            {
                Application.logMessageReceivedThreaded -= RecordUnityError;
            }

            MenuRestored = flow.MenuRestored;
            Publish(failurePhase, failure);
        }

        internal void Publish(string failurePhase, Exception? failure)
        {
            if (failure == null)
                PublishResult(result!);
            else
            {
                FinishSourceRead();
                logger.Error(failure);
                WriteJson("error.json", new
                {
                    runId,
                    caseId = CaseId,
                    sessionId,
                    processId,
                    inputSha256,
                    phase = failurePhase,
                    error = failure.ToString(),
                    gameplayEvents = eventDiagnostics?.Invoke(),
                    menuCheck = menuDiagnostics,
                    reflectionCheck,
                    surfaceReflectionCheck = surfaceReflectionCheck?.Stages,
                    gameErrors = FinishGameErrors(),
                });
            }

            WriteLog(failure == null ? "Run complete." : $"Run failed in {failurePhase}: {failure}");
            string[] artifacts = new[] { "result.json", "error.json", "harness.log" }
                .Concat(MotionCapture.ImageNames).Concat(GameplayEventProbe.ImageNames).Concat(SaberMenuProbe.ImageNames)
                .Concat(MenuHandheldProbe.HandheldImages)
                .Concat(reflectionCheck?.Images ?? Enumerable.Empty<string>())
                .Concat(surfaceReflectionCheck?.Images ?? Enumerable.Empty<string>())
                .Where(name => File.Exists(Path.Combine(directory, name)))
                .ToArray();
            WriteJson("done.json", new { runId, caseId = CaseId, sessionId, processId, inputSha256, outcome, artifacts });
        }

        private IEnumerator RunCase(JObject request, MenuTransitionsHelper transitions, GameFlow flow, CaseContext context)
        {
            string? inputPath = (string?)request["inputPath"];
            if ((string?)request["runId"] != runId || (string?)request["caseId"] != CaseId
                || string.IsNullOrEmpty(inputPath) || !Path.IsPathRooted(inputPath))
                throw new InvalidDataException("The request must supply the active run ID, case ID 01, and an absolute input path.");

            string? eventCheck = (string?)request["eventCheck"];
            flow.ResolveEnvironment((string?)request["environment"]);
            var difficulty = eventCheck switch
            {
                null => BeatmapDifficulty.Normal,
                "Cuts" => BeatmapDifficulty.Hard,
                "FullCombo" => BeatmapDifficulty.Expert,
                _ => throw new InvalidDataException("Unknown gameplay events check."),
            };
            if (eventCheck != null && (sessionId != null || request["requirePixels"]?.HasValues == true
                || !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("SCRIPTSABER_VERIFY_MENU"))))
                throw new InvalidDataException("The gameplay events check requires its own standalone run.");

            RequiredPartPixels[] requirePixels = SaberExpectation.ReadRequirePixels(request["requirePixels"]);
            bool measureSurface = (bool?)request["measureSurface"] == true;
            bool colorOverride = (bool?)request["colorOverride"] == true;
            if (measureSurface && (eventCheck != null || requirePixels.Length == 0))
                throw new InvalidDataException("Surface measurements require at least one named part and a motion case.");
            if (colorOverride && eventCheck != null)
                throw new InvalidDataException("ColorOverride requires a motion case.");
            string expectedInputSha256;
            using (var stream = File.OpenRead(inputPath!))
            using (var hash = SHA256.Create())
                expectedInputSha256 = FormatHash(hash.ComputeHash(stream));
            byte[] input = File.ReadAllBytes(inputPath!);
            if ((bool?)request["reflectionCheck"] == true)
            {
                reflectionCheck = new ReflectionProbeCheck(WriteAtomic);
                yield return new WaitForEndOfFrame();
                MeasureReflections(null);
            }
            string? menuProbeMode = Environment.GetEnvironmentVariable("SCRIPTSABER_VERIFY_MENU");
            if ((bool?)request["surfaceReflectionCheck"] == true)
            {
                if (measureSurface || eventCheck != null || !string.IsNullOrEmpty(menuProbeMode) && menuProbeMode != "handheld")
                    throw new InvalidDataException("SurfaceReflectionCheck requires a motion case or MenuCheck Handheld.");
                surfaceReflectionCheck = new SurfaceReflectionProbe(WriteAtomic);
            }
            SaberMenuProbe.Measurements? menuMeasurements = null;
            if (!string.IsNullOrEmpty(menuProbeMode))
            {
                phase = "menuProbe";
                menuMeasurements = menuDiagnostics = new SaberMenuProbe.Measurements();
                using var probe = new SaberMenuProbe();
                foreach (object? step in probe.Run(menuProbeMode!, input, context, menuMeasurements, surfaceReflectionCheck))
                    yield return step;
            }
            using SaberExpectation? expectedSaber = SaberExpectation.Open(menuMeasurements?.AppliedSource ?? input, requirePixels);

            phase = "levelLoad";
            WriteLog($"Request accepted for case {CaseId}, expected script SHA-256 {expectedInputSha256}.");
            BeatmapLevel level = null!;
            BeatmapKey key = default;
            foreach (object? step in flow.LoadFixture(difficulty, (loadedLevel, loadedKey) =>
            {
                level = loadedLevel;
                key = loadedKey;
            }))
                yield return step;
            var modifiers = new GameplayModifiers();
            if (eventCheck == "Cuts")
                modifiers = modifiers.CopyWith(noFailOn0Energy: true);
            var playerOverride = colorOverride ? new MotionCapture.PlayerColorOverride() : null;

            (object Observation, bool Passed)? disabled = null;
            int? offScene = null;
            if (menuProbeMode == "save" && menuMeasurements != null)
            {
                const BeatmapDifficulty offDifficulty = BeatmapDifficulty.Hard;
                var offKey = new BeatmapKey(level.levelID, key.beatmapCharacteristic, offDifficulty);
                flow.StartSolo(transitions, level, offKey, modifiers, playerOverride?.Scheme);
                SoloGameplay off = null!;
                foreach (object? step in flow.WaitForSolo(offKey, null, value => off = value))
                    yield return step;
                offScene = off.Scene.handle;
                foreach (object? step in SaberMenuProbe.CheckDisabledGameplay(off, offDifficulty, context, value => disabled = value))
                    yield return step;

                yield return null;
                phase = "returnToMenu";
                var returnSteps = flow.ReturnToMenu();
                while (returnSteps.MoveNext()) yield return returnSteps.Current;
                transitions = flow.GetRestoredMenuTransitions();
                sourceRead = null;
                sourceReads = 0;
                phase = "menuProbe";
                using var toggleProbe = new SaberMenuProbe();
                foreach (object? step in toggleProbe.EnableFromSolo(context, menuMeasurements))
                    yield return step;
            }

            using var firstGameplayTrail = menuMeasurements?.Handheld is MenuHandheldProbe.HandheldMeasurements handheld
                ? new FirstGameplayTrailPose(handheld.FirstGameplayPoses) : null;
            flow.StartSolo(transitions, level, key, modifiers, playerOverride?.Scheme);
            SoloGameplay solo = null!;
            foreach (object? step in flow.WaitForSolo(key, offScene, value => solo = value))
                yield return step;

            Action? observeReflections = reflectionCheck == null ? (Action?)null : () => MeasureReflections(solo.Sabers);
            Func<SaberObservation, SaberObservation, Dictionary<string, bool>, bool?>? compareMenuGameplay = null;
            if (menuMeasurements != null)
                compareMenuGameplay = (left, right, assertions) =>
                    SaberMenuProbe.CompareGameplay(solo, left, right, expectedSaber, disabled, assertions);
            var steps = eventCheck != null
                ? GameplayEventProbe.RunCase(eventCheck, expectedInputSha256, expectedSaber != null, flow, key, solo,
                    context, observeReflections)
                : MotionCapture.RunCase(solo, context, expectedInputSha256, expectedSaber, requirePixels,
                    measureSurface, playerOverride, menuProbeMode, menuMeasurements, disabled?.Observation,
                    compareMenuGameplay, surfaceReflectionCheck, observeReflections);
            try
            {
                while (steps.MoveNext())
                    yield return steps.Current;
            }
            finally
            {
                (steps as IDisposable)?.Dispose();
            }
        }

        private void PublishResult(CaseResult completed)
        {
            var assertions = completed.Assertions;
            var errors = FinishGameErrors();
            assertions["noGameErrors"] = errors.Length == 0;
            string resultOutcome = assertions.Values.All(value => value) ? "passed" : "failed";
            if (completed is EventCaseResult events)
            {
                outcome = resultOutcome;
                WriteJson("result.json", new
                {
                    runId, caseId = CaseId, sessionId, processId, inputSha256, outcome,
                    screenshot = events.Screenshot(),
                    assertions, observed = events.Observed, frames = events.Frames, gameErrors = errors, reflectionCheck,
                });
                WriteLog($"The gameplay events check {events.Check} {outcome}.");
                return;
            }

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
            outcome = resultOutcome;
        }

        private void MeasureReflections(SaberManager? sabers)
        {
            string previousPhase = phase;
            phase = "reflectionProbe";
            reflectionCheck!.Capture(sabers);
            phase = previousPhase;
        }

        private (int Count, string? Sha256) ReadInputSource()
        {
            FinishSourceRead();
            return (sourceReads, inputSha256);
        }

        private void RecordGameplaySource(ReadOnlyCollection<byte> source)
        {
            sourceRead = source;
            sourceReads++;
        }

        private void FinishSourceRead()
        {
            if (sourceRead == null)
                return;

            using var hash = SHA256.Create();
            inputSha256 = FormatHash(hash.ComputeHash(sourceRead.ToArray()));
            sourceRead = null;
        }

        private void RecordUnityError(string message, string stackTrace, LogType type)
        {
            if (type == LogType.Error || type == LogType.Assert || type == LogType.Exception)
                RecordGameError("UnityEngine", type.ToString(), message, stackTrace);
        }

        private void RecordIpaError(string source, string severity, string message) =>
            RecordGameError(source, severity, message, string.Empty);

        private void RecordGameError(string source, string severity, string message, string stackTrace)
        {
            lock (gameErrors)
            {
                string currentPhase = phase;
                if (!gameErrorsClosed && (currentPhase == "levelLoad" || currentPhase == "soloTransition"
                    || currentPhase == "capture" || currentPhase == "returnToMenu"))
                    gameErrors.Add(new GameError(currentPhase, DateTime.UtcNow, source, severity, message, stackTrace));
            }
        }

        private GameError[] FinishGameErrors()
        {
            lock (gameErrors)
            {
                gameErrorsClosed = true;
                return gameErrors.ToArray();
            }
        }

        internal void WriteLog(string message)
        {
            logger.Info(message);
            File.AppendAllText(Path.Combine(directory, "harness.log"), $"{elapsed.Elapsed} {runId} {message}\n", HarnessSession.Utf8);
        }

        private void WriteJson(string name, object value) => HarnessSession.WriteJson(directory, name, value);

        private void WriteAtomic(string name, byte[] bytes) => HarnessSession.WriteAtomic(directory, name, bytes);

        private static string FormatHash(byte[] hash) => BitConverter.ToString(hash).Replace("-", "").ToLowerInvariant();

        private static int RequestTimeout(JObject request, int fallback)
        {
            JToken? value = request["caseTimeoutSeconds"];
            if (value == null)
                return fallback;
            if (value.Type != JTokenType.Integer || !int.TryParse(value.ToString(), out int seconds)
                || seconds < 1 || seconds > 3600)
                throw new InvalidDataException("The case timeout must be an integer in [1, 3600] seconds.");
            return seconds;
        }

        private sealed class GameError
        {
            internal GameError(string phase, DateTime timestampUtc, string source, string severity, string message, string stackTrace)
            {
                Phase = phase;
                TimestampUtc = timestampUtc;
                Source = source;
                Severity = severity;
                Message = message;
                StackTrace = stackTrace;
            }

            public string Phase { get; }
            public DateTime TimestampUtc { get; }
            public string Source { get; }
            public string Severity { get; }
            public string Message { get; }
            public string StackTrace { get; }
        }
    }
}
