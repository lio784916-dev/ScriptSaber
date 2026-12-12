using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using ScriptSaber.TestHarness.Execution.Contracts;
using UnityEngine;
using UnityEngine.SceneManagement;
using Zenject;

namespace ScriptSaber.TestHarness.Observation
{
    internal sealed class GameFlow
    {
        private const string SongName = "ScriptSaber Harness";
        private const string DefaultEnvironmentName = "DefaultEnvironment";
        private const string GameplaySceneName = "StandardGameplay";

        private readonly GameScenesManager scenes;
        private readonly CaseContext context;
        private DiContainer menuContainer = null!;
        private EnvironmentsListModel environments = null!;
        private EnvironmentInfoSO environment = null!;
        private string environmentName = DefaultEnvironmentName;
        private StandardLevelScenesTransitionSetupDataSO? setup;

        internal GameFlow(GameScenesManager scenes, CaseContext context)
        {
            this.scenes = scenes;
            this.context = context;
        }

        internal bool MenuRestored { get; private set; }

        internal void ResolveEnvironment(string? requestedEnvironment)
        {
            environmentName = requestedEnvironment ?? DefaultEnvironmentName;
            menuContainer = scenes.currentScenesContainer;
            environments = menuContainer.Resolve<EnvironmentsListModel>();
            environment = environments.environmentInfos.FirstOrDefault(info => info.serializedName == environmentName)
                ?? throw new InvalidDataException($"Unknown environment '{environmentName}'.");
        }

        internal IEnumerable LoadFixture(BeatmapDifficulty difficulty, Action<BeatmapLevel, BeatmapKey> ready)
        {
            var levels = menuContainer.Resolve<BeatmapLevelsModel>();
            BeatmapLevel? level = FindFixture(levels.GetAllPacks());
            if (level == null)
            {
                using var cancellation = new System.Threading.CancellationTokenSource();
                var reload = levels.ReloadCustomLevelPackCollectionAsync(cancellation.Token);
                while (!reload.IsCompleted && Time.realtimeSinceStartup < context.Deadline)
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

            ready(level, new BeatmapKey(level.levelID, characteristic, difficulty));
        }

        internal void StartSolo(MenuTransitionsHelper menuTransitions, BeatmapLevel level, BeatmapKey beatmapKey,
            GameplayModifiers modifiers, ColorScheme? playerOverride)
        {
            context.SetPhase("soloTransition");
            setup = null;
            var original = environments.GetEnvironmentInfoBySerializedName(
                level.GetEnvironmentName(beatmapKey.beatmapCharacteristic, beatmapKey.difficulty))
                ?? throw new InvalidDataException($"The fixture's {beatmapKey.difficulty} environment is unavailable.");
            OverrideEnvironmentSettings? environmentOverride = null;
            if (original != environment)
            {
                environmentOverride = new OverrideEnvironmentSettings { overrideEnvironments = true };
                environmentOverride.SetEnvironmentInfoForType(original.environmentType, environment);
            }
            context.WriteLog($"Starting {level.levelID} in {environmentName} using the game's Solo transition.");
            menuTransitions.StartStandardLevel(
                "Solo", beatmapKey, level, environmentOverride, playerOverride, false,
                level.GetColorScheme(beatmapKey.beatmapCharacteristic, beatmapKey.difficulty), modifiers, new PlayerSpecificSettings(), null, environments, "Menu",
                false, false, null, null, null, null, null);
        }

        internal IEnumerable WaitForSolo(BeatmapKey key, int? priorScene, Action<SoloGameplay> ready)
        {
            context.SetPhase(priorScene.HasValue ? "restartTransition" : "soloTransition");
            while (setup == null || scenes.isInTransition || SceneManager.GetSceneByName(GameplaySceneName).handle == priorScene)
            {
                if (Time.realtimeSinceStartup >= context.Deadline)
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

            context.SetPhase("capture");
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
                    context.WriteLog($"Using FPFC camera {camera.name} in scene {camera.gameObject.scene.name}.");
                    ready(new SoloGameplay(gameplay, levelSetup, sabers, camera, camera.GetComponent<MainEffectController>()));
                    yield break;
                }
                yield return null;
            }
            while (Time.realtimeSinceStartup < context.Deadline);

            string cameraDetails = string.Join(", ", cameras.Select(candidate =>
                $"{candidate.name} ({candidate.gameObject.scene.name}, enabled={candidate.isActiveAndEnabled}, "
                + $"stereo={candidate.stereoEnabled}, rendersToDisplay={candidate.targetTexture == null}, "
                + $"effect={candidate.GetComponent<MainEffectController>()?.isActiveAndEnabled})"));
            throw new InvalidOperationException("The active gameplay FPFC capture prerequisites were unavailable. "
                + $"Saber manager={sabers != null}, left={sabers?.leftSaber != null}, right={sabers?.rightSaber != null}, "
                + $"cameras=[{cameraDetails}].");
        }

        internal static void PauseSong(GameSongController song) => song.PauseSong();

        internal static IEnumerable HoldPause(float duration, Func<string, object?> tick)
        {
            float resumeAt = Time.realtimeSinceStartup + duration;
            while (Time.realtimeSinceStartup < resumeAt)
                yield return tick("paused clock");
        }

        internal static IEnumerable ResumeSong(GameSongController song, AudioTimeSyncController audio,
            float pausedAt, float elapsed, Func<string, object?> tick)
        {
            song.ResumeSong();
            while (audio.songTime - pausedAt < elapsed)
                yield return tick("song clock after resume");
        }

        internal static void SeekSong(GameSongController song, float time) => song.SeekTo(time);

        internal void RestartLevel()
        {
            setup = null;
            scenes.currentScenesContainer.Resolve<ILevelRestartController>().RestartLevel();
        }

        internal IEnumerator ReturnToMenu()
        {
            bool requestedReturn = false;
            while (!TryGetMenu(out _, out _))
            {
                if (Time.realtimeSinceStartup >= context.Deadline)
                    throw new TimeoutException("The game did not return to the initialized menu within the case deadline.");

                if (!requestedReturn && !scenes.isInTransition && SceneManager.GetSceneByName(GameplaySceneName).isLoaded)
                {
                    context.WriteLog("Returning from Solo gameplay through the game's menu transition.");
                    scenes.currentScenesContainer.Resolve<IReturnToMenuController>().ReturnToMenu();
                    requestedReturn = true;
                }

                yield return null;
            }

            MenuRestored = true;
            context.WriteLog("The initialized menu is ready for the next case.");
        }

        internal MenuTransitionsHelper GetRestoredMenuTransitions()
        {
            if (!TryGetMenu(out var menuScenes, out var transitions) || menuScenes != scenes)
                throw new InvalidOperationException("The Solo menu was unavailable after the Mod OFF trial.");
            return transitions;
        }

        internal static bool TryGetMenu(out GameScenesManager scenes, out MenuTransitionsHelper transitions)
        {
            scenes = UnityEngine.Object.FindObjectOfType<GameScenesManager>();
            transitions = UnityEngine.Object.FindObjectOfType<MenuTransitionsHelper>();
            var menu = UnityEngine.Object.FindObjectOfType<MainMenuViewController>();
            return scenes != null && !scenes.isInTransition && menu != null && menu.isActiveAndEnabled
                && menu.isActivated && !menu.isInTransition && transitions != null && transitions.isActiveAndEnabled
                && !SceneManager.GetSceneByName(GameplaySceneName).isLoaded;
        }

        internal void RecordTransition(GameScenesManager.SceneTransitionType type,
            ScenesTransitionSetupDataSO transition, DiContainer container)
        {
            if (transition is StandardLevelScenesTransitionSetupDataSO standard)
                setup = standard;
        }

        private static BeatmapLevel? FindFixture(IEnumerable<BeatmapLevelPack> packs) =>
            packs.SelectMany(pack => pack.AllBeatmapLevels())
                .Where(level => level.levelID.StartsWith(CustomLevelLoader.kCustomLevelPrefixId, StringComparison.Ordinal)
                    && string.Equals(level.songName, SongName, StringComparison.Ordinal))
                .GroupBy(level => level.levelID, StringComparer.Ordinal)
                .Select(matches => matches.First())
                .SingleOrDefault();
    }

    internal sealed class SoloGameplay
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
}
