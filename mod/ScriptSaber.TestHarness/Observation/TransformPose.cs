using UnityEngine;

namespace ScriptSaber.TestHarness.Observation
{
    internal static class TransformPose
    {
        internal static Pose Local(Transform transform) => new Pose(transform.localPosition, transform.localRotation);

        internal static void RestoreLocal(Transform? transform, Pose original)
        {
            if (transform != null)
            {
                transform.localPosition = original.position;
                transform.localRotation = original.rotation;
            }
        }

        internal static void ApplyToAnchor(Transform input, Transform anchor, Pose target)
        {
            // Preserve the existing world-space offset between the input transform and its anchor.
            Quaternion rotation = target.rotation * Quaternion.Inverse(anchor.rotation);
            input.SetPositionAndRotation(target.position + rotation * (input.position - anchor.position),
                rotation * input.rotation);
        }
    }
}
