using System;
using System.Threading;
using HarmonyLib;
using IPA.Logging;

namespace ScriptSaber.TestHarness.Execution
{
    internal sealed class IpaErrorObserver : IDisposable
    {
        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.GameErrors");
        private static Action<string, string, string>? recordError;

        internal IpaErrorObserver(Action<string, string, string> record)
        {
            var log = AccessTools.DeclaredMethod(typeof(StandardLogger), nameof(StandardLogger.Log),
                new[] { typeof(Logger.Level), typeof(string) })
                ?? throw new MissingMethodException(nameof(StandardLogger), nameof(StandardLogger.Log));
            harmony.Patch(log, prefix: new HarmonyMethod(typeof(IpaErrorObserver), nameof(BeforeLog)));
            Volatile.Write(ref recordError, record);
        }

        public void Dispose()
        {
            Volatile.Write(ref recordError, null);
            harmony.UnpatchSelf();
        }

        private static void BeforeLog(Logger.Level __0, string __1, string ___logName)
        {
            // BSIPA queues log messages. Observe calls before enqueueing to keep the original case phase.
            // The Unity callback already supplies the entries that BSIPA forwards under UnityEngine.
            if ((__0 == Logger.Level.Error || __0 == Logger.Level.Critical) && ___logName != "UnityEngine")
                Volatile.Read(ref recordError)?.Invoke(___logName, __0.ToString(), __1);
        }
    }
}
