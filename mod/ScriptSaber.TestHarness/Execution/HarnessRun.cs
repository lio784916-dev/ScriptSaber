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
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.TestHarness.Execution
{
    internal sealed partial class HarnessRun
    {
        private const string CaseId = "01";
        private readonly List<string> images = new List<string>();
        private readonly List<GameError> gameErrors = new List<GameError>();
        private bool gameErrorsClosed;
        private readonly Stopwatch elapsed = Stopwatch.StartNew();
        private readonly string directory;
        private readonly string runId;
        private readonly string? sessionId;
        private readonly int processId;
        private readonly Logger logger;
        private volatile string phase = "request";
        private readonly List<ReadOnlyCollection<byte>> sources = new List<ReadOnlyCollection<byte>>();
        private readonly List<string> sourceHashes = new List<string>();
        private string? inputSha256 => sourceHashes.LastOrDefault();
        private CaseResult? result;
        private Func<object>? eventDiagnostics;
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

            var context = new CaseContext(deadline, processId, value => phase = value, WriteLog, WriteImage,
                FinishSourceRead, diagnostics => eventDiagnostics = diagnostics, completed => result = completed);
            var flow = new GameFlow(scenes, context);
            Exception? failure;
            string failurePhase;
            using var ipaErrors = new IpaErrorObserver(RecordIpaError);
            Application.logMessageReceivedThreaded += RecordUnityError;
            try
            {
                var steps = RunCase(request, transitions, flow, context);
                SaberFeature.GameplaySourceRead += RecordGameplaySource;
                var subscription = SceneTransition.Subscribe(scenes, flow.RecordTransition);
                try
                {
                    while (HarnessSession.Advance(steps, out failure))
                        yield return steps.Current;
                }
                finally
                {
                    subscription.Dispose();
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
                        if (failure == null) failurePhase = phase;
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
            {
                try
                {
                    PublishResult(result!);
                }
                catch (Exception outputError)
                {
                    failure = outputError;
                }
            }
            if (failure != null)
            {
                outcome = "error";
                FinishSourceRead();
                lock (gameErrors) gameErrorsClosed = true;
                logger.Error(failure);
                PublishError(failurePhase, failure);
            }

            WriteLog(failure == null ? "Run complete." : $"Run failed in {failurePhase}: {failure}");
            string[] artifacts = new[] { "result.json", "error.json", "harness.log" }
                .Concat(images)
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
                "Smoke" => BeatmapDifficulty.Hard,
                "FullCombo" => BeatmapDifficulty.Expert,
                _ => throw new InvalidDataException("Unknown gameplay events check."),
            };
            if (eventCheck != null && (sessionId != null || request["requirePixels"]?.HasValues == true
                || !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("SCRIPTSABER_VERIFY_MENU"))))
                throw new InvalidDataException("The gameplay events check requires its own standalone run.");

            if (eventCheck == "Smoke" && (bool?)request["reflectionCheck"] == true)
                throw new InvalidDataException("Smoke requires its own standalone run.");
            using var checkScope = SetUpChecks(request, eventCheck);
            string expectedInputSha256;
            using (var stream = File.OpenRead(inputPath!))
            using (var hash = SHA256.Create())
                expectedInputSha256 = FormatHash(hash.ComputeHash(stream));
            byte[] input = File.ReadAllBytes(inputPath!);
            foreach (object? step in PrepareChecks(request, input, context, eventCheck))
                yield return step;
            using SaberExpectation? expectedSaber = OpenSaber(input);

            phase = "levelLoad";
            WriteLog($"Request accepted for case {CaseId}, expected script SHA-256 {expectedInputSha256}.");
            SoloFixture fixture = null!;
            foreach (object? step in flow.LoadFixture(difficulty, value => fixture = value))
                yield return step;
            var modifiers = new GameplayModifiers();
            if (eventCheck == "Cuts" || eventCheck == "Smoke")
                modifiers = modifiers.CopyWith(noFailOn0Energy: true);

            foreach (object? step in StartChecks(transitions, flow, context, fixture, modifiers, eventCheck,
                expectedInputSha256, expectedSaber))
                yield return step;
        }

        private static IEnumerable StartSolo(GameFlow flow, MenuTransitionsHelper transitions, SoloFixture fixture,
            GameplayModifiers modifiers, ColorScheme? scheme, int? priorScene, Action<SoloGameplay> ready)
        {
            flow.StartSolo(transitions, fixture, modifiers, scheme);
            return flow.WaitForSolo(fixture, priorScene, ready);
        }

        private static IEnumerable Forward(IEnumerator steps)
        {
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
            PublishChecks(completed, errors, resultOutcome);
            outcome = resultOutcome;
        }

        private void PublishEvents(EventCaseResult events, GameError[] errors, string resultOutcome, object? reflectionCheck)
        {
            var assertions = events.Assertions;
            WriteJson("result.json", new
            {
                runId, caseId = CaseId, sessionId, processId, inputSha256, outcome = resultOutcome,
                screenshot = events.Screenshot(),
                assertions, observed = events.Observed, frames = events.Frames, gameErrors = errors, reflectionCheck,
            });
            WriteLog($"The gameplay events check {events.Check} {resultOutcome}.");
        }

        private void RecordGameplaySource(ReadOnlyCollection<byte> source) => sources.Add(source);

        private IReadOnlyList<string> FinishSourceRead()
        {
            if (sources.Count != 0)
            {
                using var hash = SHA256.Create();
                foreach (var source in sources)
                    sourceHashes.Add(FormatHash(hash.ComputeHash(source.ToArray())));
                sources.Clear();
            }
            return sourceHashes;
        }

        private void RecordUnityError(string message, string stackTrace, LogType type)
        {
            if (!ReadingDiagnosticCube && (type == LogType.Error || type == LogType.Assert || type == LogType.Exception))
                RecordGameError("UnityEngine", type.ToString(), message, stackTrace);
        }

        private void RecordIpaError(string source, string severity, string message) =>
            RecordGameError(source, severity, message, string.Empty);

        private void RecordGameError(string source, string severity, string message, string stackTrace)
        {
            lock (gameErrors)
            {
                if (!gameErrorsClosed)
                    gameErrors.Add(new GameError(phase, DateTime.UtcNow, source, severity, message, stackTrace));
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

        private void WriteImage(string name, byte[] bytes)
        {
            HarnessSession.WriteAtomic(directory, name, bytes);
            images.Add(name);
        }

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
