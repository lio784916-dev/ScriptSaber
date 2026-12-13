// Between Start and Stop, calls the callback whenever the menu button and Solo tab must be registered; Buttons and Setup return the current registries.
using System;
using BeatSaberMarkupLanguage.GameplaySetup;
using BeatSaberMarkupLanguage.MenuButtons;

namespace ScriptSaber.Game
{
    internal static class MenuRegistration
    {
        internal static void Start(Action register) => register();
        internal static void Stop(Action register) { }
        internal static MenuButtons Buttons() => MenuButtons.instance;
        internal static GameplaySetup Setup() => GameplaySetup.instance;
    }
}
