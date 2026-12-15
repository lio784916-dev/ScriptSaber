using System;
using System.IO;
using System.Reflection;
using HarmonyLib;
using ScriptSaber.TestHarness.Game;
using UnityEngine;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.TestHarness.Execution
{
    internal static class PersistentDataIsolation
    {
        internal const string EnvironmentVariable = "SCRIPTSABER_HARNESS_PERSISTENT_DATA_DIR";
        private const string HarmonyId = "scriptsaber.testharness.persistent-data";

        private static string? isolatedDirectory;
        private static string? originalDirectory;
        private static bool installed;

        internal static bool Active { get; private set; }
        internal static bool Failed { get; private set; }

        internal static void Install(Logger logger)
        {
            if (installed)
                return;
            string? target = Environment.GetEnvironmentVariable(EnvironmentVariable);
            if (string.IsNullOrWhiteSpace(target))
                return;
            installed = true;

            try
            {
                if (!Path.IsPathRooted(target))
                {
                    Fail(logger, $"PersistentDataIsolation rejected non-rooted path: {target}");
                    return;
                }

                isolatedDirectory = LocalPathGuard.ResolveDosPath(target);
                originalDirectory = LocalPathGuard.ResolveDosPath(Application.persistentDataPath);
                if (LocalPathGuard.PathsOverlap(isolatedDirectory, originalDirectory))
                {
                    Fail(logger,
                        $"PersistentDataIsolation rejected path overlapping original persistentDataPath: target={isolatedDirectory} original={originalDirectory}");
                    return;
                }
                Directory.CreateDirectory(isolatedDirectory);
                LocalPathGuard.AssertSafeDirectoryTree(isolatedDirectory);

                var harmony = new Harmony(HarmonyId);
                bool patchedGetter = PatchPersistentDataGetter(harmony);
                bool verifiedStorage = PersistentDataStorage.Patch(harmony, isolatedDirectory, RewritePath, out string storageKind);

                string observed = Application.persistentDataPath;
                bool verifiedGetter = patchedGetter
                    && string.Equals(LocalPathGuard.NormalizeDir(observed), isolatedDirectory, StringComparison.OrdinalIgnoreCase);

                if (!verifiedGetter || !verifiedStorage)
                {
                    Fail(logger,
                        $"PersistentDataIsolation required patch check failed: target={isolatedDirectory} observed={observed} " +
                        $"getter={verifiedGetter} storageKind={storageKind} storagePatched={verifiedStorage}");
                    return;
                }

                Active = true;
                logger.Info(
                    $"PersistentDataIsolation active: target={isolatedDirectory} original={originalDirectory} " +
                    $"observed={observed} getter={verifiedGetter} storageKind={storageKind} storagePatched={verifiedStorage}");
            }
            catch (Exception ex)
            {
                Fail(logger, $"PersistentDataIsolation failed unexpectedly: {ex.GetType().Name}: {ex.Message}");
            }
        }

        private static void Fail(Logger logger, string message)
        {
            Active = false;
            Failed = true;
            logger.Error(message);
            Application.Quit(1);
        }

        private static bool PatchPersistentDataGetter(Harmony harmony)
        {
            MethodInfo? getter = AccessTools.PropertyGetter(typeof(Application), nameof(Application.persistentDataPath));
            if (getter == null)
                return false;
            harmony.Patch(getter, prefix: new HarmonyMethod(typeof(PersistentDataIsolation), nameof(PersistentDataPathPrefix)));
            return true;
        }

        private static bool PersistentDataPathPrefix(ref string __result)
        {
            if (isolatedDirectory == null)
                return true;
            __result = isolatedDirectory;
            return false;
        }

        private static string RewritePath(string path)
        {
            if (string.IsNullOrEmpty(path) || isolatedDirectory == null || string.IsNullOrEmpty(originalDirectory))
                return path;

            string normalized = path.Replace(Path.AltDirectorySeparatorChar, Path.DirectorySeparatorChar);
            if (normalized.Equals(originalDirectory, StringComparison.OrdinalIgnoreCase))
                return isolatedDirectory;
            if (normalized.StartsWith(originalDirectory + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase))
                return isolatedDirectory + normalized.Substring(originalDirectory!.Length);
            return path;
        }
    }
}
