using System;
using System.Collections;
using System.IO;
using HarmonyLib;
using UnityEngine;
using UnityEngine.EventSystems;
using VRUIControls;

namespace ScriptSaber.TestHarness.Observation.Probes
{
    internal sealed class MenuInput
    {
        private static MenuInput? active;
        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.ViewerInput");
        private Action<VRPointer, PointerEventData>? observeRay;
        private Vector3 position;
        private Quaternion rotation;
        private bool down;
        private float scroll;

        internal static bool IsActive => active != null;
        internal GameObject? Target { get; set; }
        internal VRController? Controller { get; private set; }
        internal Vector3 Aim { get; set; }
        internal Vector2 StickAxis { get; set; }

        internal void Activate(Action<VRPointer, PointerEventData> rayObserver)
        {
            observeRay = rayObserver;
            active = this;
        }

        internal void Patch()
        {
            harmony.Patch(AccessTools.DeclaredMethod(typeof(VRInputModule), nameof(VRInputModule.Process)),
                prefix: new HarmonyMethod(typeof(MenuInput), nameof(AimController)),
                postfix: new HarmonyMethod(typeof(MenuInput), nameof(RestoreAim)));
            harmony.Patch(AccessTools.PropertyGetter(typeof(VRController), nameof(VRController.triggerValue)),
                postfix: new HarmonyMethod(typeof(MenuInput), nameof(Trigger)));
            harmony.Patch(AccessTools.DeclaredMethod(typeof(VRInputModule), "GetMousePointerEventData"),
                postfix: new HarmonyMethod(typeof(MenuInput), nameof(ScrollInput)));
            harmony.Patch(AccessTools.DeclaredMethod(typeof(VRPointer), nameof(VRPointer.Process)),
                postfix: new HarmonyMethod(typeof(MenuInput), nameof(ObserveRay)));
        }

        internal void Unpatch() => harmony.UnpatchSelf();

        internal void Deactivate()
        {
            active = null;
            observeRay = null;
        }

        internal IEnumerable Click(Func<Vector3>? drag)
        {
            yield return null;
            down = true;
            yield return null;
            if (drag != null)
            {
                Aim = drag();
                yield return null;
                yield return null;
            }
            down = false;
            yield return null;
            yield return null;
            Target = null;
        }

        internal IEnumerable Scroll(GameObject target, Func<Vector3> aim, float delta, Action beforeScroll)
        {
            Target = target;
            Aim = aim();
            yield return null;
            yield return null;
            beforeScroll();
            scroll = delta;
            yield return null;
            scroll = 0f;
            yield return null;
            Target = null;
        }

        internal IEnumerable ClickNative(Component control, Func<int> hits, Func<string> lastRay)
        {
            Target = control.gameObject;
            int before = hits();
            foreach (float offset in new[] { 0f, -0.25f, 0.25f })
            {
                Aim = MenuNavigation.CanvasPoint(control, offset);
                yield return null;
                yield return null;
                if (hits() != before) break;
            }
            if (hits() == before)
                throw new InvalidDataException($"The native laser missed {control.name} at {Aim}, {((RectTransform)control.transform).rect}, {lastRay()}.");
            down = true;
            yield return null;
            down = false;
            yield return null;
            Target = null;
            yield return null;
            yield return null;
        }

        private static void AimController(VRInputModule __instance)
        {
            if (active?.Target == null) return;
            VRController selected = __instance.vrPointer.lastSelectedVrController;
            if (selected == null || selected.viewAnchorTransform == null) return;
            active.Controller = selected;
            Transform anchor = selected.viewAnchorTransform;
            active.position = anchor.position;
            active.rotation = anchor.rotation;
            anchor.rotation = Quaternion.LookRotation(active.Aim - anchor.position);
        }

        private static void RestoreAim() => active?.RestoreController();

        internal void RestoreController()
        {
            if (Controller == null) return;
            Controller.viewAnchorTransform.SetPositionAndRotation(position, rotation);
            Controller = null;
        }

        private static void Trigger(VRController __instance, ref float __result)
        {
            if (active?.Controller == __instance) __result = active.down ? 1f : 0f;
        }

        internal Vector2 ReadStick(VRController selected, Func<VRController, Vector2> readStick) =>
            selected == Controller ? StickAxis : readStick(selected);

        private static void ScrollInput(object __result)
        {
            if (active?.Controller == null || active.scroll == 0f) return;
            object button = AccessTools.Method(__result.GetType(), "GetButtonState").Invoke(__result,
                new object[] { PointerEventData.InputButton.Left });
            object state = AccessTools.Property(button.GetType(), "eventData").GetValue(button);
            var data = (PointerEventData)AccessTools.Field(state.GetType(), "buttonData").GetValue(state);
            data.scrollDelta = new Vector2(0f, active.scroll);
        }

        private static void ObserveRay(VRPointer __instance, PointerEventData __0) =>
            active?.observeRay?.Invoke(__instance, __0);
    }
}
