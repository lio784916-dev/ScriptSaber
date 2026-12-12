using System;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace ScriptSaber.TestHarness.Observation
{
    internal sealed class GameplayPoseInput
    {
        // Use distinct patch methods so each Harmony owner retains its own registration and callback.
        private static GameplayPoseInput? motion;
        private static GameplayPoseInput? events;
        private readonly Harmony harmony;
        private readonly SaberManager sabers;
        private readonly ControlledSaber left;
        private readonly ControlledSaber right;
        private readonly Action apply;

        internal GameplayPoseInput(Harmony harmony, SaberManager sabers, ControlledSaber left, ControlledSaber right,
            Action apply)
        {
            this.harmony = harmony;
            this.sabers = sabers;
            this.left = left;
            this.right = right;
            this.apply = apply;
        }

        internal void PatchMotion(HarmonyMethod recordUpdate)
        {
            motion = this;
            harmony.Patch(UpdateMethod<SaberManager>(),
                prefix: new HarmonyMethod(typeof(GameplayPoseInput), nameof(ApplyMotion)), postfix: recordUpdate);
            if (left.Controller != null || right.Controller != null)
                harmony.Patch(UpdateMethod<VRController>(),
                    prefix: new HarmonyMethod(typeof(GameplayPoseInput), nameof(AllowMotionTracking)));
        }

        internal void PatchEvents()
        {
            events = this;
            harmony.Patch(AccessTools.DeclaredMethod(typeof(SaberManager), "Update"),
                prefix: new HarmonyMethod(typeof(GameplayPoseInput), nameof(ApplyEvents)));
            if (left.Controller != null || right.Controller != null)
                harmony.Patch(AccessTools.DeclaredMethod(typeof(VRController), "Update"),
                    prefix: new HarmonyMethod(typeof(GameplayPoseInput), nameof(AllowEventTracking)));
        }

        internal void StopMotion() => motion = null;
        internal void StopEvents() => events = null;
        internal void Unpatch() => harmony.UnpatchSelf();

        private static void ApplyMotion(SaberManager __instance) => motion?.Apply(__instance);
        private static void ApplyEvents(SaberManager __instance) => events?.Apply(__instance);

        private void Apply(SaberManager manager)
        {
            if (sabers == manager)
                apply();
        }

        private static bool AllowMotionTracking(VRController __instance) =>
            motion?.left.Controller != __instance && motion?.right.Controller != __instance;

        private static bool AllowEventTracking(VRController __instance) =>
            events?.left.Controller != __instance && events?.right.Controller != __instance;

        private static MethodInfo UpdateMethod<T>() where T : MonoBehaviour =>
            AccessTools.DeclaredMethod(typeof(T), "Update", Type.EmptyTypes)
            ?? throw new MissingMethodException(typeof(T).Name, "Update");
    }
}
