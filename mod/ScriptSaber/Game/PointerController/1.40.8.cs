// Active returns the controller that currently drives the laser and UI input, or null when none is selected.
using VRUIControls;

namespace ScriptSaber.Game
{
    internal static class PointerController
    {
        internal static VRController? Active(VRPointer pointer) => pointer.lastSelectedVrController;
    }
}
