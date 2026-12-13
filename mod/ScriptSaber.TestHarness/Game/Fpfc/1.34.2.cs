using System.Linq;
using UnityEngine;
using Zenject;

namespace ScriptSaber.TestHarness.Game
{
    internal static class Fpfc
    {
        internal static bool IsEnabled(DiContainer container) =>
            Object.FindObjectsOfType<FirstPersonFlyingController>().Any(controller => controller.isActiveAndEnabled);
    }
}
