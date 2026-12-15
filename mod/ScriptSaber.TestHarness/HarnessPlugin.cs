// BSIPA looks up the plugin type in the manifest namespace, so this entry point stays at the root.
using System;
using System.Globalization;
using System.IO;
using IPA;
using UnityEngine;
using ScriptSaber.TestHarness.Execution;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.TestHarness
{
    [Plugin(RuntimeOptions.SingleStartInit)]
    public sealed class HarnessPlugin
    {
        private readonly Logger logger;

        [Init]
        public HarnessPlugin(Logger logger)
        {
            this.logger = logger;
            PersistentDataIsolation.Install(logger);
        }

        [OnStart]
        public void Start()
        {
            if (PersistentDataIsolation.Failed)
                return;
            string sessionDirectory = Environment.GetEnvironmentVariable("SCRIPTSABER_HARNESS_SESSION");
            string directory = Environment.GetEnvironmentVariable("SCRIPTSABER_HARNESS_RUN_DIR");
            string runId = Environment.GetEnvironmentVariable("SCRIPTSABER_HARNESS_RUN_ID");
            bool resident = !string.IsNullOrWhiteSpace(sessionDirectory);
            if (!resident && string.IsNullOrWhiteSpace(directory) && string.IsNullOrWhiteSpace(runId))
                return;

            if (!PersistentDataIsolation.Active)
            {
                AbortLaunch(logger,
                    $"ScriptSaber Test Harness requires active persistent data isolation ({PersistentDataIsolation.EnvironmentVariable}).");
                return;
            }

            string launchDirectory = resident ? sessionDirectory : directory;
            if (string.IsNullOrWhiteSpace(launchDirectory) || !Path.IsPathRooted(launchDirectory)
                || !Directory.Exists(launchDirectory) || (resident && (!string.IsNullOrWhiteSpace(directory)
                    || !string.IsNullOrWhiteSpace(runId))))
            {
                AbortLaunch(logger, "ScriptSaber Test Harness requires one existing absolute launch directory.");
                return;
            }

            string launchId = resident ? new DirectoryInfo(launchDirectory).Name : runId;
            if (!Guid.TryParseExact(launchId, "N", out _))
            {
                AbortLaunch(logger, "ScriptSaber Test Harness requires a valid launch ID.");
                return;
            }

            Application.runInBackground = true;
            var host = new GameObject("ScriptSaber Test Harness");
            UnityEngine.Object.DontDestroyOnLoad(host);
            host.AddComponent<HarnessSession>().Initialize(launchDirectory, launchId, resident, logger,
                ReadTimeout("SCRIPTSABER_HARNESS_READY_TIMEOUT_SECONDS", 180),
                ReadTimeout("SCRIPTSABER_HARNESS_CASE_TIMEOUT_SECONDS", 60));
        }

        internal static void AbortLaunch(Logger logger, string message)
        {
            try
            {
                logger.Error(message);
                string sessionDirectory = Environment.GetEnvironmentVariable("SCRIPTSABER_HARNESS_SESSION");
                bool resident = !string.IsNullOrWhiteSpace(sessionDirectory);
                string directory = resident ? sessionDirectory : Environment.GetEnvironmentVariable("SCRIPTSABER_HARNESS_RUN_DIR");
                if (string.IsNullOrWhiteSpace(directory) || !Path.IsPathRooted(directory) || !Directory.Exists(directory))
                    return;

                LocalPathGuard.AssertLocalPathNoFollow(directory);
                int processId;
                using (var process = System.Diagnostics.Process.GetCurrentProcess())
                    processId = process.Id;
                const string phase = "launch";
                if (resident)
                    HarnessSession.WriteJson(directory, "error.json", new { sessionId = new DirectoryInfo(directory).Name, processId, phase, error = message });
                else
                    HarnessSession.WriteJson(directory, "error.json", new { runId = Environment.GetEnvironmentVariable("SCRIPTSABER_HARNESS_RUN_ID"), processId, phase, error = message });
            }
            catch (Exception ex)
            {
                logger.Error($"Could not publish launch error: {ex.Message}");
            }
            finally
            {
                Application.Quit(1);
            }
        }

        private static int ReadTimeout(string name, int fallback)
        {
            string value = Environment.GetEnvironmentVariable(name);
            return int.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out int seconds)
                && seconds > 0 ? seconds : fallback;
        }
    }
}
