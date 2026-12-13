using System;
using HarmonyLib;
using ScriptSaber.Sabers;

namespace ScriptSaber.TestHarness.Checks.Gameplay
{
    internal sealed class FirstGameplayTrailPose : IDisposable
    {
        private static int?[]? counts;
        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.FirstGameplayTrailPose");

        internal FirstGameplayTrailPose(int?[] output)
        {
            counts = output;
            try
            {
                harmony.Patch(AccessTools.DeclaredMethod(typeof(Saber), nameof(Saber.ManualUpdate)),
                    postfix: new HarmonyMethod(typeof(FirstGameplayTrailPose), nameof(Measure)) { priority = Priority.Last });
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        private static void Measure(Saber __instance)
        {
            if (counts == null || !(SaberFeature.GetGameplayBlade(__instance) is SaberVisual visual)
                || counts[visual.HandIndex].HasValue || visual.AppliedFrame == null || visual.Trails.Count != 1)
                return;
            counts[visual.HandIndex] = visual.Runtime.PoseCount(visual.HandIndex, visual.Trails[0].Index);
        }

        public void Dispose()
        {
            counts = null;
            harmony.UnpatchSelf();
        }
    }
}
