// Start Solo with the selected map, environment, gameplay modifiers and optional player colors.
namespace ScriptSaber.TestHarness.Game
{
    internal static class SoloStart
    {
        internal static void Start(MenuTransitionsHelper menuTransitions, SoloFixture fixture, SoloFixture.Environment environment,
            OverrideEnvironmentSettings? environmentOverride, GameplayModifiers modifiers, ColorScheme? playerOverride)
        {
            menuTransitions.StartStandardLevel(
                "Solo", fixture.Key, fixture.Level, environmentOverride, playerOverride, false,
                fixture.Level.GetColorScheme(fixture.Characteristic, fixture.Difficulty), modifiers,
                new PlayerSpecificSettings(), null, environment.Model, "Menu",
                false, false, null, null, null, null, null);
        }
    }
}
