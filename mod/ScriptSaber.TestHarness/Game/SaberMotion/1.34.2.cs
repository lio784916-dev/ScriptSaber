// Return world-space blade endpoints and movement history for rendering and hit detection.
using UnityEngine;

namespace ScriptSaber.TestHarness.Game
{
    internal static class SaberMotion
    {
        internal static Vector3 VisualBottom(Saber saber) => saber.saberBladeBottomPos;
        internal static Vector3 VisualTop(Saber saber) => saber.saberBladeTopPos;
        internal static SaberMovementData VisualMovement(Saber saber) => saber.movementData;
        internal static SaberMovementData LogicMovement(Saber saber) => saber.movementData;
    }
}
