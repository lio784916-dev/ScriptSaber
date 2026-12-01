using System;
using System.Collections;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using BeatSaber.Init;
using BGLib.DotnetExtension.CommandLine;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using Newtonsoft.Json.Serialization;
using UnityEngine;
using UnityEngine.SceneManagement;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.TestHarness
{
    internal sealed class HarnessSession : MonoBehaviour
    {
        private static readonly JsonSerializerSettings JsonSettings = new JsonSerializerSettings
        {
            ContractResolver = new CamelCasePropertyNamesContractResolver(),
        };

        internal static readonly UTF8Encoding Utf8 = new UTF8Encoding(false);

        private string directory = null!;
        private string id = null!;
        private Logger logger = null!;
        private bool resident;
        private int readyTimeoutSeconds;
        private int caseTimeoutSeconds;
        private int processId;
        private string phase = "startup";
        private HarnessRun? oneShot;

        internal void Initialize(string launchDirectory, string launchId, bool keepAlive, Logger log,
            int readyTimeout, int caseTimeout)
        {
            directory = Path.GetFullPath(launchDirectory);
            id = launchId;
            resident = keepAlive;
            logger = log;
            readyTimeoutSeconds = readyTimeout;
            caseTimeoutSeconds = caseTimeout;
            using var process = Process.GetCurrentProcess();
            processId = process.Id;
        }

        private IEnumerator Start()
        {
            if (!resident)
                oneShot = new HarnessRun(directory, id, null, processId, logger);

            var steps = Run();
            Exception? failure;
            try
            {
                while (Advance(steps, out failure))
                    yield return steps.Current;
            }
            finally
            {
                (steps as IDisposable)?.Dispose();
            }

            if (failure != null)
            {
                logger.Error(failure);
                try
                {
                    if (resident)
                        WriteJson(directory, "error.json", new { sessionId = id, processId, phase, error = failure.ToString() });
                    else
                        oneShot!.Publish(phase, failure);
                }
                catch (Exception outputError)
                {
                    logger.Error(outputError);
                }
            }

            Application.Quit(failure == null && (resident || !oneShot!.HasError) ? 0 : 1);
        }

        private IEnumerator Run()
        {
            phase = "menu";
            if (!Environment.GetCommandLineArgs().Any(argument => argument == "fpfc" || argument == "-fpfc"))
                throw new InvalidOperationException("The harness requires the game's FPFC launch option.");

            oneShot?.WriteLog("Waiting for the initialized main menu.");
            float deadline = Time.realtimeSinceStartup + readyTimeoutSeconds;
            GameScenesManager scenes;
            MenuTransitionsHelper transitions;
            while (!TryGetMenu(out scenes, out transitions))
            {
                if (Time.realtimeSinceStartup >= deadline)
                    throw new TimeoutException("The initialized main menu did not become available.");
                yield return null;
            }

            if (!scenes.currentScenesContainer.Resolve<CommandLineParserResult>().Contains(BSAppInit.kFPFCOption))
                throw new InvalidOperationException("The initialized game did not accept the FPFC launch option.");

            phase = "request";
            string requestPath = Path.Combine(directory, "request.json");
            if (!resident)
            {
                WriteJson(directory, "ready.json", new { runId = id, processId, phase, gameVersion = Application.version });
                oneShot!.WriteLog("Ready. Waiting for request.json.");
                deadline = Time.realtimeSinceStartup + readyTimeoutSeconds;
                while (!File.Exists(requestPath))
                {
                    if (Time.realtimeSinceStartup >= deadline)
                        throw new TimeoutException("No request was received.");
                    yield return null;
                }

                var execution = oneShot.Execute(ReadJson(requestPath), scenes, transitions, caseTimeoutSeconds);
                try
                {
                    while (execution.MoveNext())
                        yield return execution.Current;
                }
                finally
                {
                    (execution as IDisposable)?.Dispose();
                }
                yield break;
            }

            WriteJson(directory, "ready.json", new { sessionId = id, processId, phase, gameVersion = Application.version });
            string stopPath = Path.Combine(directory, "stop.json");
            var sessionDirectory = new DirectoryInfo(directory);
            string runsDirectory = Path.Combine(sessionDirectory.Parent!.Parent!.FullName, "runs");
            logger.Info($"ScriptSaber Test Harness session {id} is ready.");
            while (true)
            {
                if (File.Exists(stopPath))
                {
                    if ((string?)ReadJson(stopPath)["sessionId"] != id)
                        throw new InvalidDataException("The stop request does not match this session.");

                    logger.Info($"ScriptSaber Test Harness session {id} stopped.");
                    yield break;
                }
                if (!File.Exists(requestPath))
                {
                    yield return new WaitForSecondsRealtime(0.1f);
                    continue;
                }

                JObject request = ReadJson(requestPath);
                string? requestedId = (string?)request["runId"];
                if ((string?)request["sessionId"] != id || !Guid.TryParseExact(requestedId, "N", out _))
                    throw new InvalidDataException("The request must supply this session ID and a valid run ID.");

                string runDirectory = Path.Combine(runsDirectory, requestedId!);
                string inputSnapshot = Path.Combine(runDirectory, "input.scriptsaber");
                if (!string.Equals((string?)request["outputDir"], runDirectory, StringComparison.OrdinalIgnoreCase)
                    || !string.Equals((string?)request["inputPath"], inputSnapshot, StringComparison.OrdinalIgnoreCase)
                    || !JToken.DeepEquals(request, ReadJson(Path.Combine(runDirectory, "request.json"))))
                    throw new InvalidDataException("The session request differs from the archived run request.");

                File.Move(requestPath, Path.Combine(directory, $"accepted.{requestedId}.json"));
                var run = new HarnessRun(runDirectory, requestedId!, id, processId, logger);
                phase = "case";
                var execution = run.Execute(request, scenes, transitions, caseTimeoutSeconds);
                try
                {
                    while (execution.MoveNext())
                        yield return execution.Current;
                }
                finally
                {
                    (execution as IDisposable)?.Dispose();
                }

                phase = "returnToMenu";
                if (!run.MenuRestored || !TryGetMenu(out scenes, out transitions))
                    throw new InvalidOperationException($"Run {requestedId} did not restore the initialized menu.");
                phase = "request";
            }
        }

        internal static bool TryGetMenu(out GameScenesManager scenes, out MenuTransitionsHelper transitions)
        {
            scenes = FindObjectOfType<GameScenesManager>();
            transitions = FindObjectOfType<MenuTransitionsHelper>();
            var menu = FindObjectOfType<MainMenuViewController>();
            return scenes != null && !scenes.isInTransition && menu != null && menu.isActiveAndEnabled
                && menu.isActivated && !menu.isInTransition && transitions != null && transitions.isActiveAndEnabled
                && !SceneManager.GetSceneByName(HarnessRun.GameplaySceneName).isLoaded;
        }

        internal static bool Advance(IEnumerator steps, out Exception? failure)
        {
            failure = null;
            try
            {
                return steps.MoveNext();
            }
            catch (Exception error)
            {
                failure = error;
                return false;
            }
        }

        private static JObject ReadJson(string path) => JObject.Parse(File.ReadAllText(path));

        internal static void WriteJson(string directory, string name, object value) =>
            WriteAtomic(directory, name, Utf8.GetBytes(JsonConvert.SerializeObject(value, Formatting.Indented, JsonSettings) + "\n"));

        internal static void WriteAtomic(string directory, string name, byte[] bytes)
        {
            string path = Path.Combine(directory, name);
            string temporary = path + ".tmp";
            using (var output = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write))
                output.Write(bytes, 0, bytes.Length);
            File.Move(temporary, path);
        }
    }
}
