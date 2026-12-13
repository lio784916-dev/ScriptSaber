// Start Solo with the selected map, environment, gameplay modifiers and optional player colors.
namespace ScriptSaber.TestHarness.Game
{
    internal static class SoloStart
    {
        internal static void Start(MenuTransitionsHelper menuTransitions, SoloFixture fixture, SoloFixture.Environment environment,
            OverrideEnvironmentSettings? environmentOverride, GameplayModifiers modifiers, ColorScheme? playerOverride)
        {
            var map = fixture.Map;
            var mapColor = map.level is CustomBeatmapLevel custom && map is CustomDifficultyBeatmap difficulty
                ? custom.GetBeatmapLevelColorScheme(difficulty.beatmapColorSchemeIdx)
                : null;
            menuTransitions.StartStandardLevel(
                "Solo", map, fixture.Preview, environmentOverride, playerOverride,
                mapColor, modifiers,
                new PlayerSpecificSettings(), null, "Menu",
                false, false, null, null, null, null, null);
        }
    }
}
