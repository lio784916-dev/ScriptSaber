using System;
using HarmonyLib;

namespace ScriptSaber.TestHarness.Observation
{
    internal sealed class GameplayPoseInput
    {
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

        internal void PatchEvents()
        {
            events = this;
            harmony.Patch(AccessTools.DeclaredMethod(typeof(SaberManager), "Update"),
                prefix: new HarmonyMethod(typeof(GameplayPoseInput), nameof(ApplyEvents)));
            if (left.Controller != null || right.Controller != null)
                harmony.Patch(AccessTools.DeclaredMethod(typeof(VRController), "Update"),
                    prefix: new HarmonyMethod(typeof(GameplayPoseInput), nameof(AllowEventTracking)));
        }

        internal void StopEvents() => events = null;
        internal void Unpatch() => harmony.UnpatchSelf();

        private static void ApplyEvents(SaberManager __instance) => events?.Apply(__instance);

        private void Apply(SaberManager manager)
        {
            if (sabers == manager)
                apply();
        }

        private static bool AllowEventTracking(VRController __instance) =>
            events?.left.Controller != __instance && events?.right.Controller != __instance;
    }
}
