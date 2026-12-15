// Patch isolates HMLib.FileHelpers JSON storage calls to the harness persistent data directory.
using System;
using System.Reflection;
using HarmonyLib;

namespace ScriptSaber.TestHarness.Game
{
    internal static class PersistentDataStorage
    {
        private static readonly (string Name, Type[] Parameters, string Prefix)[] RequiredMethods =
        {
            ("SaveToJSONFile", new[] { typeof(object), typeof(string), typeof(bool) }, nameof(RewriteArg1)),
            ("SaveToJSONFile", new[] { typeof(object), typeof(string), typeof(string), typeof(string) }, nameof(RewriteArgs123)),
            ("LoadJSONFile", new[] { typeof(string), typeof(string) }, nameof(RewriteArgs01)),
        };

        private static Func<string, string>? rewrite;

        internal static bool Patch(Harmony harmony, string isolatedDirectory, Func<string, string> rewritePath, out string kind)
        {
            kind = "FileHelpers";
            rewrite = rewritePath;
            Type? type = AccessTools.TypeByName("FileHelpers")
                ?? Assembly.Load("HMLib").GetType("FileHelpers", throwOnError: false);
            if (type == null)
                return false;

            foreach ((string name, Type[] parameters, string prefix) in RequiredMethods)
            {
                MethodInfo? method = AccessTools.DeclaredMethod(type, name, parameters);
                if (method == null)
                    return false;
                harmony.Patch(method, prefix: new HarmonyMethod(typeof(PersistentDataStorage), prefix));
            }
            return true;
        }

        private static void RewriteArg1(ref string __1) => __1 = rewrite != null ? rewrite(__1) : __1;

        private static void RewriteArgs01(ref string __0, ref string __1)
        {
            if (rewrite == null)
                return;
            __0 = rewrite(__0);
            __1 = rewrite(__1);
        }

        private static void RewriteArgs123(ref string __1, ref string __2, ref string __3)
        {
            if (rewrite == null)
                return;
            __1 = rewrite(__1);
            __2 = rewrite(__2);
            __3 = rewrite(__3);
        }
    }
}
