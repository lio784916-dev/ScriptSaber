namespace ScriptSaber.TestHarness.Game
{
    internal sealed class SoloDescription
    {
        internal SoloDescription(string mode, string levelId, string songName, BeatmapCharacteristicSO characteristic,
            BeatmapDifficulty difficulty, string environmentName, string environmentScene)
        {
            Mode = mode;
            LevelId = levelId;
            SongName = songName;
            Characteristic = characteristic;
            Difficulty = difficulty;
            EnvironmentName = environmentName;
            EnvironmentScene = environmentScene;
        }

        internal string Mode { get; }
        internal string LevelId { get; }
        internal string SongName { get; }
        internal BeatmapCharacteristicSO Characteristic { get; }
        internal BeatmapDifficulty Difficulty { get; }
        internal string EnvironmentName { get; }
        internal string EnvironmentScene { get; }
    }
}
