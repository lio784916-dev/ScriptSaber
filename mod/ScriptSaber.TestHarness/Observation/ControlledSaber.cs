using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace ScriptSaber.TestHarness.Observation
{
    internal sealed class ControlledSaber
    {
        private readonly Pose original;
        private readonly SaberModelContainer? modelContainer;

        internal ControlledSaber(Saber saber, SaberModelContainer[] containers)
        {
            Saber = saber;
            for (Transform current = saber.transform; current != null; current = current.parent)
            {
                Controller = current.GetComponent<VRController>();
                if (Controller != null)
                    break;
            }
            InputTransform = Controller != null ? Controller.transform : saber.transform;
            original = TransformPose.Local(InputTransform);
            var sourceSaber = AccessTools.DeclaredField(typeof(SaberModelContainer), "_saber")
                ?? throw new MissingFieldException(nameof(SaberModelContainer), "_saber");
            modelContainer = containers.SingleOrDefault(container => sourceSaber.GetValue(container) as Saber == saber);
        }

        internal Saber Saber { get; }
        internal VRController? Controller { get; }
        internal Transform InputTransform { get; }
        internal Pose Target { get; private set; }
        internal SaberModelController? StockModel => modelContainer != null
            ? modelContainer.GetComponentInChildren<SaberModelController>(true)
            : null;

        internal void Apply(Pose targetPose)
        {
            Target = targetPose;
            TransformPose.ApplyToAnchor(InputTransform, Saber.transform, targetPose);
        }

        internal void Restore() => TransformPose.RestoreLocal(InputTransform, original);
    }
}
