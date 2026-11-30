using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using Newtonsoft.Json.Linq;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.SceneManagement;
using Zenject;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.TestHarness
{
    internal sealed class HarnessRun
    {
        private const string CaseId = "01";
        private const string SongName = "ScriptSaber Harness";
        private const string EnvironmentName = "DefaultEnvironment";
        internal const string GameplaySceneName = "StandardGameplay";
        private readonly List<GameError> gameErrors = new List<GameError>();
        private bool gameErrorsClosed;
        private readonly Stopwatch elapsed = Stopwatch.StartNew();
        private readonly string directory;
        private readonly string runId;
        private readonly string? sessionId;
        private readonly int processId;
        private readonly Logger logger;
        private volatile string phase = "request";
        private StandardLevelScenesTransitionSetupDataSO? setup;
        private ReadOnlyCollection<byte>? sourceRead;
        private string? inputSha256;
        private int sourceReads;
        private Action? writeResult;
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
                MenuRestored = HarnessSession.TryGetMenu(out _, out _);
                Publish(phase, error);
                yield break;
            }

            Exception? failure;
            string failurePhase;
            using var ipaErrors = new IpaErrorObserver(RecordIpaError);
            Application.logMessageReceivedThreaded += RecordUnityError;
            try
            {
                var steps = RunCase(request, scenes, transitions, deadline);
                Plugin.GameplaySourceRead += RecordGameplaySource;
                scenes.transitionDidFinishEvent += RecordTransition;
                try
                {
                    while (HarnessSession.Advance(steps, out failure))
                        yield return steps.Current;
                }
                finally
                {
                    scenes.transitionDidFinishEvent -= RecordTransition;
                    Plugin.GameplaySourceRead -= RecordGameplaySource;
                    (steps as IDisposable)?.Dispose();
                }

                failurePhase = phase;
                if (sessionId != null)
                {
                    phase = "returnToMenu";
                    var returnSteps = ReturnToMenu(scenes, deadline);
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

            Publish(failurePhase, failure);
        }

        internal void Publish(string failurePhase, Exception? failure)
        {
            if (failure == null)
                writeResult!();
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
                    gameErrors = FinishGameErrors(),
                });
            }

            WriteLog(failure == null ? "Run complete." : $"Run failed in {failurePhase}: {failure}");
            string[] artifacts = new[] { "result.json", "error.json", "harness.log" }.Concat(MotionCapture.ImageNames)
                .Where(name => File.Exists(Path.Combine(directory, name)))
                .ToArray();
            WriteJson("done.json", new { runId, caseId = CaseId, sessionId, processId, inputSha256, outcome, artifacts });
        }

        private IEnumerator RunCase(JObject request, GameScenesManager scenes, MenuTransitionsHelper transitions, float deadline)
        {
            string? inputPath = (string?)request["inputPath"];
            if ((string?)request["runId"] != runId || (string?)request["caseId"] != CaseId
                || string.IsNullOrEmpty(inputPath) || !Path.IsPathRooted(inputPath))
                throw new InvalidDataException("The request must supply the active run ID, case ID 01, and an absolute input path.");

            Vector3 expectedBoundsMm = request["expectedBoundsMm"] == null ? new Vector3(52f, 32f, 700f)
                : ReadBoundsMm(request["expectedBoundsMm"], "Expected blade bounds");
            JToken? profileRequest = request["expectedBladeProfile"];
            BladeProfileExpectation? expectedBladeProfile = profileRequest != null && profileRequest.Type != JTokenType.Null
                ? new BladeProfileExpectation(profileRequest) : null;
            var expectedMaterial = new BladeMaterialExpectation(request);
            JToken? handleRequest = request["expectedHandle"];
            HandleExpectation? expectedHandle = null;
            if (handleRequest != null && handleRequest.Type != JTokenType.Null)
            {
                if (!(handleRequest is JObject handle))
                    throw new InvalidDataException("The expected handle must specify its dimensions and material.");
                expectedHandle = new HandleExpectation(ReadBoundsMm(handle["expectedBoundsMm"], "Expected handle bounds"), handle);
            }
            JToken? etchedRequest = request["expectEtchedSaberStatic"];
            if (etchedRequest != null && etchedRequest.Type != JTokenType.Boolean)
                throw new InvalidDataException("expectEtchedSaberStatic must be a Boolean.");
            JToken? motionRequest = request["expectEtchedSaberMotion"];
            if (motionRequest != null && motionRequest.Type != JTokenType.Boolean)
                throw new InvalidDataException("expectEtchedSaberMotion must be a Boolean.");
            JToken? fullRequest = request["expectEtchedSaberFull"];
            if (fullRequest != null && fullRequest.Type != JTokenType.Boolean)
                throw new InvalidDataException("expectEtchedSaberFull must be a Boolean.");
            bool expectFull = fullRequest != null && (bool)fullRequest;
            bool expectMotion = expectFull || (motionRequest != null && (bool)motionRequest);
            EtchedSaberExpectation? expectedEtched = null;
            if (expectMotion || (etchedRequest != null && (bool)etchedRequest))
            {
                if (expectedBladeProfile == null || expectedHandle == null)
                    throw new InvalidDataException("An Etched Saber case requires a body profile and handle expectation.");
                expectedEtched = new EtchedSaberExpectation(expectedBoundsMm, expectedMaterial, expectedBladeProfile,
                    expectMotion, expectFull);
            }
            string expectedInputSha256;
            using (var stream = File.OpenRead(inputPath!))
            using (var hash = SHA256.Create())
                expectedInputSha256 = FormatHash(hash.ComputeHash(stream));
            IReadOnlyList<TrailDefinition>? expectedTrails = null;
            var trailDefinition = new SaberDefinitionBuffer();
            if (trailDefinition.Open(File.ReadAllBytes(inputPath!)) == null)
                expectedTrails = trailDefinition.ReadTrails();

            phase = "levelLoad";
            WriteLog($"Request accepted for case {CaseId}, expected script SHA-256 {expectedInputSha256}.");
            DiContainer menuContainer = scenes.currentScenesContainer;
            var levels = menuContainer.Resolve<BeatmapLevelsModel>();
            var environments = menuContainer.Resolve<EnvironmentsListModel>();
            BeatmapLevel? level = FindFixture(levels.GetAllPacks());
            if (level == null)
            {
                using var cancellation = new System.Threading.CancellationTokenSource();
                var reload = levels.ReloadCustomLevelPackCollectionAsync(cancellation.Token);
                while (!reload.IsCompleted && Time.realtimeSinceStartup < deadline)
                    yield return null;

                if (!reload.IsCompleted)
                {
                    cancellation.Cancel();
                    throw new TimeoutException("The game did not load the local custom levels.");
                }
                var repository = reload.GetAwaiter().GetResult()
                    ?? throw new InvalidOperationException("The game did not return a local custom level repository.");
                level = FindFixture(repository.beatmapLevelPacks);
            }
            if (level == null)
                throw new InvalidDataException($"Could not find the custom level '{SongName}'.");

            var characteristic = level.beatmapBasicData.Keys.Select(key => key.Item1)
                .FirstOrDefault(value => value.serializedName == "Standard");
            const BeatmapDifficulty difficulty = BeatmapDifficulty.Normal;
            if (characteristic == null || !level.beatmapBasicData.ContainsKey((characteristic, difficulty))
                || (string)level.GetEnvironmentName(characteristic, difficulty) != EnvironmentName)
                throw new InvalidDataException($"The fixture must provide Standard Normal in {EnvironmentName}.");

            phase = "soloTransition";
            WriteLog($"Starting {level.levelID} using the game's Solo transition.");
            var key = new BeatmapKey(level.levelID, characteristic, difficulty);
            transitions.StartStandardLevel(
                "Solo", key, level, null, null, false, level.GetColorScheme(characteristic, difficulty),
                new GameplayModifiers(), new PlayerSpecificSettings(), null, environments, "Menu",
                false, false, null, null, null, null, null);

            while (setup == null || scenes.isInTransition)
            {
                if (Time.realtimeSinceStartup >= deadline)
                    throw new TimeoutException("The game's Solo transition did not finish.");
                yield return null;
            }

            Scene gameplay = SceneManager.GetSceneByName(GameplaySceneName);
            BeatmapKey loadedKey = setup.beatmapKey;
            if (!gameplay.IsValid() || !gameplay.isLoaded || setup.gameMode != "Solo"
                || loadedKey.levelId != key.levelId || loadedKey.beatmapCharacteristic != key.beatmapCharacteristic
                || loadedKey.difficulty != key.difficulty
                || setup.targetEnvironmentInfo.serializedName != EnvironmentName
                || !SceneManager.GetSceneByName(setup.targetEnvironmentInfo.sceneInfo.sceneName).isLoaded)
                throw new InvalidOperationException("The finished transition did not load the requested Solo gameplay and environment.");

            phase = "capture";
            Camera[] activeCameras;
            Camera? camera;
            SaberManager? sabers;
            MainEffectController? effect;
            do
            {
                sabers = UnityEngine.Object.FindObjectOfType<SaberManager>();
                activeCameras = UnityEngine.Object.FindObjectsOfType<Camera>();
                camera = activeCameras.SingleOrDefault(candidate => candidate.gameObject.scene == gameplay
                    && candidate.isActiveAndEnabled && !candidate.stereoEnabled && candidate.targetTexture == null
                    && candidate.GetComponent<MainEffectController>()?.isActiveAndEnabled == true);
                effect = camera != null ? camera.GetComponent<MainEffectController>() : null;
                if (sabers != null && sabers.leftSaber != null && sabers.rightSaber != null && camera != null && effect != null)
                    break;

                yield return null;
            }
            while (Time.realtimeSinceStartup < deadline);

            if (sabers == null || sabers.leftSaber == null || sabers.rightSaber == null || camera == null || effect == null)
            {
                string cameras = string.Join(", ", activeCameras.Select(candidate =>
                    $"{candidate.name} ({candidate.gameObject.scene.name}, enabled={candidate.isActiveAndEnabled}, "
                    + $"stereo={candidate.stereoEnabled}, rendersToDisplay={candidate.targetTexture == null}, "
                    + $"effect={candidate.GetComponent<MainEffectController>()?.isActiveAndEnabled})"));
                throw new InvalidOperationException("The active gameplay FPFC capture prerequisites were unavailable. "
                    + $"Saber manager={sabers != null}, left={sabers?.leftSaber != null}, right={sabers?.rightSaber != null}, "
                    + $"cameras=[{cameras}].");
            }

            WriteLog($"Using FPFC camera {camera.name} in scene {camera.gameObject.scene.name}.");

            using var capture = new MotionCapture(sabers, camera, effect, WriteAtomic, expectedBoundsMm, expectedMaterial,
                expectedBladeProfile, expectedHandle, expectedEtched, expectedTrails);
            var captureSteps = capture.Run(deadline);
            try
            {
                while (captureSteps.MoveNext())
                    yield return captureSteps.Current;
            }
            finally
            {
                (captureSteps as IDisposable)?.Dispose();
            }

            var reference = capture.Reference;
            BladeObservation left = reference.Left;
            BladeObservation right = reference.Right;
            FinishSourceRead();
            var assertions = new Dictionary<string, bool>
            {
                ["inputMatchesRequest"] = sourceReads == 1 && inputSha256 == expectedInputSha256,
                ["leftReplacementShown"] = left.RendererShown && left.StandardRenderersHidden,
                ["rightReplacementShown"] = right.RendererShown && right.StandardRenderersHidden,
                ["sharedMesh"] = left.MeshInstanceId.HasValue && left.MeshInstanceId == right.MeshInstanceId,
                ["vertexCount"] = left.VertexCountMatches && right.VertexCountMatches,
                ["indexCount"] = left.IndexCountMatches && right.IndexCountMatches,
                ["finiteMesh"] = left.FiniteMesh && right.FiniteMesh,
                ["bounds"] = left.ExpectedBounds && right.ExpectedBounds,
                ["leftInViewport"] = left.InViewport,
                ["rightInViewport"] = right.InViewport,
            };
            var rendererCounts = MotionCapture.CountReplacementRenderers();
            foreach (var assertion in capture.BuildAssertions(rendererCounts.Blade, rendererCounts.Handle, rendererCounts.Total))
                assertions.Add(assertion.Key, assertion.Value);

            string? appliedInputSha256 = assertions["leftReplacementShown"] && assertions["rightReplacementShown"]
                && assertions["sharedMesh"] && sourceReads == 1 ? inputSha256 : null;
            var frames = capture.Frames;
            var warnings = capture.Warnings;
            var observed = new
            {
                scene = gameplay.name,
                gameplaySceneHandle = gameplay.handle,
                mode = setup.gameMode,
                levelId = loadedKey.levelId,
                song = setup.beatmapLevel.songName,
                characteristic = loadedKey.beatmapCharacteristic.serializedName,
                difficulty = loadedKey.difficulty.ToString(),
                environment = setup.targetEnvironmentInfo.serializedName,
                environmentScene = setup.targetEnvironmentInfo.sceneInfo.sceneName,
                processId,
                inputSha256,
                expectedInputSha256,
                appliedInputSha256,
                sourceReads,
                expectedBoundsMm = new[] { expectedBoundsMm.x, expectedBoundsMm.y, expectedBoundsMm.z },
                expectedBladeProfile,
                expectedColor = expectedMaterial.ColorSource,
                expectedEmission = expectedMaterial.Emission,
                requireBladePixels = expectedMaterial.RequirePixels,
                expectedHandle,
                expectEtchedSaberStatic = expectedEtched != null,
                expectEtchedSaberMotion = expectMotion,
                expectEtchedSaberFull = expectFull,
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
                activeColorSpace = expectedMaterial.ColorSpace.ToString(),
                bladeRendererCount = rendererCounts.Blade,
                handleRendererCount = rendererCounts.Handle,
                replacementRendererCount = rendererCounts.Total,
                standardFallbackShown = rendererCounts.Total == 0
                    && frames.All(frame => !frame.Left.RendererShown && !frame.Right.RendererShown
                        && frame.Left.StandardRenderersShown && frame.Right.StandardRenderersShown),
                fpfc = true,
                camera = camera.name,
                frame = reference.Frame,
                width = reference.Width,
                height = reference.Height,
                left,
                right,
            };

            writeResult = () =>
            {
                var errors = FinishGameErrors();
                assertions["noGameErrors"] = errors.Length == 0;
                string resultOutcome = assertions.Values.All(value => value) ? "passed" : "failed";
                WriteJson("result.json", new
                {
                    runId,
                    caseId = CaseId,
                    sessionId,
                    processId,
                    inputSha256,
                    outcome = resultOutcome,
                    screenshot = reference.Image,
                    assertions,
                    observed,
                    frames,
                    warnings,
                    gameErrors = errors,
                });
                string failedChecks = string.Join(", ", assertions.Where(check => !check.Value).Select(check => check.Key));
                WriteLog(failedChecks.Length == 0 ? $"Case {CaseId} passed." : $"Case {CaseId} failed: {failedChecks}.");
                outcome = resultOutcome;
            };
        }

        private static BeatmapLevel? FindFixture(IEnumerable<BeatmapLevelPack> packs) =>
            packs.SelectMany(pack => pack.AllBeatmapLevels())
                .Where(level => level.levelID.StartsWith(CustomLevelLoader.kCustomLevelPrefixId, StringComparison.Ordinal)
                    && string.Equals(level.songName, SongName, StringComparison.Ordinal))
                .GroupBy(level => level.levelID, StringComparer.Ordinal)
                .Select(matches => matches.First())
                .SingleOrDefault();

        private IEnumerator ReturnToMenu(GameScenesManager scenes, float deadline)
        {
            bool requestedReturn = false;
            while (!HarnessSession.TryGetMenu(out _, out _))
            {
                if (Time.realtimeSinceStartup >= deadline)
                    throw new TimeoutException("The game did not return to the initialized menu within the case deadline.");

                if (!requestedReturn && !scenes.isInTransition && SceneManager.GetSceneByName(GameplaySceneName).isLoaded)
                {
                    WriteLog("Returning from Solo gameplay through the game's menu transition.");
                    scenes.currentScenesContainer.Resolve<IReturnToMenuController>().ReturnToMenu();
                    requestedReturn = true;
                }

                yield return null;
            }

            MenuRestored = true;
            WriteLog("The initialized menu is ready for the next case.");
        }

        private void RecordTransition(GameScenesManager.SceneTransitionType type,
            ScenesTransitionSetupDataSO transition, DiContainer container)
        {
            if (transition is StandardLevelScenesTransitionSetupDataSO standard)
                setup = standard;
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

        private static Vector3 ReadBoundsMm(JToken? value, string name)
        {
            if (!(value is JArray dimensions) || dimensions.Count != 3
                || dimensions.Any(dimension => dimension.Type != JTokenType.Integer && dimension.Type != JTokenType.Float))
                throw new InvalidDataException($"{name} must contain X, Y, and Z in millimeters.");

            var millimeters = dimensions.Select(dimension => (float)dimension).ToArray();
            if (millimeters.Any(dimension => !(dimension > 0f) || float.IsInfinity(dimension)))
                throw new InvalidDataException($"{name} must contain finite, positive dimensions.");
            return new Vector3(millimeters[0], millimeters[1], millimeters[2]);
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
