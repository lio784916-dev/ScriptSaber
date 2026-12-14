using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Game;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.Unity;
using UnityEngine;
using Logger = IPA.Logging.Logger;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Checks.Smoke
{
    internal sealed class SmokeHandheld
    {
        public Measurement Initial { get; } = new Measurement();
        public Measurement Returned { get; } = new Measurement();

        internal void Check(Dictionary<string, bool> assertions)
        {
            assertions["handheldInitial"] = Initial.Matches(false);
            assertions["handheldReturned"] = Returned.Matches(true);
        }

        internal static SaberExpectation OpenTrial()
        {
            using var input = typeof(SmokeHandheld).Assembly.GetManifestResourceStream("menu-handheld.scriptsaber")
                ?? throw new InvalidDataException("Missing handheld fixture.");
            using var bytes = new MemoryStream();
            input.CopyTo(bytes);
            return SaberExpectation.Open(bytes.ToArray(), Array.Empty<RequiredPartPixels>())
                ?? throw new InvalidDataException("Invalid handheld fixture.");
        }

        internal static object Feature => AccessTools.Field(typeof(SaberFeature), "active").GetValue(null)
            ?? throw new InvalidOperationException("The product saber feature is unavailable.");
        internal static SaberShaders Shaders => (SaberShaders)AccessTools.Field(typeof(SaberFeature), "shaders").GetValue(Feature);

        internal IEnumerable Measure(CaseContext context, bool returned)
        {
            context.SetPhase(returned ? "handheldReturned" : "handheldInitial");
            var measurement = returned ? Returned : Initial;
            var logger = (Logger)AccessTools.Field(typeof(SaberFeature), "logger").GetValue(Feature);
            using var trial = OpenTrial();
            using var pair = new MenuHandheldSabers(Shaders, logger);
            var player = Object.FindObjectOfType<MenuPlayerController>()
                ?? throw new InvalidOperationException("The menu player is missing.");
            var controllers = new[] { player.leftController, player.rightController };
            var anchors = controllers.Select(HandheldAnchor.Anchor).ToArray();
            // Observe the asset independently. Calling Capture here would prime the product's cache.
            measurement.PrefabLoaded = Resources.FindObjectsOfTypeAll<SaberTrail>().Any(trail => trail != null
                && !trail.gameObject.scene.IsValid() && trail.name == "BasicSaberModel");
            float start = Time.unscaledTime;
            int frames = 0;
            while (true)
            {
                if (Time.realtimeSinceStartup >= context.Deadline)
                    throw new TimeoutException("The handheld sweep exceeded the case deadline.");
                float phase = Mathf.Clamp01((Time.unscaledTime - start) / 0.5f);
                var original = anchors.Select(anchor => new Pose(anchor.position, anchor.rotation)).ToArray();
                try
                {
                    for (int i = 0; i < anchors.Length; i++)
                    {
                        var pose = SaberSweepPose.At(i == 0 ? -1f : 1f, phase);
                        anchors[i].SetPositionAndRotation(pose.position, pose.rotation);
                    }
                    pair.Update(trial.Runtime, trial.Runtime.Step(Time.unscaledDeltaTime), Color.red, Color.blue, 1f);
                    if (++frames >= 3 && phase >= 1f)
                    {
                        measurement.Left = Inspect(pair, "left", controllers[0].transform);
                        measurement.Right = Inspect(pair, "right", controllers[1].transform);
                        yield break;
                    }
                }
                finally
                {
                    for (int i = 0; i < anchors.Length; i++)
                        anchors[i].SetPositionAndRotation(original[i].position, original[i].rotation);
                }
                yield return null;
            }
        }

        private static Hand Inspect(MenuHandheldSabers pair, string side, Transform controller)
        {
            var result = new Hand();
            object? hand = AccessTools.Field(typeof(MenuHandheldSabers), side).GetValue(pair);
            if (hand == null) return result;
            var visual = (SaberVisual)AccessTools.Property(hand.GetType(), "Visual").GetValue(hand);
            result.Blade = Visible(visual.Renderer);
            result.Grip = Visible(visual.HandleRenderer);
            result.RibbonVertices = visual.Trails.Where(trail => trail.Name == "ribbon" && Visible(trail.Renderer))
                .Sum(trail => new TrailBuffer(trail.Renderer).Vertices.Length);
            foreach (var trail in controller.GetComponentsInChildren<SaberTrail>(true))
            {
                if (trail.name != "ScriptSaber adjusted stock trail") continue;
                result.StockObjects++;
                var renderer = GameMembers.TrailRenderer(trail);
                if (trail.isActiveAndEnabled && renderer != null
                    && Visible((MeshRenderer)AccessTools.Field(renderer.GetType(), "_meshRenderer").GetValue(renderer))
                    && AccessTools.Field(renderer.GetType(), "_mesh").GetValue(renderer) is Mesh mesh)
                    result.StockVertices += mesh.vertexCount;
            }
            return result;
        }

        private static bool Visible(MeshRenderer? renderer) => renderer != null && renderer.enabled
            && renderer.gameObject.activeInHierarchy && !renderer.forceRenderingOff && renderer.sharedMaterial != null;

        internal sealed class Measurement
        {
            public bool PrefabLoaded { get; set; }
            public Hand? Left { get; set; }
            public Hand? Right { get; set; }
            internal bool Matches(bool returned) =>
                Left?.Matches(returned || PrefabLoaded) == true && Right?.Matches(returned || PrefabLoaded) == true;
        }

        internal sealed class Hand
        {
            public bool Blade { get; set; }
            public bool Grip { get; set; }
            public int RibbonVertices { get; set; }
            public int StockObjects { get; set; }
            public int StockVertices { get; set; }
            internal bool Matches(bool required) => Blade && Grip && RibbonVertices > 0
                && (StockObjects == 0 ? !required && StockVertices == 0 : StockObjects == 1 && StockVertices > 0);
        }
    }
}
