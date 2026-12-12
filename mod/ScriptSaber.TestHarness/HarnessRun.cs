using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using Newtonsoft.Json.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.Unity;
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
        private const string DefaultEnvironmentName = "DefaultEnvironment";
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
        private Func<object>? eventDiagnostics;
        private SaberMenuProbe.Measurements? menuDiagnostics;
        private ReflectionProbeCheck? reflectionCheck;
        private SurfaceReflectionProbe? surfaceReflectionCheck;
        private string environmentName = DefaultEnvironmentName;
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
                SaberFeature.GameplaySourceRead += RecordGameplaySource;
                scenes.transitionDidFinishEvent += RecordTransition;
                try
                {
                    while (HarnessSession.Advance(steps, out failure))
                        yield return steps.Current;
                }
                finally
                {
                    scenes.transitionDidFinishEvent -= RecordTransition;
                    SaberFeature.GameplaySourceRead -= RecordGameplaySource;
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
                .Concat(SaberMenuProbe.HandheldImages)
                .Concat(reflectionCheck?.Images ?? Enumerable.Empty<string>())
                .Concat(surfaceReflectionCheck?.Images ?? Enumerable.Empty<string>())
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

            string? eventCheck = (string?)request["eventCheck"];
            environmentName = (string?)request["environment"] ?? DefaultEnvironmentName;
            DiContainer menuContainer = scenes.currentScenesContainer;
            var environments = menuContainer.Resolve<EnvironmentsListModel>();
            var environment = environments.environmentInfos.FirstOrDefault(info => info.serializedName == environmentName)
                ?? throw new InvalidDataException($"Unknown environment '{environmentName}'.");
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
                foreach (object? step in probe.Run(menuProbeMode!, input, deadline, menuMeasurements, WriteAtomic, surfaceReflectionCheck))
                    yield return step;
            }
            using SaberExpectation? expectedSaber = SaberExpectation.Open(menuMeasurements?.AppliedSource ?? input, requirePixels);
            IReadOnlyList<TrailDefinition>? expectedTrails = expectedSaber?.Trails;

            phase = "levelLoad";
            WriteLog($"Request accepted for case {CaseId}, expected script SHA-256 {expectedInputSha256}.");
            var levels = menuContainer.Resolve<BeatmapLevelsModel>();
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
            if (characteristic == null || !level.beatmapBasicData.ContainsKey((characteristic, difficulty)))
                throw new InvalidDataException($"The fixture must provide Standard {difficulty}.");

            var key = new BeatmapKey(level.levelID, characteristic, difficulty);
            var modifiers = new GameplayModifiers();
            if (eventCheck == "Cuts")
                modifiers = modifiers.CopyWith(noFailOn0Energy: true);
            Color overrideLeft = new Color32(0xFF, 0x32, 0xB4, 0xFF);
            Color overrideRight = new Color32(0x11, 0xFF, 0x24, 0xFF);
            ColorScheme? playerOverride = colorOverride
                ? MakeColorScheme("HarnessColorOverride", overrideLeft, overrideRight)
                : null;
            void StartSolo(MenuTransitionsHelper menuTransitions, BeatmapKey beatmapKey)
            {
                phase = "soloTransition";
                setup = null;
                var original = environments.GetEnvironmentInfoBySerializedName(
                    level.GetEnvironmentName(characteristic, beatmapKey.difficulty))
                    ?? throw new InvalidDataException($"The fixture's {beatmapKey.difficulty} environment is unavailable.");
                OverrideEnvironmentSettings? environmentOverride = null;
                if (original != environment)
                {
                    environmentOverride = new OverrideEnvironmentSettings { overrideEnvironments = true };
                    environmentOverride.SetEnvironmentInfoForType(original.environmentType, environment);
                }
                WriteLog($"Starting {level.levelID} in {environmentName} using the game's Solo transition.");
                menuTransitions.StartStandardLevel(
                    "Solo", beatmapKey, level, environmentOverride, playerOverride, false, level.GetColorScheme(characteristic, beatmapKey.difficulty),
                    modifiers, new PlayerSpecificSettings(), null, environments, "Menu",
                    false, false, null, null, null, null, null);
            }

            object? disabled = null;
            bool offPassed = false;
            int? offScene = null;
            if (menuProbeMode == "save" && menuMeasurements != null)
            {
                const BeatmapDifficulty offDifficulty = BeatmapDifficulty.Hard;
                var offKey = new BeatmapKey(level.levelID, characteristic, offDifficulty);
                StartSolo(transitions, offKey);
                SoloGameplay off = null!;
                foreach (object? step in WaitForSolo(scenes, offKey, null, deadline, value => off = value))
                    yield return step;
                offScene = off.Scene.handle;
                using (var cutProbe = new GameplayEventProbe(off.Scene, off.Setup, off.Sabers, off.Camera, off.Effect,
                    deadline, new List<GameplayEventProbe.Frame>(), WriteAtomic))
                {
                    foreach (object? step in cutProbe.CheckFirstCut()) yield return step;
                    yield return null;
                    yield return new WaitForEndOfFrame();
                    var note = cutProbe.Notes.Single();
                    var leftOff = ObserveStandard(off.Sabers.leftSaber, off.Camera);
                    var rightOff = ObserveStandard(off.Sabers.rightSaber, off.Camera);
                    int replacements = MotionCapture.CountReplacementRenderers();
                    bool eventsSubscribed = GameplayEventsFor(off.Scene);
                    var runtime = (RuntimeSession?)AccessTools.Field(typeof(SaberFeature), "gameplay").GetValue(ActiveSaberFeature())
                        ?? throw new InvalidDataException("ScriptSaber did not initialize its gameplay runtime.");
                    FrameContext frame = runtime.SongContext(new FrameSample { Hand = RuntimeSession.Left, Time = note.SongTime + 0.1 });
                    uint cutEvents = frame.NoteCut.Count;
                    disabled = new
                    {
                        gameplaySceneHandle = offScene,
                        difficulty = offDifficulty.ToString(),
                        note,
                        replacementRendererCount = replacements,
                        eventsSubscribed,
                        noteCutEvents = cutEvents,
                        left = new { leftOff.StandardBody, leftOff.StandardTrailRendererId },
                        right = new { rightOff.StandardBody, rightOff.StandardTrailRendererId },
                    };
                    offPassed = cutProbe.CutInputsMatched && note.AllOK == true && cutEvents == 0
                        && replacements == 0 && !eventsSubscribed
                        && leftOff.StandardBody && rightOff.StandardBody
                        && leftOff.StandardTrailRendererId.HasValue && rightOff.StandardTrailRendererId.HasValue
                        && leftOff.StandardTrailRendererId != rightOff.StandardTrailRendererId;
                    Texture2D image = ScreenCapture.CaptureScreenshotAsTexture();
                    try { WriteAtomic("gameplay-mod-off.png", MotionCapture.EncodeDisplayPng(image, image.GetPixels32())); }
                    finally { UnityEngine.Object.Destroy(image); }
                }

                yield return null;
                phase = "returnToMenu";
                var returnSteps = ReturnToMenu(scenes, deadline);
                while (returnSteps.MoveNext()) yield return returnSteps.Current;
                if (!HarnessSession.TryGetMenu(out var menuScenes, out transitions) || menuScenes != scenes)
                    throw new InvalidOperationException("The Solo menu was unavailable after the Mod OFF trial.");
                sourceRead = null;
                sourceReads = 0;
                phase = "menuProbe";
                using var toggleProbe = new SaberMenuProbe();
                foreach (object? step in toggleProbe.EnableFromSolo(deadline, menuMeasurements))
                    yield return step;
            }

            using var firstGameplayTrail = menuMeasurements?.Handheld is SaberMenuProbe.HandheldMeasurements handheld
                ? new FirstGameplayTrailPose(handheld.FirstGameplayPoses) : null;
            StartSolo(transitions, key);
            SoloGameplay solo = null!;
            foreach (object? step in WaitForSolo(scenes, key, offScene, deadline, value => solo = value))
                yield return step;
            Scene gameplay = solo.Scene;
            BeatmapKey loadedKey = solo.Setup.beatmapKey;
            Camera camera = solo.Camera;
            SaberManager sabers = solo.Sabers;

            if (eventCheck != null)
            {
                var eventSteps = RunEvents(eventCheck, expectedInputSha256, expectedSaber != null, scenes, key, solo, deadline);
                try
                {
                    while (eventSteps.MoveNext()) yield return eventSteps.Current;
                }
                finally
                {
                    (eventSteps as IDisposable)?.Dispose();
                }
                yield break;
            }

            using var capture = new MotionCapture(sabers, camera, solo.Effect, WriteAtomic, expectedSaber, measureSurface);
            var captureSteps = capture.Run(deadline, reflectionCheck == null ? (Action?)null : () => MeasureReflections(sabers));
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
            if (colorOverride)
            {
                SaberVisual? leftVisual = SaberFeature.GetGameplayBlade(sabers.leftSaber);
                SaberVisual? rightVisual = SaberFeature.GetGameplayBlade(sabers.rightSaber);
                colorOverrideApplied = leftVisual != null && rightVisual != null
                    && ColorMatches(leftVisual.PlayerColor, overrideLeft)
                    && ColorMatches(rightVisual.PlayerColor, overrideRight)
                    && RgbaMatches(reference.Left.PlayerColorRgba, overrideLeft)
                    && RgbaMatches(reference.Right.PlayerColorRgba, overrideRight);
                foreach (object? step in VerifyDynamicSaberColors(sabers,
                    (passed, details) =>
                    {
                        dynamicSaberColorTracked = passed;
                        colorOverrideObserved = details;
                    }))
                    yield return step;
            }
            FinishSourceRead();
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
            if (colorOverride)
            {
                assertions["colorOverrideApplied"] = colorOverrideApplied;
                assertions["dynamicSaberColorTracked"] = dynamicSaberColorTracked;
            }
            if (menuMeasurements != null)
                assertions["menuStockTrailRestored"] = expectedSaber?.StockTrail == null
                    || (RestoresStockTrail(sabers.leftSaber) && RestoresStockTrail(sabers.rightSaber));

            bool? enabledEvents = null;
            if (disabled != null)
            {
                assertions["modOffPreservesStandard"] = offPassed;
                enabledEvents = GameplayEventsFor(gameplay) && reference.Left.AppliedEventFrame != null
                    && reference.Right.AppliedEventFrame != null;
                assertions["modOnRestoresCustom"] = enabledEvents.Value && reference.Left.ReplacementRendererCount > 0
                    && reference.Right.ReplacementRendererCount > 0;
            }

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
                processId,
                inputSha256,
                expectedInputSha256,
                menuCheck = menuMeasurements,
                colorOverride = colorOverrideObserved,
                modOff = disabled,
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

            writeResult = () =>
            {
                var errors = FinishGameErrors();
                assertions["noGameErrors"] = errors.Length == 0;
                string resultOutcome = assertions.Values.All(value => value) ? "passed" : "failed";
                var result = new Dictionary<string, object?>
                {
                    ["runId"] = runId,
                    ["caseId"] = CaseId,
                    ["sessionId"] = sessionId,
                    ["processId"] = processId,
                    ["inputSha256"] = inputSha256,
                    ["outcome"] = resultOutcome,
                    ["screenshot"] = reference.Image,
                    ["assertions"] = assertions,
                    ["observed"] = observed,
                    ["frames"] = frames,
                    ["warnings"] = warnings,
                    ["gameErrors"] = errors,
                };
                if (capture.CustomTrailFailure is object trailFailure)
                    result.Add("customTrailFailure", trailFailure);
                if (reflectionCheck != null)
                    result.Add("reflectionCheck", reflectionCheck);
                if (surfaceReflectionCheck != null)
                    result.Add("surfaceReflectionCheck", surfaceReflectionCheck.Stages);
                WriteJson("result.json", result);
                string failedChecks = string.Join(", ", assertions.Where(check => !check.Value).Select(check => check.Key));
                WriteLog(failedChecks.Length == 0 ? $"Case {CaseId} passed." : $"Case {CaseId} failed: {failedChecks}.");
                outcome = resultOutcome;
            };
        }

        private IEnumerable WaitForSolo(GameScenesManager scenes, BeatmapKey key, int? priorScene, float deadline,
            Action<SoloGameplay> ready)
        {
            phase = priorScene.HasValue ? "restartTransition" : "soloTransition";
            while (setup == null || scenes.isInTransition || SceneManager.GetSceneByName(GameplaySceneName).handle == priorScene)
            {
                if (Time.realtimeSinceStartup >= deadline)
                    throw new TimeoutException("The game's Solo transition did not finish.");
                yield return null;
            }
            var levelSetup = setup;
            Scene gameplay = SceneManager.GetSceneByName(GameplaySceneName);
            BeatmapKey loadedKey = levelSetup.beatmapKey;
            if (!gameplay.IsValid() || !gameplay.isLoaded || levelSetup.gameMode != "Solo"
                || loadedKey.levelId != key.levelId || loadedKey.beatmapCharacteristic != key.beatmapCharacteristic
                || loadedKey.difficulty != key.difficulty || levelSetup.targetEnvironmentInfo.serializedName != environmentName
                || !SceneManager.GetSceneByName(levelSetup.targetEnvironmentInfo.sceneInfo.sceneName).isLoaded)
                throw new InvalidOperationException("The finished transition did not load the requested Solo gameplay and environment.");

            phase = "capture";
            Camera[] cameras;
            SaberManager? sabers;
            do
            {
                sabers = UnityEngine.Object.FindObjectOfType<SaberManager>();
                cameras = UnityEngine.Object.FindObjectsOfType<Camera>();
                Camera? camera = cameras.SingleOrDefault(candidate => candidate.gameObject.scene == gameplay
                    && candidate.isActiveAndEnabled && !candidate.stereoEnabled && candidate.targetTexture == null
                    && candidate.GetComponent<MainEffectController>()?.isActiveAndEnabled == true);
                if (sabers != null && sabers.leftSaber != null && sabers.rightSaber != null && camera != null)
                {
                    WriteLog($"Using FPFC camera {camera.name} in scene {camera.gameObject.scene.name}.");
                    ready(new SoloGameplay(gameplay, levelSetup, sabers, camera, camera.GetComponent<MainEffectController>()));
                    yield break;
                }
                yield return null;
            }
            while (Time.realtimeSinceStartup < deadline);

            string cameraDetails = string.Join(", ", cameras.Select(candidate =>
                $"{candidate.name} ({candidate.gameObject.scene.name}, enabled={candidate.isActiveAndEnabled}, "
                + $"stereo={candidate.stereoEnabled}, rendersToDisplay={candidate.targetTexture == null}, "
                + $"effect={candidate.GetComponent<MainEffectController>()?.isActiveAndEnabled})"));
            throw new InvalidOperationException("The active gameplay FPFC capture prerequisites were unavailable. "
                + $"Saber manager={sabers != null}, left={sabers?.leftSaber != null}, right={sabers?.rightSaber != null}, "
                + $"cameras=[{cameraDetails}].");
        }

        private IEnumerator RunEvents(string check, string expectedHash, bool definitionOpened,
            GameScenesManager scenes, BeatmapKey key, SoloGameplay solo, float deadline)
        {
            bool fullCombo = check == "FullCombo";
            var frames = new List<GameplayEventProbe.Frame>();
            GameplayEventProbe CreateProbe(SoloGameplay level) => new GameplayEventProbe(level.Scene, level.Setup,
                level.Sabers, level.Camera, level.Effect, deadline, frames, WriteAtomic);

            var levelInfo = new
            {
                scene = solo.Scene.name,
                gameplaySceneHandle = solo.Scene.handle,
                mode = solo.Setup.gameMode,
                levelId = key.levelId,
                song = solo.Setup.beatmapLevel.songName,
                characteristic = key.beatmapCharacteristic.serializedName,
                difficulty = key.difficulty.ToString(),
                environment = solo.Setup.targetEnvironmentInfo.serializedName,
                fpfc = true,
                camera = solo.CameraName,
            };
            phase = "gameplayEvents";
            WriteLog($"Running the opt-in {check} gameplay events check.");
            using var probe = CreateProbe(solo);
            eventDiagnostics = () => new { check, levelInfo, frames, notes = probe.Notes,
                comboChanges = probe.ComboChanges, finishes = probe.Finishes };
            Action? observeFirstCut = reflectionCheck == null ? (Action?)null : () => MeasureReflections(solo.Sabers);
            foreach (object step in probe.Run(fullCombo, observeFirstCut))
                yield return step;

            var assertions = new Dictionary<string, bool>
            {
                ["expectedDefinitionOpened"] = definitionOpened,
                ["gameNoteNotifications"] = probe.CutInputsMatched && probe.Notes.Count == (fullCombo ? 2 : 9),
            };
            if (fullCombo)
                assertions["naturalFullCombo"] = probe.NaturalFullCombo;
            else
            {
                assertions["pauseAndResume"] = probe.PauseAndResumeMatched;
                assertions["seekResetsHistory"] = probe.SeekMatched;
                setup = null;
                scenes.currentScenesContainer.Resolve<ILevelRestartController>().RestartLevel();
                probe.Dispose();

                SoloGameplay restarted = null!;
                foreach (object? step in WaitForSolo(scenes, key, solo.Scene.handle, deadline, value => restarted = value))
                    yield return step;
                using (var restartedProbe = CreateProbe(restarted))
                    foreach (object step in restartedProbe.Capture("restart"))
                        yield return step;
                var restart = frames[frames.Count - 1];
                assertions["restartStartsFresh"] = probe.RestartRequested && restart.Name == "restart"
                    && restart.SceneHandle != solo.Scene.handle && restart.SongTime < 4f && restart.HistoryMatches;
            }

            FinishSourceRead();
            assertions["inputMatchesRequest"] = sourceReads == (fullCombo ? 1 : 2) && inputSha256 == expectedHash;
            assertions["eventFrames"] = frames.Count == (fullCombo ? 4 : 15) && frames.All(frame => frame.HistoryMatches);
            assertions["eventRenderers"] = frames.All(frame => frame.MaterialMatches);
            assertions["eventPixels"] = frames.All(frame => frame.PixelsMatch);
            var observations = new
            {
                eventCheck = check,
                levelInfo,
                processId,
                inputSha256,
                expectedInputSha256 = expectedHash,
                sourceReads,
                notes = probe.Notes,
                comboChanges = probe.ComboChanges,
                finishes = probe.Finishes,
            };
            writeResult = () =>
            {
                var errors = FinishGameErrors();
                assertions["noGameErrors"] = errors.Length == 0;
                outcome = assertions.Values.All(value => value) ? "passed" : "failed";
                WriteJson("result.json", new
                {
                    runId, caseId = CaseId, sessionId, processId, inputSha256, outcome,
                    screenshot = frames[frames.Count - 1].Image,
                    assertions, observed = observations, frames, gameErrors = errors, reflectionCheck,
                });
                WriteLog($"The gameplay events check {check} {outcome}.");
            };
        }

        private void MeasureReflections(SaberManager? sabers)
        {
            string previousPhase = phase;
            phase = "reflectionProbe";
            reflectionCheck!.Capture(sabers);
            phase = previousPhase;
        }

        private sealed class SoloGameplay
        {
            internal SoloGameplay(Scene scene, StandardLevelScenesTransitionSetupDataSO setup,
                SaberManager sabers, Camera camera, MainEffectController effect)
            {
                Scene = scene;
                Setup = setup;
                Sabers = sabers;
                Camera = camera;
                CameraName = camera.name;
                Effect = effect;
            }

            internal Scene Scene { get; }
            internal StandardLevelScenesTransitionSetupDataSO Setup { get; }
            internal SaberManager Sabers { get; }
            internal Camera Camera { get; }
            internal string CameraName { get; }
            internal MainEffectController Effect { get; }
        }

        private static BeatmapLevel? FindFixture(IEnumerable<BeatmapLevelPack> packs) =>
            packs.SelectMany(pack => pack.AllBeatmapLevels())
                .Where(level => level.levelID.StartsWith(CustomLevelLoader.kCustomLevelPrefixId, StringComparison.Ordinal)
                    && string.Equals(level.songName, SongName, StringComparison.Ordinal))
                .GroupBy(level => level.levelID, StringComparer.Ordinal)
                .Select(matches => matches.First())
                .SingleOrDefault();


        private static (bool StandardBody, int? StandardTrailRendererId) ObserveStandard(Saber saber, Camera camera)
        {
            var controlled = new MotionCapture.ControlledSaber(saber, UnityEngine.Object.FindObjectsOfType<SaberModelContainer>());
            var model = controlled.StockModel;
            var original = model == null ? null : SaberObservation.GetStockTrail(model);
            var observation = SaberObservation.Inspect(saber, model, camera, null, false, false);
            bool untouched = SaberFeature.GetGameplayBlade(saber) == null && observation.ReplacementRendererCount == 0;
            return (untouched && observation.StandardRenderersShown, untouched && SaberObservation.GetAdjustedStockTrail(original) == null
                ? SaberObservation.GetStockTrailRendererId(original) : null);
        }

        private static object ActiveSaberFeature() => AccessTools.Field(typeof(SaberFeature), "active").GetValue(null)
            ?? throw new InvalidDataException("The ScriptSaber saber feature was not active.");

        private static bool GameplayEventsFor(Scene scene)
        {
            return AccessTools.Field(typeof(SaberFeature), "gameplayEvents").GetValue(ActiveSaberFeature()) is GameplayEvents events
                && events.SceneHandle == scene.handle;
        }

        private static bool RestoresStockTrail(Saber saber)
        {
            var visual = SaberFeature.GetGameplayBlade(saber);
            Behaviour? original = visual != null ? SaberObservation.GetStockTrail(visual.Model) : null;
            if (visual == null || original == null) return false;
            float originalDuration = StockTrailObservation.Read<float>(original, "_trailDuration");
            Color originalColor = StockTrailObservation.Read<Color>(original, "_color");
            Vector3 logicRoot = saber.saberBladeBottomPosForLogic;
            Vector3 logicTip = saber.saberBladeTopPosForLogic;
            visual.Hide();
            try
            {
                return original.isActiveAndEnabled && SaberObservation.GetAdjustedStockTrail(original) == null
                    && StockTrailObservation.Read<float>(original, "_trailDuration") == originalDuration
                    && StockTrailObservation.Read<Color>(original, "_color") == originalColor
                    && saber.saberBladeBottomPosForLogic == logicRoot && saber.saberBladeTopPosForLogic == logicTip;
            }
            finally { visual.Show(); }
        }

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

        private static ColorScheme MakeColorScheme(string id, Color left, Color right) =>
            new ColorScheme(id, id, true, id, true, true, left, right, false,
                Color.red, Color.blue, Color.white, false, Color.red, Color.blue, Color.white, Color.red);

        private static bool ColorMatches(Color actual, Color expected) =>
            Mathf.Abs(actual.r - expected.r) <= 1f / 255f + 1e-4f
            && Mathf.Abs(actual.g - expected.g) <= 1f / 255f + 1e-4f
            && Mathf.Abs(actual.b - expected.b) <= 1f / 255f + 1e-4f;

        private static bool RgbaMatches(float[]? actual, Color expected) =>
            actual != null && actual.Length >= 3
            && ColorMatches(new Color(actual[0], actual[1], actual[2], 1f), expected);

        private static bool BaseColorMatches(SaberVisual visual, Color expectedSrgb)
        {
            SaberPartVisual? playerPart = visual.Parts.FirstOrDefault(
                part => part.Settings.ColorSource == BladeColorSource.PlayerColor);
            if (playerPart == null)
                return false;
            Vector4 actual = playerPart.Material.GetVector("_BaseColorLinear");
            Color expectedLinear = expectedSrgb.linear;
            return Mathf.Abs(actual.x - expectedLinear.r) <= 0.002f
                && Mathf.Abs(actual.y - expectedLinear.g) <= 0.002f
                && Mathf.Abs(actual.z - expectedLinear.b) <= 0.002f;
        }

        private static IEnumerable VerifyDynamicSaberColors(SaberManager sabers, Action<bool, object> report)
        {
            var left = SaberFeature.GetGameplayBlade(sabers.leftSaber);
            var right = SaberFeature.GetGameplayBlade(sabers.rightSaber);
            if (left == null || right == null)
            {
                report(false, new { error = "Missing gameplay SaberVisual." });
                yield break;
            }
            var colorManagerField = AccessTools.DeclaredField(typeof(SaberModelController), "_colorManager");
            var trailField = AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");
            var trailColorField = AccessTools.DeclaredField(typeof(SaberTrail), "_color");
            var colors = colorManagerField?.GetValue(left.Model) as ColorManager;
            var leftTrail = trailField?.GetValue(left.Model) as SaberTrail;
            var rightTrail = trailField?.GetValue(right.Model) as SaberTrail;
            if (colors == null || leftTrail == null || rightTrail == null || trailColorField == null)
            {
                report(false, new { error = "Missing ColorManager or SaberTrail." });
                yield break;
            }

            Color schemeLeft = new Color32(0x20, 0xE0, 0xFF, 0xFF);
            Color schemeRight = new Color32(0xFF, 0xB0, 0x20, 0xFF);
            colors.SetColorScheme(MakeColorScheme("HarnessDynamicScheme", schemeLeft, schemeRight));
            bool setSchemeOk = ColorMatches(left.PlayerColor, schemeLeft)
                && ColorMatches(right.PlayerColor, schemeRight)
                && BaseColorMatches(left, schemeLeft)
                && BaseColorMatches(right, schemeRight);

            Color initLeft = new Color32(0xE0, 0x50, 0xFF, 0xFF);
            Color initRight = new Color32(0x40, 0xE8, 0x90, 0xFF);
            colors.SetColorScheme(MakeColorScheme("HarnessDynamicInit", initLeft, initRight));
            left.Model.InitColor(SaberType.SaberA);
            right.Model.InitColor(SaberType.SaberB);
            bool initColorOk = ColorMatches(left.PlayerColor, initLeft)
                && ColorMatches(right.PlayerColor, initRight)
                && BaseColorMatches(left, initLeft)
                && BaseColorMatches(right, initRight);

            Color externalLeft = new Color32(0x30, 0xFF, 0x80, 0xFF);
            Color externalRight = new Color32(0xFF, 0x40, 0xC0, 0xFF);
            Color leftAlpha = (Color)trailColorField.GetValue(leftTrail);
            Color rightAlpha = (Color)trailColorField.GetValue(rightTrail);
            trailColorField.SetValue(leftTrail, new Color(externalLeft.r, externalLeft.g, externalLeft.b, leftAlpha.a));
            trailColorField.SetValue(rightTrail, new Color(externalRight.r, externalRight.g, externalRight.b, rightAlpha.a));
            yield return null;
            yield return null;
            bool trailSyncOk = ColorMatches(left.PlayerColor, externalLeft)
                && ColorMatches(right.PlayerColor, externalRight)
                && BaseColorMatches(left, externalLeft)
                && BaseColorMatches(right, externalRight);

            report(setSchemeOk && initColorOk && trailSyncOk, new
            {
                setSchemeOk,
                initColorOk,
                trailSyncOk,
                finalLeft = SaberShaders.FormatRgb(left.PlayerColor),
                finalRight = SaberShaders.FormatRgb(right.PlayerColor),
            });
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
