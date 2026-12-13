// BladeBottom and BladeTop return the world positions of the blade base and tip; Movement returns the per-frame movement history used for visuals.
using UnityEngine;

namespace ScriptSaber.Game
{
    internal static class SaberMotion
    {
        internal static Vector3 BladeBottom(Saber saber) => saber.saberBladeBottomPosForVisualEffects;
        internal static Vector3 BladeTop(Saber saber) => saber.saberBladeTopPosForVisualEffects;
        internal static IBladeMovementData Movement(Saber saber) => saber.movementDataForVisualEffects;
    }
}
