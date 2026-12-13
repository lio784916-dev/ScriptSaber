using System.Collections.Generic;

namespace ScriptSaber.Game
{
    internal static class GameCheck
    {
        internal static IReadOnlyList<string> Run()
        {
            var missing = new List<string>();
            GameMembers.Resolve(missing);
            SaberColorHooks.Resolve(missing);
            return missing;
        }
    }
}
