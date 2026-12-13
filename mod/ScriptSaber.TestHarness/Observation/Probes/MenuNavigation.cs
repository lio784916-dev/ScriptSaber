using System;
using System.Collections;
using System.IO;
using System.Linq;
using BeatSaberMarkupLanguage.Components;
using HarmonyLib;
using HMUI;
using UnityEngine;
using UnityEngine.UI;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Observation.Probes
{
    internal static class MenuNavigation
    {
        internal static IEnumerable EnterSolo(float deadline,
            Action<GameplaySetupViewController, SoloFreePlayFlowCoordinator> ready)
        {
            var solo = (Button)AccessTools.Field(typeof(MainMenuViewController), "_soloButton").GetValue(MainMenu());
            solo.onClick.Invoke();
            GameplaySetupViewController setup;
            SoloFreePlayFlowCoordinator flow;
            do
            {
                CheckDeadline(deadline, "the Solo selection transition");
                yield return null;
                setup = Object.FindObjectOfType<GameplaySetupViewController>();
                flow = Object.FindObjectOfType<SoloFreePlayFlowCoordinator>();
            } while (setup == null || !setup.isActivated || !setup.canvasGroup.interactable || flow == null || flow.isInTransition);
            ready(setup, flow);
        }

        internal static IEnumerable ExitSolo(float deadline, SoloFreePlayFlowCoordinator soloFlow,
            GameplaySetupViewController setup, Tab mods, MainMenuViewController mainMenu,
            Func<Component, IEnumerable> click, Action? afterModsClosed = null)
        {
            foreach (object? step in click(mods.Selector.TextSegmentedControl.cells[0])) yield return step;
            afterModsClosed?.Invoke();
            AccessTools.DeclaredMethod(typeof(SinglePlayerLevelSelectionFlowCoordinator), "BackButtonWasPressed")
                .Invoke(soloFlow, new object[] { setup });
            while (soloFlow.isActivated || soloFlow.isInTransition || !mainMenu.isActiveAndEnabled)
            {
                CheckDeadline(deadline, "return from Solo selection");
                yield return null;
            }
        }

        internal static MainMenuViewController MainMenu() => Object.FindObjectOfType<MainMenuViewController>()
            ?? throw new InvalidDataException("The native main menu is unavailable.");

        internal static SegmentedControlCell Cell(Tab tab)
        {
            var tabs = (IEnumerable)AccessTools.Field(typeof(TabSelector), "tabs").GetValue(tab.Selector);
            int index = Array.IndexOf(tabs.Cast<Tab>().Where(t => t.IsVisible).ToArray(), tab);
            return tab.Selector.TextSegmentedControl.cells[index];
        }

        internal static Vector3 CanvasPoint(Component control, float offset = 0f)
        {
            var rect = (RectTransform)control.transform;
            Canvas canvas = rect.GetComponentInParent<Canvas>();
            Transform root = canvas.rootCanvas.transform;
            var point = root.InverseTransformPoint(rect.TransformPoint(rect.rect.center + Vector2.right * (offset * rect.rect.width)));
            var settings = new CurvedCanvasSettingsHelper().GetCurvedCanvasSettings(canvas);
            return root.TransformPoint(settings == null ? point : settings.TransformPointFromCanvasTo3D(point));
        }

        internal static Camera MenuCamera() => Camera.main ?? Object.FindObjectsOfType<Camera>().First(candidate =>
            candidate.isActiveAndEnabled && candidate.targetTexture == null && !candidate.stereoEnabled);

        internal static void CheckDeadline(float deadline, string step)
        {
            if (Time.realtimeSinceStartup >= deadline) throw new TimeoutException($"Could not observe {step}.");
        }
    }
}
