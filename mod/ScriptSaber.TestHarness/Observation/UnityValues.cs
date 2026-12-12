using UnityEngine;

namespace ScriptSaber.TestHarness.Observation
{
    internal static class UnityValues
    {
        internal static bool Finite(Vector3 value) => Finite(value.x) && Finite(value.y) && Finite(value.z);
        internal static bool Finite(float value) => !float.IsNaN(value) && !float.IsInfinity(value);
        internal static float[] Components(Vector3 value) => new[] { value.x, value.y, value.z };

        internal static float[]? Rgba(Color? color) => color is Color value
            && Finite(value.r) && Finite(value.g) && Finite(value.b) && Finite(value.a)
            ? new[] { value.r, value.g, value.b, value.a } : null;
    }
}
