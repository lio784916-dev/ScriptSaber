// IsEnabled reports whether the game accepted the FPFC option.
using BeatSaber.Init;
using BGLib.DotnetExtension.CommandLine;
using Zenject;

namespace ScriptSaber.TestHarness.Game
{
    internal static class Fpfc
    {
        internal static bool IsEnabled(DiContainer container) =>
            container.Resolve<CommandLineParserResult>().Contains(BSAppInit.kFPFCOption);
    }
}
