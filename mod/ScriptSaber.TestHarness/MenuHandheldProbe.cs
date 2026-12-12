using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using BeatSaberMarkupLanguage.Components;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.Viewer;
using UnityEngine;
using VRUIControls;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness
{
    internal sealed partial class SaberMenuProbe
    {
        internal static readonly string[] HandheldImages =
            { "menu-handheld.png", "menu-handheld-blades.png", "menu-handheld-trails.png", "menu-pointer.png" };
        private static readonly Color IdleBlade = new Color32(255, 24, 24, 255);
        private static readonly Color TrialBlade = new Color32(24, 255, 24, 255);
        private float? handheldLaserError;

        internal sealed class HandheldMeasurements
        {
            public bool ControllerModelsHidden { get; set; }
            public bool PartsAtAnchors { get; set; }
            public bool TrialColors { get; set; }
            public bool StockTrails { get; set; }
            public bool PointerRestored { get; set; }
            public bool StudioStepChangedParts { get; set; }
            public bool ReopenedHandheld { get; set; }
            public bool ControllersRestoredOnClose { get; set; }
            public bool SoloUsesPointer { get; set; }
            public float? HandheldLaserOriginErrorM { get; set; }
            public float? PointerLaserOriginErrorM { get; set; }
            public BladePixelMeasurement?[] BladePixels { get; } = new BladePixelMeasurement?[2];
            public BladePixelMeasurement?[] TrailPixels { get; } = new BladePixelMeasurement?[2];
            public int[] PreviewPoses { get; } = new int[2];
            public int[] MenuActivePoses { get; } = new int[2];
            public int?[] FirstGameplayPoses { get; } = new int?[2];
        }

        private IEnumerable VerifyHandheld(MainMenuViewController mainMenu, ViewerFlow flow, ViewerPanel[] panes,
            ViewerPanel main, ViewerPanel right, byte[] input, float deadline, Measurements measured, Action<string, byte[]> write,
            SurfaceReflectionProbe? reflections)
        {
            var result = measured.Handheld = new HandheldMeasurements();
            VerifySelection(main, input, adjusted: false);
            var player = Object.FindObjectOfType<MenuPlayerController>()
                ?? throw new InvalidDataException("The menu player is missing.");
            var controllers = new[] { player.leftController, player.rightController };
            using var motion = new HandheldMotion(controllers);
            float switchY = Height(main) - 12f - 6f - 36f - 4f - 18f;
            const float handheldX = 80f, pointerX = 196f;
            var visuals = HandVisuals(main);
            result.ControllerModelsHidden = motion.ModelsHidden;
            result.TrialColors = visuals.All(visual => HasColor(visual, IdleBlade));

            handheldLaserError = null;
            foreach (object? step in SelectPage(right, "events")) yield return step;
            foreach (object? step in Click(right, Width(right) - 76f, BodyTop(right) + 19f)) yield return step;
            result.HandheldLaserOriginErrorM = handheldLaserError;
            result.TrialColors &= HasColor(visuals[0], IdleBlade) && HasColor(visuals[1], TrialBlade);

            foreach (object? step in SweepHands(motion, deadline)) yield return step;
            foreach (object step in CaptureHands("menu-handheld.png", write)) yield return step;
            result.StockTrails = motion.HasStockTrails;
            result.TrialColors &= HasColor(visuals[0], IdleBlade) && HasColor(visuals[1], TrialBlade);
            result.PartsAtAnchors = motion.MatchesSweepPose
                && visuals.Zip(controllers, (visual, controller) => visual.Parts.Count == 2
                    && visual.Parts.All(part => part.Renderer.enabled && part.Renderer.gameObject.activeInHierarchy
                        && !part.Renderer.forceRenderingOff
                        && Vector3.Distance(part.Renderer.transform.position, controller.viewAnchorTransform.position) < 0.001f
                        && Quaternion.Angle(part.Renderer.transform.rotation, controller.viewAnchorTransform.rotation) < 0.1f))
                    .All(value => value);
            for (int hand = 0; hand < visuals.Length; hand++)
            {
                var visual = visuals[hand];
                uint trail = visual.Trails.Single().Index;
                result.PreviewPoses[hand] = main.Runtime.PoseCount(visual.HandIndex, trail, ContentKind.Preview);
                result.MenuActivePoses[hand] = main.Runtime.PoseCount(visual.HandIndex, trail);
            }
            var blades = visuals.Select(visual => visual.Parts.Single(part => part.Kind == MeshKind.Blade).Renderer).ToArray();
            foreach (object step in CaptureHands("menu-handheld-blades.png", write, blades, result.BladePixels)) yield return step;

            // A PNG readback can outlast the trail, so run the sweep again for the isolated trail frame.
            var ribbons = visuals.Select(visual => visual.Trails.Single().Renderer).ToArray();
            foreach (object? step in SweepHands(motion, deadline)) yield return step;
            foreach (object step in CaptureHands("menu-handheld-trails.png", write, ribbons, result.TrailPixels)) yield return step;
            motion.RestorePose();
            reflections?.Capture("menu-handheld", visuals.SelectMany(visual => visual.Parts.Select(part => part.Renderer)));

            var trails = visuals.SelectMany(visual => visual.Trails).Select(trail => trail.Renderer).ToArray();
            foreach (object? step in Click(main, pointerX, switchY)) yield return step;
            if (reflections != null)
            {
                var model = ExhibitRenderers(main);
                reflections.Capture("menu-model", model);
                if (model.Length > 0)
                    foreach (object? step in CaptureModel(main, MenuCamera(), "surface-reflection-menu-model.png", write))
                        yield return step;
            }
            handheldLaserError = null;
            foreach (object? step in SelectPage(right, "source")) yield return step;
            result.PointerLaserOriginErrorM = handheldLaserError;
            result.PointerRestored = motion.ModelsShown && !motion.HasParts && trails.All(trail => trail == null || !trail.gameObject.activeInHierarchy);
            motion.Sweep(0.6f);
            foreach (object step in CaptureHands("menu-pointer.png", write)) yield return step;
            motion.RestorePose();

            foreach (object? step in Click(main, handheldX, switchY)) yield return step;
            const float stepY = 12f + 6f + 4f + 18f + 4f + 14f;
            foreach (object? step in Click(main, 820.5f, stepY)) yield return step;
            var atEnd = HandVisuals(main);
            foreach (object? step in Click(main, 139.5f, stepY)) yield return step;
            result.StudioStepChangedParts = atEnd.All(visual => visual.Parts.Count == 2)
                && HandVisuals(main).All(visual => visual.Parts.Count == 0) && !motion.HasParts;

            foreach (object? step in Click(main, pointerX, switchY)) yield return step;
            MethodInfoBack(flow, main);
            while (flow.isActivated || flow.isInTransition || panes.Any(panel => panel.CanReceivePointer))
            {
                CheckDeadline(deadline, "return from handheld preview");
                yield return null;
            }
            foreach (object? step in ClickNative(MainEntry(mainMenu))) yield return step;
            while (!main.CanReceivePointer || flow.isInTransition)
            {
                CheckDeadline(deadline, "the reopened handheld preview");
                yield return null;
            }
            result.ReopenedHandheld = motion.HasParts && motion.ModelsHidden;
            MethodInfoBack(flow, main);
            while (flow.isActivated || flow.isInTransition || panes.Any(panel => panel.CanReceivePointer))
            {
                CheckDeadline(deadline, "controller restoration after leaving handheld preview");
                yield return null;
            }
            result.ControllersRestoredOnClose = motion.ModelsShown && !motion.HasParts;

            ViewerPanel solo = null!;
            Tab mods = null!;
            GameplaySetupViewController setup = null!;
            SoloFreePlayFlowCoordinator soloFlow = null!;
            foreach (object? step in OpenSolo(deadline, (panel, tab, peer, entry, selection, selectionFlow) =>
                (solo, mods, setup, soloFlow) = (panel, tab, selection, selectionFlow)))
                yield return step;
            VerifySelection(solo, input, adjusted: false);
            result.SoloUsesPointer = motion.ModelsShown && !motion.HasParts;
            foreach (object? step in ExitSolo(deadline, soloFlow, setup, mods, mainMenu)) yield return step;

            measured.ParentSha256 = Hash(File.ReadAllBytes(Path.Combine(UserDirectory, Source)));
            measured.AppliedSource = input;
        }

        private static IEnumerable SweepHands(HandheldMotion motion, float deadline)
        {
            motion.Sweep(0f);
            do
            {
                CheckDeadline(deadline, "the handheld stock trails");
                yield return null;
            } while (!motion.HasStockTrails);

            float start = Time.unscaledTime;
            while (true)
            {
                CheckDeadline(deadline, "the handheld sweep");
                float progress = Mathf.Clamp01((Time.unscaledTime - start) / 0.5f);
                motion.Sweep(progress * 0.75f);
                if (progress >= 1f) yield break;
                yield return null;
            }
        }

        private static SaberVisual[] HandVisuals(ViewerPanel panel)
        {
            object session = AccessTools.Field(typeof(ViewerPanel), "session").GetValue(panel);
            object? pair = AccessTools.Field(typeof(ViewerSession), "handheld").GetValue(session);
            if (pair == null) throw new InvalidDataException("The handheld preview is unavailable.");
            return new[] { "left", "right" }.Select(name =>
            {
                object hand = AccessTools.Field(pair.GetType(), name).GetValue(pair)
                    ?? throw new InvalidDataException($"The handheld preview did not create the {name} saber.");
                return (SaberVisual)AccessTools.Property(hand.GetType(), "Visual").GetValue(hand);
            }).ToArray();
        }

        private static bool HasColor(SaberVisual visual, Color expected)
        {
            var blade = visual.Parts.FirstOrDefault(part => part.Kind == MeshKind.Blade);
            if (blade == null) return false;
            Color linear = expected.linear;
            Vector3 actual = blade.Material.GetVector("_BaseColorLinear");
            return (actual - new Vector3(linear.r, linear.g, linear.b)).sqrMagnitude < 1e-5f;
        }

        private void MeasureHandheldLaser(VRPointer pointer)
        {
            if (controller == null) return;
            var laser = AccessTools.Field(typeof(VRPointer), "_laserPointer").GetValue(pointer) as VRLaserPointer;
            if (laser == null || !laser.isActiveAndEnabled) return;
            var renderer = laser.GetComponentInChildren<MeshRenderer>();
            if (renderer == null || !renderer.enabled || renderer.forceRenderingOff) return;
            // VRPointer puts the midpoint at half the length in local +Z.
            Vector3 start = laser.transform.TransformPoint(0f, 0f, -0.5f);
            float error = Vector3.Distance(start, controller.viewAnchorTransform.position);
            handheldLaserError = Mathf.Max(handheldLaserError ?? 0f, error);
        }

        private static IEnumerable CaptureHands(string image, Action<string, byte[]> write,
            MeshRenderer[]? targets = null, BladePixelMeasurement?[]? measurements = null)
        {
            Camera camera = MenuCamera();
            Pose original = new Pose(camera.transform.position, camera.transform.rotation);
            var eye = new Vector3(0f, 1.55f, -1.55f);
            var hidden = new List<Renderer>();
            PixelRegion?[]? regions = null;
            int cameraFrame = -1;
            void Face(Camera current)
            {
                if (current != camera) return;
                camera.transform.SetPositionAndRotation(eye, Quaternion.LookRotation(new Vector3(0f, 1.4f, 0.45f) - eye));
                cameraFrame = Time.frameCount;
                if (targets == null) return;

                // The projected triangles do not account for other surfaces or transparent overlays.
                foreach (var renderer in Object.FindObjectsOfType<Renderer>())
                {
                    if (!renderer.enabled || renderer.forceRenderingOff || targets.Contains(renderer)) continue;
                    renderer.forceRenderingOff = true;
                    hidden.Add(renderer);
                }
                regions = targets.Select(renderer => ProjectTarget(camera, renderer)).ToArray();
            }
            Camera.onPreCull += Face;
            try
            {
                yield return new WaitForEndOfFrame();
                if (cameraFrame != Time.frameCount)
                    throw new InvalidDataException($"The FPFC camera did not render {image}.");
                Texture2D shot = ScreenCapture.CaptureScreenshotAsTexture()
                    ?? throw new InvalidDataException($"Unity did not return {image}.");
                try
                {
                    Color32[] pixels = shot.GetPixels32();
                    write(image, MotionCapture.EncodeDisplayPng(shot, pixels));
                    if (regions != null && measurements != null)
                        for (int hand = 0; hand < regions.Length; hand++)
                            measurements[hand] = regions[hand]?.Measure(pixels, shot.width, shot.height);
                }
                finally { Object.Destroy(shot); }
            }
            finally
            {
                Camera.onPreCull -= Face;
                camera.transform.SetPositionAndRotation(original.position, original.rotation);
                foreach (var renderer in hidden)
                    if (renderer != null) renderer.forceRenderingOff = false;
            }
        }

        private static PixelRegion? ProjectTarget(Camera camera, MeshRenderer renderer)
        {
            if (!renderer.enabled || !renderer.gameObject.activeInHierarchy || renderer.forceRenderingOff
                || (camera.cullingMask & (1 << renderer.gameObject.layer)) == 0)
                return null;
            Mesh mesh = renderer.GetComponent<MeshFilter>().sharedMesh;
            return PixelRegion.ProjectTriangles(camera, mesh.vertices.Select(renderer.transform.TransformPoint).ToArray(), mesh.triangles);
        }

        private sealed class HandheldMotion : IDisposable
        {
            private static HandheldMotion? active;
            private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.HandheldMotion");
            private readonly VRController[] controllers;
            private readonly Pose[] originals;
            private readonly Renderer[][] models;
            private readonly Dictionary<GameObject, bool> modelObjects = new Dictionary<GameObject, bool>();
            private float? phase;

            internal HandheldMotion(VRController[] controllers)
            {
                this.controllers = controllers;
                originals = controllers.Select(controller => new Pose(controller.transform.localPosition, controller.transform.localRotation)).ToArray();
                models = controllers.Select(controller => controller.viewAnchorTransform.GetComponentsInChildren<Renderer>(true)
                    .Where(renderer => renderer.enabled && renderer.GetComponentInParent<VRLaserPointer>(true) == null)
                    .ToArray()).ToArray();
                // FPFC turns off the stock meshes. Enable them so the product's visibility changes can be measured.
                foreach (var model in models.SelectMany(hand => hand))
                    modelObjects[model.gameObject] = model.gameObject.activeSelf;
                foreach (var model in modelObjects.Keys) model.SetActive(true);
                try
                {
                    active = this;
                    harmony.Patch(AccessTools.DeclaredMethod(typeof(VRController), "Update"),
                        postfix: new HarmonyMethod(typeof(HandheldMotion), nameof(ApplyTracking)));
                    // FPFC also writes both controller poses and can run after VRController.Update.
                    harmony.Patch(AccessTools.DeclaredMethod(typeof(FirstPersonFlyingController), "Update"),
                        postfix: new HarmonyMethod(typeof(HandheldMotion), nameof(ApplyAfterFpfc)));
                }
                catch
                {
                    Dispose();
                    throw;
                }
            }

            internal bool ModelsShown => models.All(hand => hand.Length > 0 && hand.All(renderer =>
                renderer.gameObject.activeInHierarchy && !renderer.forceRenderingOff));
            internal bool ModelsHidden => models.All(hand => hand.Length > 0 && hand.All(renderer => renderer.forceRenderingOff));
            internal bool HasParts => controllers.Any(controller =>
                controller.GetComponentsInChildren<MeshRenderer>().Any(SaberVisual.IsReplacementRenderer));
            internal bool HasStockTrails => controllers.All(controller =>
                controller.GetComponentsInChildren<SaberTrail>().Any(trail => trail.isActiveAndEnabled
                    && StockTrailObservation.Read<SaberTrailRenderer>(trail, "_trailRenderer") is SaberTrailRenderer renderer
                    && StockTrailObservation.Read<Mesh>(renderer, "_mesh") is Mesh mesh && mesh.vertexCount > 0));
            internal bool MatchesSweepPose => phase is float amount && controllers.Select((controller, index) =>
            {
                Transform anchor = controller.viewAnchorTransform;
                Pose target = SweepPose(index, amount);
                return Vector3.Distance(anchor.position, target.position) < 0.001f
                    && Quaternion.Angle(anchor.rotation, target.rotation) < 0.1f;
            }).All(matches => matches);

            internal void Sweep(float amount)
            {
                phase = amount;
                for (int index = 0; index < controllers.Length; index++) Apply(index, amount);
            }

            private static void ApplyTracking(VRController __instance)
            {
                if (active?.phase is float time)
                {
                    int index = Array.IndexOf(active.controllers, __instance);
                    if (index >= 0) active.Apply(index, time);
                }
            }

            private static void ApplyAfterFpfc()
            {
                if (active?.phase is float amount) active.Sweep(amount);
            }

            private static Pose SweepPose(int index, float amount) => MotionCapture.SaberPose(index == 0 ? -1f : 1f, amount);

            private void Apply(int index, float amount)
            {
                var controller = controllers[index];
                Transform anchor = controller.viewAnchorTransform;
                Pose target = SweepPose(index, amount);
                Quaternion offset = target.rotation * Quaternion.Inverse(anchor.rotation);
                controller.transform.SetPositionAndRotation(
                    target.position + offset * (controller.transform.position - anchor.position),
                    offset * controller.transform.rotation);
            }

            internal void RestorePose()
            {
                phase = null;
                for (int index = 0; index < controllers.Length; index++)
                    if (controllers[index] != null)
                        controllers[index].transform.SetLocalPositionAndRotation(originals[index].position, originals[index].rotation);
            }

            public void Dispose()
            {
                harmony.UnpatchSelf();
                active = null;
                RestorePose();
                foreach (var model in modelObjects)
                    if (model.Key != null) model.Key.SetActive(model.Value);
            }
        }
    }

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
