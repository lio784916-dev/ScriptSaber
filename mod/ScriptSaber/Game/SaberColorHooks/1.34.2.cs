// Resolve checks the hooked methods; Patch reports after a saber model is initialized, after its player color is set, and after the color scheme changes. Versions without color scheme changes never report the last one.
using System;
using System.Collections.Generic;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace ScriptSaber.Game
{
    internal static class SaberColorHooks
    {
        private static MethodInfo init = null!, setScheme = null!;
        private static Action<SaberModelController, Saber, ColorManager> onModel = null!;
        private static Action<SaberModelController, SaberType, ColorManager> onColor = null!;
        private static Action<ColorManager> onScheme = null!;

        internal static void Resolve(List<string> missing)
        {
            init = GameMembers.Method(typeof(SaberModelController), nameof(SaberModelController.Init), missing,
                typeof(Transform), typeof(Saber));
            setScheme = GameMembers.Method(typeof(ColorManager), nameof(ColorManager.SetColorScheme),
                missing, typeof(ColorScheme));
        }

        internal static void Patch(Harmony harmony, Action<SaberModelController, Saber, ColorManager> modelInitialized,
            Action<SaberModelController, SaberType, ColorManager> colorInitialized, Action<ColorManager> schemeChanged)
        {
            onModel = modelInitialized;
            onColor = colorInitialized;
            onScheme = schemeChanged;
            harmony.Patch(init, postfix: new HarmonyMethod(typeof(SaberColorHooks), nameof(AfterModel)));
            harmony.Patch(setScheme, postfix: new HarmonyMethod(typeof(SaberColorHooks), nameof(AfterScheme)));
        }

        private static void AfterModel(SaberModelController __instance, Saber __1)
        {
            var colors = GameMembers.Colors(__instance);
            onColor(__instance, __1.saberType, colors);
            onModel(__instance, __1, colors);
            HandheldTrail.Capture();
        }

        private static void AfterScheme(ColorManager __instance) => onScheme(__instance);
    }
}
