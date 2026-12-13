using System;
using System.Collections;
using System.Linq;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Game;
using UnityEngine;
using UnityEngine.SceneManagement;
using Zenject;

namespace ScriptSaber.TestHarness.Observation
{
    internal sealed class GameFlow
    {
        private const string DefaultEnvironmentName = "DefaultEnvironment";
        private const string GameplaySceneName = "StandardGameplay";

        private readonly GameScenesManager scenes;
        private readonly CaseContext context;
        private DiContainer menuContainer = null!;
        private SoloFixture.Environment environment = null!;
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
            environment = new SoloFixture.Environment(menuContainer, environmentName);
        }

        internal IEnumerable LoadFixture(BeatmapDifficulty difficulty, Action<SoloFixture> ready) =>
            SoloFixture.Load(menuContainer, difficulty, context.Deadline, ready);

        internal void StartSolo(MenuTransitionsHelper menuTransitions, SoloFixture fixture,
            GameplayModifiers modifiers, ColorScheme? playerOverride)
        {
            context.SetPhase("soloTransition");
            setup = null;
            var environmentOverride = environment.OverrideFor(fixture);
            context.WriteLog($"Starting {fixture.LevelId} in {environmentName} using the game's Solo transition.");
            SoloStart.Start(menuTransitions, fixture, environment, environmentOverride, modifiers, playerOverride);
        }

        internal IEnumerable WaitForSolo(SoloFixture fixture, int? priorScene, Action<SoloGameplay> ready)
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
            var loaded = SoloFixture.DescribeLoaded(levelSetup);
            if (!gameplay.IsValid() || !gameplay.isLoaded || loaded.Mode != "Solo"
                || loaded.LevelId != fixture.LevelId || loaded.Characteristic != fixture.Characteristic
                || loaded.Difficulty != fixture.Difficulty || loaded.EnvironmentName != environmentName
                || !SceneManager.GetSceneByName(loaded.EnvironmentScene).isLoaded)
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
                    ready(new SoloGameplay(gameplay, levelSetup, loaded, sabers, camera, camera.GetComponent<MainEffectController>()));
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

        internal void RecordTransition(ScenesTransitionSetupDataSO transition, DiContainer container)
        {
            if (transition is StandardLevelScenesTransitionSetupDataSO standard)
                setup = standard;
        }
    }

    internal sealed class SoloGameplay
    {
        internal SoloGameplay(Scene scene, StandardLevelScenesTransitionSetupDataSO setup,
            SoloDescription description, SaberManager sabers, Camera camera, MainEffectController effect)
        {
            Scene = scene;
            Setup = setup;
            Description = description;
            Sabers = sabers;
            Camera = camera;
            CameraName = camera.name;
            Effect = effect;
        }

        internal Scene Scene { get; }
        internal StandardLevelScenesTransitionSetupDataSO Setup { get; }
        internal SoloDescription Description { get; }
        internal SaberManager Sabers { get; }
        internal Camera Camera { get; }
        internal string CameraName { get; }
        internal MainEffectController Effect { get; }
    }
}
