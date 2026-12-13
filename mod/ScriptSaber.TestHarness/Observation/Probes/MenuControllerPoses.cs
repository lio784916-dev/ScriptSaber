using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace ScriptSaber.TestHarness.Observation.Probes
{
    internal sealed class MenuControllerPoses
    {
        private static MenuControllerPoses? active;
        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.HandheldMotion");
        private readonly VRController[] controllers;
        private readonly Pose[] originals;
        private readonly Action<int> applyTracking;
        private readonly Action applyAfterFpfc;

        internal MenuControllerPoses(VRController[] controllers, Action<int> applyTracking, Action applyAfterFpfc)
        {
            this.controllers = controllers;
            this.applyTracking = applyTracking;
            this.applyAfterFpfc = applyAfterFpfc;
            originals = controllers.Select(controller => TransformPose.Local(controller.transform)).ToArray();
        }

        internal void PatchTracking()
        {
            active = this;
            harmony.Patch(AccessTools.DeclaredMethod(typeof(VRController), "Update"),
                postfix: new HarmonyMethod(typeof(MenuControllerPoses), nameof(ApplyTracking)));
        }

        internal void PatchAfterFpfc() =>
            harmony.Patch(AccessTools.DeclaredMethod(typeof(FirstPersonFlyingController), "Update"),
                postfix: new HarmonyMethod(typeof(MenuControllerPoses), nameof(ApplyAfterFpfc)));

        internal void Apply(int index, Pose target)
        {
            var controller = controllers[index];
            Transform anchor = controller.viewAnchorTransform;
            TransformPose.ApplyToAnchor(controller.transform, anchor, target);
        }

        internal void Restore()
        {
            for (int index = 0; index < controllers.Length; index++)
                if (controllers[index] != null)
                    TransformPose.RestoreLocal(controllers[index].transform, originals[index]);
        }

        internal void Unpatch()
        {
            harmony.UnpatchSelf();
            active = null;
        }

        private static void ApplyTracking(VRController __instance)
        {
            if (active == null) return;
            int index = Array.IndexOf(active.controllers, __instance);
            if (index >= 0) active.applyTracking(index);
        }

        private static void ApplyAfterFpfc() => active?.applyAfterFpfc();
    }
}
