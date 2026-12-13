// Select the bundled Standard map, resolve its environment and describe the actual Solo setup.
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UnityEngine;
using Zenject;

namespace ScriptSaber.TestHarness.Game
{
    internal sealed class SoloFixture
    {
        private const string SongName = "ScriptSaber Harness";

        private SoloFixture(BeatmapLevel level, BeatmapKey key)
        {
            Level = level;
            Key = key;
        }

        internal BeatmapLevel Level { get; }
        internal BeatmapKey Key { get; }
        internal string LevelId => Key.levelId;
        internal BeatmapCharacteristicSO Characteristic => Key.beatmapCharacteristic;
        internal BeatmapDifficulty Difficulty => Key.difficulty;

        internal SoloFixture WithDifficulty(BeatmapDifficulty difficulty) =>
            new SoloFixture(Level, new BeatmapKey(Level.levelID, Characteristic, difficulty));

        internal static IEnumerable Load(DiContainer menuContainer, BeatmapDifficulty difficulty,
            float deadline, Action<SoloFixture> ready)
        {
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

            ready(new SoloFixture(level, new BeatmapKey(level.levelID, characteristic, difficulty)));
        }

        private static BeatmapLevel? FindFixture(IEnumerable<BeatmapLevelPack> packs) =>
            packs.SelectMany(pack => pack.AllBeatmapLevels())
                .Where(level => level.levelID.StartsWith(CustomLevelLoader.kCustomLevelPrefixId, StringComparison.Ordinal)
                    && string.Equals(level.songName, SongName, StringComparison.Ordinal))
                .GroupBy(level => level.levelID, StringComparer.Ordinal)
                .Select(matches => matches.First())
                .SingleOrDefault();

        internal static SoloDescription DescribeLoaded(StandardLevelScenesTransitionSetupDataSO setup)
        {
            var key = setup.beatmapKey;
            var environment = setup.targetEnvironmentInfo;
            return new SoloDescription(setup.gameMode, key.levelId, setup.beatmapLevel.songName,
                key.beatmapCharacteristic, key.difficulty, environment.serializedName, environment.sceneInfo.sceneName);
        }

        internal sealed class Environment
        {
            private readonly EnvironmentInfoSO environment;
            internal EnvironmentsListModel Model { get; }

            internal Environment(DiContainer menu, string environmentName)
            {
                Model = menu.Resolve<EnvironmentsListModel>();
                environment = Model.environmentInfos.FirstOrDefault(info => info.serializedName == environmentName)
                    ?? throw new InvalidDataException($"Unknown environment '{environmentName}'.");
            }

            internal OverrideEnvironmentSettings? OverrideFor(SoloFixture fixture)
            {
                var original = Model.GetEnvironmentInfoBySerializedName(
                    fixture.Level.GetEnvironmentName(fixture.Characteristic, fixture.Difficulty))
                    ?? throw new InvalidDataException($"The fixture's {fixture.Difficulty} environment is unavailable.");
                if (original == environment)
                    return null;

                var settings = new OverrideEnvironmentSettings { overrideEnvironments = true };
                settings.SetEnvironmentInfoForType(original.environmentType, environment);
                return settings;
            }
        }
    }
}
