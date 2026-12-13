// Start Solo with the selected map, environment, gameplay modifiers and optional player colors.
namespace ScriptSaber.TestHarness.Game
{
    internal static class SoloStart
    {
        internal static void Start(MenuTransitionsHelper menuTransitions, SoloFixture fixture, SoloFixture.Environment environment,
            OverrideEnvironmentSettings? environmentOverride, GameplayModifiers modifiers, ColorScheme? playerOverride)
        {
            menuTransitions.StartStandardLevel(
                "Solo", fixture.Map, fixture.Preview, environmentOverride, playerOverride,
                fixture.MapColor, modifiers,
                new PlayerSpecificSettings(), null, "Menu",
                false, false, null, null, null, null, null);
        }
    }
}
