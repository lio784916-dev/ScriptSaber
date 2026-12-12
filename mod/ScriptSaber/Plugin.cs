using System;
using System.IO;
using HarmonyLib;
using IPA;
using IPA.Utilities;
using ScriptSaber.Host;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.Unity;
using ScriptSaber.Viewer;
using UnityEngine.SceneManagement;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber
{
    [Plugin(RuntimeOptions.SingleStartInit)]
    public sealed class Plugin
    {
        private readonly Logger logger;
        private readonly Harmony harmony = new Harmony("ScriptSaber");
        private readonly SaberShaders shaders = new SaberShaders();
        private NativeMethods? native;
        private SaberFeature? sabers;
        private ViewerMenu? viewer;

        [Init]
        public Plugin(Logger logger)
        {
            this.logger = logger;
        }

        [OnStart]
        public void Start()
        {
            try
            {
                native = NativeMethods.Load(Path.Combine(UnityGame.InstallPath, "Libs", "Native", "scriptsaber.dll"));
                var files = new SourceFiles(Path.Combine(UnityGame.UserDataPath, "ScriptSaber"), message => logger.Warn(message));
                viewer = new ViewerMenu(native, files, shaders, logger);
                sabers = new SaberFeature(native, files, shaders, logger, ViewerIo.Respond);
                viewer.Start();
                sabers.Start();
                viewer.Patch(harmony);
                sabers.Patch(harmony);
                SceneManager.sceneLoaded += shaders.OnSceneLoaded;
                logger.Info("ScriptSaber runtime ready for standard solo play and the viewer.");
            }
            catch (Exception error)
            {
                logger.Error(error);
                Stop();
            }
        }

        [OnExit]
        public void Stop()
        {
            viewer?.Dispose();
            viewer = null;
            SceneManager.sceneLoaded -= shaders.OnSceneLoaded;
            sabers?.Stop();
            sabers = null;
            shaders.Dispose();
            native?.Dispose();
            native = null;
            harmony.UnpatchSelf();
        }
    }
}
