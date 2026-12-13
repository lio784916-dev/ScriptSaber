using UnityEngine;

namespace ScriptSaber.TestHarness.Observation.Probes
{
    internal static class SaberSweepPose
    {
        internal static Pose At(float side, float phase)
        {
            float sweep = 2f * phase - 1f;
            var position = new Vector3(side * (0.47f + 0.15f * sweep),
                1.05f + 0.11f * Mathf.Cos(Mathf.PI * phase), 0.12f + 0.19f * phase);
            var direction = new Vector3(side * (0.18f + 0.78f * sweep),
                0.92f - 0.22f * Mathf.Abs(sweep), 0.32f + 0.28f * sweep);
            return new Pose(position, Quaternion.LookRotation(direction));
        }
    }
}
