using System;
using System.Collections;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using UnityEngine;
using Zenject;

namespace ScriptSaber.TestHarness.Game
{
    internal sealed class SoloFixture
    {
        private const string SongName = "ScriptSaber Harness";

        private SoloFixture(IPreviewBeatmapLevel preview, IDifficultyBeatmap map)
        {
            Preview = preview;
            Map = map;
        }

        internal IPreviewBeatmapLevel Preview { get; }
        internal IDifficultyBeatmap Map { get; }
        internal string LevelId => Preview.levelID;
        internal BeatmapCharacteristicSO Characteristic => Map.parentDifficultyBeatmapSet.beatmapCharacteristic;
        internal BeatmapDifficulty Difficulty => Map.difficulty;
        internal ColorScheme? MapColor =>
            Map.level is CustomBeatmapLevel custom && Map is CustomDifficultyBeatmap difficulty
                ? custom.GetBeatmapLevelColorScheme(difficulty.beatmapColorSchemeIdx)
                : null;

        internal static IEnumerable Load(DiContainer menuContainer, BeatmapDifficulty difficulty,
            float deadline, Action<SoloFixture> ready)
        {
            var levels = menuContainer.Resolve<BeatmapLevelsModel>();
            using var cancellation = new CancellationTokenSource();
            var preview = FindFixture(levels.allLoadedBeatmapLevelPackCollection);
            if (preview == null)
            {
                var reload = levels.ReloadCustomLevelPackCollectionAsync(cancellation.Token);
                foreach (var step in WaitFor(reload, "the local custom levels"))
                    yield return step;
                preview = FindFixture(reload.GetAwaiter().GetResult());
            }
            if (preview == null)
                throw new InvalidDataException($"Could not find the custom level '{SongName}'.");

            var load = levels.GetBeatmapLevelAsync(preview.levelID, cancellation.Token);
            foreach (var step in WaitFor(load, "the fixture"))
                yield return step;
            var result = load.GetAwaiter().GetResult();
            if (result.isError || result.beatmapLevel == null)
                throw new InvalidDataException($"Could not load the custom level '{SongName}'.");

            var map = result.beatmapLevel.beatmapLevelData.difficultyBeatmapSets
                .SingleOrDefault(set => set.beatmapCharacteristic.serializedName == "Standard")?
                .difficultyBeatmaps.SingleOrDefault(candidate => candidate.difficulty == difficulty)
                ?? throw new InvalidDataException($"The fixture must provide Standard {difficulty}.");
            ready(new SoloFixture(preview, map));

            IEnumerable WaitFor(Task task, string subject)
            {
                try
                {
                    while (true)
                    {
                        if (Time.realtimeSinceStartup >= deadline)
                            throw new TimeoutException($"The game did not load {subject}.");
                        if (task.IsCompleted)
                            yield break;
                        yield return null;
                    }
                }
                finally
                {
                    if (!task.IsCompleted)
                        cancellation.Cancel();
                }
            }
        }

        private static IPreviewBeatmapLevel? FindFixture(IBeatmapLevelPackCollection? collection) =>
            collection?.beatmapLevelPacks.SelectMany(pack => pack.beatmapLevelCollection.beatmapLevels)
                .Where(level => level.levelID.StartsWith(CustomLevelLoader.kCustomLevelPrefixId, StringComparison.Ordinal)
                    && string.Equals(level.songName, SongName, StringComparison.Ordinal))
                .GroupBy(level => level.levelID, StringComparer.Ordinal)
                .Select(matches => matches.First())
                .SingleOrDefault();

        internal static SoloDescription DescribeLoaded(StandardLevelScenesTransitionSetupDataSO setup)
        {
            var map = setup.difficultyBeatmap;
            var environment = setup.environmentInfo;
            return new SoloDescription(setup.gameMode, map.level.levelID, map.level.songName,
                map.parentDifficultyBeatmapSet.beatmapCharacteristic, map.difficulty,
                environment.serializedName, environment.sceneInfo.sceneName);
        }

        internal sealed class Environment
        {
            private readonly string name;

            internal Environment(DiContainer menu, string environmentName) => name = environmentName;

            internal OverrideEnvironmentSettings? OverrideFor(SoloFixture fixture)
            {
                var original = BeatmapEnvironmentHelper.GetEnvironmentInfo(fixture.Map)
                    ?? throw new InvalidDataException($"The fixture's {fixture.Difficulty} environment is unavailable.");
                if (original.serializedName == name)
                    return null;

                var environment = Resources.FindObjectsOfTypeAll<EnvironmentsListSO>()
                    .SelectMany(list => list.environmentInfos)
                    .Where(info => info.serializedName == name).Distinct().SingleOrDefault()
                    ?? throw new InvalidDataException($"Unknown environment '{name}'.");
                var settings = new OverrideEnvironmentSettings { overrideEnvironments = true };
                settings.SetEnvironmentInfoForType(original.environmentType, environment);
                return settings;
            }
        }
    }
}
