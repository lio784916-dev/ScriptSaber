// Return world-space blade endpoints and movement history for rendering and hit detection.
using UnityEngine;

namespace ScriptSaber.TestHarness.Game
{
    internal static class SaberMotion
    {
        internal static Vector3 VisualBottom(Saber saber) => saber.saberBladeBottomPosForVisualEffects;
        internal static Vector3 VisualTop(Saber saber) => saber.saberBladeTopPosForVisualEffects;
        internal static SaberMovementData VisualMovement(Saber saber) => saber.movementDataForVisualEffects;
        internal static Vector3 LogicBottom(Saber saber) => saber.saberBladeBottomPosForLogic;
        internal static Vector3 LogicTop(Saber saber) => saber.saberBladeTopPosForLogic;
        internal static SaberMovementData LogicMovement(Saber saber) => saber.movementDataForLogic;
    }
}
