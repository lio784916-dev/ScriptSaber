// Anchor returns the transform this game version uses as the origin of the menu laser.
using UnityEngine;
using VRUIControls;

namespace ScriptSaber.Game
{
    internal static class HandheldAnchor
    {
        internal static Transform Anchor(VRController controller) => controller.viewAnchorTransform;
    }
}
