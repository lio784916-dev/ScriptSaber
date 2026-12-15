// Patch isolates HMLib.FileSaveData calls to the harness persistent data directory.
using System;
using System.Reflection;
using HarmonyLib;

namespace ScriptSaber.TestHarness.Game
{
    internal static class PersistentDataStorage
    {
        private static readonly (string Name, Type[] Parameters, string Prefix)[] RequiredMethods =
        {
            ("Save", new[] { typeof(string), typeof(string) }, nameof(RewriteArg0)),
            ("Save", new[] { typeof(string), typeof(string), typeof(string), typeof(string) }, nameof(RewriteArgs023)),
            ("Load", new[] { typeof(string), typeof(string).MakeByRefType() }, nameof(RewriteArg0)),
            ("Load", new[] { typeof(string), typeof(string).MakeByRefType(), typeof(string) }, nameof(RewriteArgs02)),
            ("Delete", new[] { typeof(string) }, nameof(RewriteArg0)),
            ("HasKey", new[] { typeof(string) }, nameof(RewriteArg0)),
        };

        private static Func<string, string>? rewrite;

        internal static bool Patch(Harmony harmony, string isolatedDirectory, Func<string, string> rewritePath, out string kind)
        {
            kind = "FileSaveData";
            rewrite = rewritePath;
            Type? type = AccessTools.TypeByName("FileSaveData")
                ?? Assembly.Load("HMLib").GetType("FileSaveData", throwOnError: false);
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

        private static void RewriteArg0(ref string __0) => __0 = rewrite != null ? rewrite(__0) : __0;

        private static void RewriteArgs02(ref string __0, ref string __2)
        {
            if (rewrite == null)
                return;
            __0 = rewrite(__0);
            __2 = rewrite(__2);
        }

        private static void RewriteArgs023(ref string __0, ref string __2, ref string __3)
        {
            if (rewrite == null)
                return;
            __0 = rewrite(__0);
            __2 = rewrite(__2);
            __3 = rewrite(__3);
        }
    }
}
