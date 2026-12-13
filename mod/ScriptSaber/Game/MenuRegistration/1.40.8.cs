// Between Start and Stop, calls the callback whenever the menu button and Solo tab must be registered; Buttons and Setup return the current registries.
using System;
using BeatSaberMarkupLanguage.GameplaySetup;
using BeatSaberMarkupLanguage.MenuButtons;
using BeatSaberMarkupLanguage.Util;

namespace ScriptSaber.Game
{
    internal static class MenuRegistration
    {
        internal static void Start(Action register) => MainMenuAwaiter.MainMenuInitializing += register;
        internal static void Stop(Action register) => MainMenuAwaiter.MainMenuInitializing -= register;
        internal static MenuButtons Buttons() => MenuButtons.Instance;
        internal static GameplaySetup Setup() => GameplaySetup.Instance;
    }
}
