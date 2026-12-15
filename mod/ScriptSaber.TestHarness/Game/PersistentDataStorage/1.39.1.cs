// Patch isolates FileSystemFileStorage to the harness persistent data directory.
using System;
using System.Reflection;
using HarmonyLib;

namespace ScriptSaber.TestHarness.Game
{
    internal static class PersistentDataStorage
    {
        private static string? targetDirectory;
        private static FieldInfo? pathField;

        internal static bool Patch(Harmony harmony, string isolatedDirectory, Func<string, string> rewritePath, out string kind)
        {
            kind = "FileSystemFileStorage";
            targetDirectory = isolatedDirectory;
            Type? type = AccessTools.TypeByName("FileSystemFileStorage")
                ?? Assembly.Load("BGLib.FileStorage").GetType("FileSystemFileStorage", throwOnError: false);
            if (type == null)
                return false;

            pathField = AccessTools.Field(type, "_persistentDataPath");
            ConstructorInfo? ctor = AccessTools.Constructor(type, Type.EmptyTypes);
            if (pathField == null || ctor == null)
                return false;

            harmony.Patch(ctor, postfix: new HarmonyMethod(typeof(PersistentDataStorage), nameof(CtorPostfix)));
            return true;
        }

        private static void CtorPostfix(object __instance)
        {
            if (targetDirectory != null && pathField != null)
                pathField.SetValue(__instance, targetDirectory);
        }
    }
}
