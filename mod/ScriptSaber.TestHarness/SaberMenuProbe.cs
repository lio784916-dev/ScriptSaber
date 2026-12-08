using System;
using System.Collections;
using System.IO;
using System.Linq;
using System.Text;
using BeatSaberMarkupLanguage.Components;
using BeatSaberMarkupLanguage.GameplaySetup;
using HarmonyLib;
using TMPro;
using HMUI;
using IPA.Utilities;
using Newtonsoft.Json.Linq;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;
using VRUIControls;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness
{
    internal sealed class SaberMenuProbe : IDisposable
    {
        private const string Source = "active.scriptsaber";
        private static readonly string StatePath = Path.Combine(UnityGame.UserDataPath, "ScriptSaber", "runtime-state.json");
        internal static readonly string[] ImageNames = {
            "viewer-full.png", "viewer-compact.png", "studio-full.png", "studio-compact.png", "menu-left.png", "menu-mods.png",
            "studio-material-full.png", "studio-material-compact.png"
        };
        private const string Peer = "Harness";
        private static SaberMenuProbe? active;

        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.ViewerInput");
        private readonly Func<VRController, float> readHorizontalStick;
        private GameObject? target;
        private VRController? controller;
        private Vector3 position;
        private Quaternion rotation;
        private Vector3 aim;
        private bool down;
        private float scroll;
        private float horizontalStick;
        private int hits;
        private string lastRay = "no pointer frame";
        private bool laserPreserved = true;

        internal sealed class Measurements
        {
            internal SaberAppearance Appearance;
            internal double[] Values = Array.Empty<double>();
            internal int PreviewPartCount;
            internal bool PreviewRestored;
            internal bool LaserPreserved;
            internal int Hits;
            internal ScreenMeasurement? Full, Compact;
            internal StudioMeasurement? StudioFull, StudioCompact;
        }

        internal sealed class StudioMeasurement
        {
            public int Steps { get; set; }
            public uint Meshes { get; set; }
            public uint MaterialMeshes { get; set; }
            public ScreenMeasurement? MaterialScreen { get; set; }
            public bool SourceMatched { get; set; }
            public bool Returned { get; set; }
            public ScreenMeasurement? Screen { get; set; }
        }

        internal sealed class ScreenMeasurement
        {
            public int Batches { get; set; }
            public int GlyphBatches { get; set; }
            public int GlyphPixels { get; set; }
            public int R8Pages { get; set; }
            public int ExhibitParts { get; set; }
            public float ExhibitDepth { get; set; }
            public int ClippedBatches { get; set; }
            public float Radius { get; set; }
            public float MaxPointerError { get; set; }
            public int CameraSamples { get; set; }
            public float FrameMs { get; set; }
            public float PlayerAngle { get; set; }
            public float TangentError { get; set; }
            public float CanvasOffset { get; set; }
            public float PanelYaw { get; set; }
            public float? SwingTravel { get; set; }
            public StickMeasurement? Stick { get; set; }
        }

        internal sealed class StickMeasurement
        {
            public float OutsideTravel { get; set; }
            public float DeadZoneTravel { get; set; }
            public float Travel { get; set; }
        }

        internal SaberMenuProbe()
        {
            if (active != null) throw new InvalidOperationException("A menu probe is already active.");
            readHorizontalStick = ViewerMenu.ReadHorizontalStick;
            try
            {
                active = this;
                ViewerMenu.ReadHorizontalStick = ReadHorizontalStick;
                GameplaySetup.Instance.AddTab(Peer, "ScriptSaber.TestHarness.ProbeTab.bsml", this, MenuType.Solo);
                harmony.Patch(AccessTools.DeclaredMethod(typeof(VRInputModule), nameof(VRInputModule.Process)),
                    prefix: new HarmonyMethod(typeof(SaberMenuProbe), nameof(AimController)),
                    postfix: new HarmonyMethod(typeof(SaberMenuProbe), nameof(RestoreController)));
                harmony.Patch(AccessTools.PropertyGetter(typeof(VRController), nameof(VRController.triggerValue)),
                    postfix: new HarmonyMethod(typeof(SaberMenuProbe), nameof(Trigger)));
                harmony.Patch(AccessTools.DeclaredMethod(typeof(VRInputModule), "GetMousePointerEventData"),
                    postfix: new HarmonyMethod(typeof(SaberMenuProbe), nameof(ScrollInput)));
                harmony.Patch(AccessTools.DeclaredMethod(typeof(VRPointer), nameof(VRPointer.Process)),
                    postfix: new HarmonyMethod(typeof(SaberMenuProbe), nameof(MeasureRay)));
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal IEnumerator Run(string mode, byte[] input, float deadline, Measurements measured, Action<string, byte[]> write)
        {
            var main = Object.FindObjectOfType<MainMenuViewController>()
                ?? throw new InvalidDataException("The native main menu is unavailable.");
            yield return new WaitForSecondsRealtime(0.8f);
            Button open = MainEntry(main);
            foreach (object? step in CaptureEntry(open, ImageNames[4], write)) yield return step;
            foreach (object? step in ClickNative(open)) yield return step;
            ViewerPanel full = null!;
            do
            {
                CheckDeadline(deadline, "the dedicated viewer");
                full = Object.FindObjectsOfType<ViewerPanel>()
                    .SingleOrDefault(panel => !panel.IsSoloTab && panel.TargetPane == Pane.Main)!;
                yield return null;
            } while (full == null || !full.HasRuntime || full.Runtime.Preview().Right <= 0f);
            var flow = Object.FindObjectOfType<ViewerFlow>();
            while (flow.isInTransition) { CheckDeadline(deadline, "the dedicated viewer transition"); yield return null; }
            yield return null;
            // The click is driven through the game's selected VR controller and pointer event dispatcher.
            string originalLanguage = (string)State(full)["settings"]!["language"]!;
            if (mode == "save" && originalLanguage == "en")
                foreach (object? step in Click(full, 912f, 28f)) yield return step;
            if ((string)State(full)["settings"]!["language"]! != "ja")
                throw new InvalidDataException("The dedicated viewer did not select or restore Japanese.");

            if (mode == "save")
            {
                // Six built-in rows precede the external catalogue; derive the external row from the actual catalogue.
                JArray catalog = JArray.Parse(Encoding.UTF8.GetString(full.Runtime.Catalog()));
                int fileRow = Array.FindIndex(catalog.ToArray(), item => (string?)item["id"] == Source);
                if (fileRow < 0)
                    throw new InvalidDataException("The trial source is not in the dedicated viewer catalogue.");
                int rows = Math.Max(0, fileRow - 6);
                if (rows > 0)
                    foreach (object? step in Scroll(full, 0.12f, 0.5f, rows * 59f)) yield return step;
                foreach (object? step in Click(full, 90f, 151f + 59f * (fileRow - rows) + 29f)) yield return step;
                foreach (object? step in SetAdjustments(full, input)) yield return step;
                foreach (object? step in Save(full)) yield return step;
                foreach (object? step in SelectViewerPage(full, "sabers")) yield return step;
            }
            VerifySelection(full);
            if (mode == "restore")
                foreach (object? step in SwitchToEnglish(full)) yield return step;
            bool checkStick = mode == "save";
            var stickFull = checkStick ? new StickMeasurement() : null;
            if (stickFull != null)
                foreach (object? step in ProbeStick(full, stickFull)) yield return step;
            yield return new WaitForEndOfFrame();
            measured.Full = Capture(full, MenuCamera(), ImageNames[0], write);
            measured.Full.Stick = stickFull;
            foreach (object? step in ProbeSwing(full, measured.Full)) yield return step;
            var studioFull = new StudioMeasurement();
            foreach (object? step in ProbeStudio(full, MenuCamera(), ImageNames[2], input, studioFull, write, checkStick))
                yield return step;
            measured.StudioFull = studioFull;

            MethodInfoBack(flow, full);
            while (full.isActiveAndEnabled || flow.isInTransition)
            {
                CheckDeadline(deadline, "return from the dedicated viewer");
                yield return null;
            }

            MainEntry(main);
            var solo = (Button)AccessTools.Field(typeof(MainMenuViewController), "_soloButton").GetValue(main);
            var registration = ((IEnumerable)AccessTools.Field(typeof(GameplaySetup), "menus").GetValue(GameplaySetup.Instance))
                .Cast<object>().Single(menu => (string)AccessTools.Property(menu.GetType(), "Name").GetValue(menu) == "ScriptSaber");
            if ((MenuType)AccessTools.Property(registration.GetType(), "MenuType").GetValue(registration) != MenuType.Solo)
                throw new InvalidDataException("ScriptSaber is not registered exclusively for Solo.");

            ViewerPanel compact = null!;
            Tab mods = null!, peer = null!, entry = null!;
            for (int visit = 0; visit < 2; visit++)
            {
                solo.onClick.Invoke();
                GameplaySetupViewController setup;
                SoloFreePlayFlowCoordinator soloFlow;
                do
                {
                    CheckDeadline(deadline, "the Solo selection transition");
                    yield return null;
                    setup = Object.FindObjectOfType<GameplaySetupViewController>();
                    soloFlow = Object.FindObjectOfType<SoloFreePlayFlowCoordinator>();
                } while (setup == null || !setup.isActivated || !setup.canvasGroup.interactable ||
                    soloFlow == null || soloFlow.isInTransition);
                yield return null;
                var tabs = setup.GetComponentsInChildren<Tab>(true);
                entry = tabs.Single(t => t.TabName == "ScriptSaber");
                peer = tabs.Single(t => t.TabName == Peer);
                mods = entry.transform.parent.GetComponentInParent<Tab>(true);
                if (mods == null || mods != ((Transform)AccessTools.Field(typeof(GameplaySetup), "modsTab")
                    .GetValue(GameplaySetup.Instance)).GetComponent<Tab>() || !peer.transform.IsChildOf(mods.transform)
                    || entry.Selector == mods.Selector || !entry.IsVisible)
                    throw new InvalidDataException("The Solo entry must be a visible child of Mods alongside other mods.");
                if (!mods.isActiveAndEnabled)
                    foreach (object? step in ClickNative(Cell(mods))) yield return step;
                if (visit == 0)
                    foreach (object? step in CaptureEntry(entry.Selector, ImageNames[5], write)) yield return step;
                if (!entry.isActiveAndEnabled)
                    foreach (object? step in ClickNative(Cell(entry))) yield return step;
                yield return null;
                compact = setup.GetComponentsInChildren<ViewerPanel>().Single(panel => panel.IsSoloTab);
                if (!compact.transform.IsChildOf(entry.transform) || !compact.HasRuntime || compact.Runtime.Preview().Right <= 0f)
                    throw new InvalidDataException($"The selected tab did not host the compact viewer. Mount={((RectTransform)compact.transform.parent).rect}");
                if (visit != 0) break;
                foreach (object? step in Click(compact, 150f, 126f)) yield return step;
                foreach (object? step in Click(compact, 90f, 240f)) yield return step;
                var mixed = State(compact)["settings"]!["parts"]!;
                if ((string?)mixed[0] == Source || (string?)mixed[1] != Source || (string?)mixed[2] != Source)
                    throw new InvalidDataException($"The Solo blade selector did not preserve the grip and trail: {mixed}");
                foreach (object? step in Click(compact, 60f, 126f)) yield return step;
                foreach (object? step in ClickNative(Cell(peer))) yield return step;
                if (!peer.isActiveAndEnabled || compact.isActiveAndEnabled || compact.CanReceivePointer)
                    throw new InvalidDataException("Switching mods did not release the viewer.");
                foreach (object? step in ClickNative(mods.Selector.TextSegmentedControl.cells[0])) yield return step;
                AccessTools.DeclaredMethod(typeof(SinglePlayerLevelSelectionFlowCoordinator), "BackButtonWasPressed")
                    .Invoke(soloFlow, new object[] { setup });
                while (soloFlow.isActivated || !main.isActiveAndEnabled || Object.FindObjectOfType<MainFlowCoordinator>().isInTransition)
                {
                    CheckDeadline(deadline, "return from Solo");
                    yield return null;
                }
                MainEntry(main);
            }
            VerifySelection(compact);
            if ((string)State(compact)["settings"]!["language"]! != "ja")
                throw new InvalidDataException("The Solo tab did not load the language saved by the dedicated viewer.");
            if (mode == "restore")
                foreach (object? step in SwitchToEnglish(compact)) yield return step;
            if (mode == "hide")
            {
                foreach (object? step in SelectViewerPage(compact, "adjustments")) yield return step;
                foreach (object? step in Scroll(compact, 0.25f, 0.6f, 168f)) yield return step;
                // "Show trail" is adjustment row 8 (42 px rows from y = 151); aim at its centre after the actual scroll.
                float showTrail = 151f + 8.5f * 42f - ((float?)State(compact)["scroll"] ?? 0f);
                if (showTrail < 151f || showTrail > 461f)
                    throw new InvalidDataException($"The Show trail row is outside the Solo adjustments list: {showTrail}.");
                foreach (object? step in Click(compact, 102f, showTrail)) yield return step;
                foreach (object? step in SelectViewerPage(compact, "sabers")) yield return step;
            }
            if (mode == "reset")
                foreach (object? step in Click(compact, 610f, 441f)) yield return step;
            if (mode == "hide" || mode == "reset")
                foreach (object? step in Save(compact)) yield return step;

            JObject state = JObject.Parse(File.ReadAllText(StatePath));
            if ((string?)state["parts"]?[0] != Source || (string?)state["parts"]?[2] != Source)
                throw new InvalidDataException("Viewer Save did not persist the matching source selection.");
            JObject viewer = State(compact);
            string content = (string)viewer["partContentIds"]![0]!;
            var settings = (JObject?)state["adjustments"]?[content];
            measured.Appearance = ReadAppearance(settings);
            measured.Values = HasWidth(input) ? new[] { (double?)settings?["parameters"]?["width"] ?? 0.03d } : Array.Empty<double>();
            foreach (object? step in Scroll(compact, 0.18f, 0.72f, 120f)) yield return step;
            Camera camera = MenuCamera();
            Quaternion originalRotation = camera.transform.rotation;
            void FaceSoloPanel(Camera rendering)
            {
                if (rendering == camera)
                    camera.transform.rotation = Quaternion.LookRotation(World(compact, 0.5f, 0.5f) - camera.transform.position);
            }
            Camera.onPreCull += FaceSoloPanel;
            try
            {
                var stickCompact = checkStick ? new StickMeasurement() : null;
                if (stickCompact != null)
                    foreach (object? step in ProbeStick(compact, stickCompact)) yield return step;
                yield return new WaitForEndOfFrame();
                measured.Compact = Capture(compact, camera, ImageNames[1], write);
                measured.Compact.Stick = stickCompact;
                foreach (object? step in ProbeSwing(compact, measured.Compact)) yield return step;
                var studioCompact = new StudioMeasurement();
                foreach (object? step in ProbeStudio(compact, camera, ImageNames[3], input, studioCompact, write, checkStick))
                    yield return step;
                measured.StudioCompact = studioCompact;
            }
            finally
            {
                Camera.onPreCull -= FaceSoloPanel;
                camera.transform.rotation = originalRotation;
            }
            measured.PreviewPartCount = measured.Compact.ExhibitParts;

            foreach (object? step in ClickNative(mods.Selector.TextSegmentedControl.cells[0])) yield return step;
            yield return null;
            measured.PreviewRestored = !full.isActiveAndEnabled && !compact.isActiveAndEnabled
                && !compact.transform.Find("ScriptSaber world exhibit").gameObject.activeInHierarchy;
            measured.LaserPreserved = laserPreserved;
            measured.Hits = hits;
        }

        private IEnumerable SwitchToEnglish(ViewerPanel panel)
        {
            foreach (object? step in Click(panel, panel.IsSoloTab ? 792f : 912f, 28f)) yield return step;
            if ((string?)State(panel)["settings"]?["language"] != "en")
                throw new InvalidDataException("The laser did not switch the restored viewer to English.");
        }

        private IEnumerable SelectViewerPage(ViewerPanel panel, string page)
        {
            float x;
            switch (page)
            {
                case "sabers": x = panel.IsSoloTab ? 69f : 77f; break;
                case "adjustments": x = panel.IsSoloTab ? 196f : 223f; break;
                case "events": x = panel.IsSoloTab ? 322f : 368f; break;
                default: throw new ArgumentOutOfRangeException(nameof(page));
            }
            foreach (object? step in Click(panel, x, 84f)) yield return step;
            if ((string?)State(panel)["page"] != page)
                throw new InvalidDataException($"The viewer laser did not open the {page} tab.");
        }

        private IEnumerable Save(ViewerPanel panel)
        {
            foreach (object? step in Click(panel, panel.IsSoloTab ? 751f : 860f, panel.IsSoloTab ? 441f : 561f))
                yield return step;
            JObject state = State(panel);
            string expected = (string?)state["settings"]?["language"] == "ja" ? "設定を保存しました" : "Settings saved";
            if ((string?)state["status"] != expected)
                throw new InvalidDataException("Viewer Save did not report success: " + state["status"]);
        }

        private IEnumerable ProbeSwing(ViewerPanel panel, ScreenMeasurement screen)
        {
            foreach (object? step in SelectViewerPage(panel, "adjustments")) yield return step;
            float slower = panel.IsSoloTab ? 70f : 78f, faster = panel.IsSoloTab ? 176f : 200f;
            const float y = 126f;
            if (State(panel)["swingPlayback"]?.Type != JTokenType.Null)
                throw new InvalidDataException("Viewer did not start stopped.");
            var exhibit = panel.transform.Find("ScriptSaber world exhibit");
            var mesh = exhibit.GetComponentInChildren<MeshFilter>().sharedMesh;
            Vector3[] before = mesh.vertices;
            PreviewScene fit = panel.Runtime.Preview();
            if (fit.EyeX >= 0f || fit.EyeY != 0f || fit.EyeZ != 0f || fit.UpZ != 1f)
                throw new InvalidDataException("Viewer did not use the fixed upright view.");
            float left = fit.Left + (fit.Right - fit.Left) * 0.25f;
            float center = (fit.Left + fit.Right) * 0.5f;
            float middle = (fit.Top + fit.Bottom) * 0.5f;
            foreach (object? step in Click(panel, center, middle, left)) yield return step;
            PreviewScene turned = panel.Runtime.Preview();
            if (MeshTravel(before, mesh.vertices) <= 0.00001f || turned.Scale != fit.Scale || turned.EyeX != fit.EyeX)
                throw new InvalidDataException("Viewer laser drag did not turn the saber at a fixed fit.");
            foreach (object? step in Click(panel, left, middle, center)) yield return step;
            if (MeshTravel(before, mesh.vertices) > 0.00001f)
                throw new InvalidDataException("Viewer inverse laser drag did not restore the starting rotation.");
            before = mesh.vertices;
            foreach (object? step in Click(panel, faster, y)) yield return step;
            if ((double?)State(panel)["swingPlayback"]?["bpm"] != 15)
                throw new InvalidDataException("Viewer Faster did not start at 15 BPM.");
            float travel = 0f, until = Time.realtimeSinceStartup + 0.6f;
            do
            {
                yield return null;
                travel = Mathf.Max(travel, MeshTravel(before, mesh.vertices));
            } while (travel <= 0.00001f && Time.realtimeSinceStartup < until);
            screen.SwingTravel = travel;
            if (!(travel > 0.00001f))
                throw new InvalidDataException($"Viewer playback did not move the selected mesh: {travel}.");
            foreach (object? step in Click(panel, faster, y)) yield return step;
            if ((double?)State(panel)["swingPlayback"]?["bpm"] != 30)
                throw new InvalidDataException("Viewer Faster did not double the tempo.");
            foreach (object? step in Click(panel, slower, y)) yield return step;
            if ((double?)State(panel)["swingPlayback"]?["bpm"] != 15)
                throw new InvalidDataException("Viewer Slower did not halve the tempo.");
            foreach (object? step in Click(panel, slower, y)) yield return step;
            yield return null;
            PreviewScene stopped = panel.Runtime.Preview();
            if (State(panel)["swingPlayback"]?.Type != JTokenType.Null || stopped.Speed != 0f ||
                stopped.TrailCount != 0 || !mesh.vertices.SequenceEqual(before))
                throw new InvalidDataException("Viewer did not stop upright with zero speed and no trails.");
            foreach (object? step in SelectViewerPage(panel, "sabers")) yield return step;
        }

        private IEnumerable ProbeStick(ViewerPanel panel, StickMeasurement result)
        {
            const float tolerance = 0.00001f;
            var mesh = panel.transform.Find("ScriptSaber world exhibit").GetComponentInChildren<MeshFilter>().sharedMesh;
            Vector3[] before = mesh.vertices;
            target = panel.gameObject;
            try
            {
                int previousHits = hits;
                aim = World(panel, 0.5f, -0.25f);
                horizontalStick = 1f;
                yield return null;
                yield return null;
                result.OutsideTravel = MeshTravel(before, mesh.vertices);
                if (hits != previousHits || !(result.OutsideTravel <= tolerance))
                    throw new InvalidDataException($"The off-panel stick check did not stay still: hits={hits - previousHits}, travel={result.OutsideTravel}, {lastRay}.");

                aim = World(panel, 0.75f, 0.5f);
                horizontalStick = 0.1f;
                yield return null;
                yield return null;
                result.DeadZoneTravel = MeshTravel(before, mesh.vertices);
                if (hits == previousHits || !(result.DeadZoneTravel <= tolerance))
                    throw new InvalidDataException($"The on-panel stick dead zone check failed: hits={hits - previousHits}, travel={result.DeadZoneTravel}, {lastRay}.");

                horizontalStick = 1f;
                float until = Time.realtimeSinceStartup + 0.2f;
                do { yield return null; } while (Time.realtimeSinceStartup < until);
                result.Travel = MeshTravel(before, mesh.vertices);
                if (!(result.Travel > tolerance))
                    throw new InvalidDataException($"The on-panel stick did not turn the displayed mesh: travel={result.Travel}, {lastRay}.");
            }
            finally
            {
                horizontalStick = 0f;
                target = null;
            }
        }

        private static float MeshTravel(Vector3[] before, Vector3[] current)
        {
            float travel = 0f;
            for (int i = 0; i < current.Length; i++)
                travel = Mathf.Max(travel, Vector3.Distance(before[i], current[i]));
            return travel;
        }

        private IEnumerable ProbeStudio(ViewerPanel panel, Camera camera, string image, byte[] input,
            StudioMeasurement result, Action<string, byte[]> write, bool checkStick)
        {
            JObject before = State(panel);
            foreach (object? step in Click(panel, panel.IsSoloTab ? 468f : 533f, panel.IsSoloTab ? 441f : 561f))
                yield return step;
            var child = State(panel)["studio"] as JObject
                ?? throw new InvalidDataException("The viewer laser did not open the Studio child.");
            result.SourceMatched = (string?)child["source"] == Encoding.UTF8.GetString(input);
            result.Steps = (int?)child["steps"] ?? 0;
            if (!result.SourceMatched || result.Steps < 1 || (int?)child["diagnostics"] != 0 ||
                child["swingPlayback"]?.Type != JTokenType.Null)
                throw new InvalidDataException("Studio did not open the current source and its geometry steps.");
            if (panel.IsSoloTab)
            {
                foreach (object? step in Click(panel, 217f, 65f)) yield return step;
                if ((string?)State(panel)["studio"]?["page"] != "preview")
                    throw new InvalidDataException("The laser did not open the compact Studio preview.");
            }
            PreviewScene scene = panel.Runtime.Preview();
            result.Meshes = scene.MeshCount;
            if (scene.Studio == 0 || scene.Visible == 0 || result.Meshes == 0)
                throw new InvalidDataException("Studio preview geometry was not published to the menu host.");
            var stick = checkStick ? new StickMeasurement() : null;
            if (stick != null)
                foreach (object? step in ProbeStick(panel, stick)) yield return step;
            yield return new WaitForEndOfFrame();
            result.Screen = Capture(panel, camera, image, write);
            result.Screen.Stick = stick;
            foreach (object? step in Click(panel, panel.IsSoloTab ? 392f : 904f, 109f))
                yield return step;
            PreviewScene material = panel.Runtime.Preview();
            if ((string?)State(panel)["studio"]?["displayMode"] != "material"
                || material.Studio == 0 || material.TrailCount != 0 || material.MeshCount > 1
                || (material.Visible != 0) != (material.MeshCount == 1))
                throw new InvalidDataException("The FPFC laser did not select the Studio Material mode.");
            result.MaterialMeshes = material.MeshCount;
            if (material.MeshCount == 1)
            {
                MeshInfo sphere = panel.Runtime.Mesh(RuntimeSession.Right, 0, preview: true).Info;
                if (sphere.VertexCount != 559 || sphere.IndexCount != 2880)
                    throw new InvalidDataException("Studio Material did not publish the sphere mesh.");
                yield return new WaitForEndOfFrame();
                result.MaterialScreen = Capture(panel, camera, image.Replace("studio-", "studio-material-"), write);
            }
            float first = panel.IsSoloTab ? 68f : 570f;
            foreach (object? step in Click(panel, first, 170f)) yield return step;
            if ((int?)State(panel)["studio"]?["stop"] != 0)
                throw new InvalidDataException("Studio First did not return to the start.");
            foreach (object? step in Click(panel, panel.IsSoloTab ? 385f : 885f, 170f)) yield return step;
            if ((int?)State(panel)["studio"]?["stop"] != result.Steps)
                throw new InvalidDataException("Studio Last did not restore the final operation.");
            foreach (object? step in Click(panel, panel.IsSoloTab ? 578f : 698f, 28f)) yield return step;
            JObject after = State(panel);
            result.Returned = after["studio"]?.Type == JTokenType.Null && panel.Runtime.Preview().Studio == 0
                && JToken.DeepEquals(before["page"], after["page"])
                && JToken.DeepEquals(before["settings"], after["settings"])
                && JToken.DeepEquals(before["partContentIds"], after["partContentIds"]);
            if (!result.Returned)
                throw new InvalidDataException("Studio Back did not restore the viewer and its selection.");
        }

        private static void MethodInfoBack(ViewerFlow flow, ViewerPanel full) =>
            AccessTools.DeclaredMethod(typeof(ViewerFlow), "BackButtonWasPressed").Invoke(flow,
                new object[] { full.GetComponentInParent<ViewerView>() });

        private static Button MainEntry(MainMenuViewController main)
        {
            bool IsEntry(Button button) => button.GetComponentsInChildren<TMP_Text>(true)
                .Any(label => string.Equals(label.text, "ScriptSaber", StringComparison.OrdinalIgnoreCase));
            var entries = Object.FindObjectsOfType<Button>().Where(IsEntry).ToArray();
            if (entries.Length != 1 || main.GetComponentsInChildren<Button>(true).Any(IsEntry) ||
                !entries[0].GetComponentsInParent<MonoBehaviour>().Any(parent => parent.GetType().Name == "MenuButtonsViewController"))
                throw new InvalidDataException($"Expected one left-pane mod button and no front button, found {entries.Length} active.");
            return entries[0];
        }

        private static SegmentedControlCell Cell(Tab tab)
        {
            var tabs = (IEnumerable)AccessTools.Field(typeof(TabSelector), "tabs").GetValue(tab.Selector);
            int index = Array.IndexOf(tabs.Cast<Tab>().Where(t => t.IsVisible).ToArray(), tab);
            return tab.Selector.TextSegmentedControl.cells[index];
        }

        private static Vector3 CanvasPoint(Component control, float offset = 0f)
        {
            var rect = (RectTransform)control.transform;
            Canvas canvas = rect.GetComponentInParent<Canvas>();
            Transform root = canvas.rootCanvas.transform;
            var point = root.InverseTransformPoint(rect.TransformPoint(rect.rect.center + Vector2.right * (offset * rect.rect.width)));
            var settings = new CurvedCanvasSettingsHelper().GetCurvedCanvasSettings(canvas);
            return root.TransformPoint(settings == null ? point : settings.TransformPointFromCanvasTo3D(point));
        }

        private static IEnumerable CaptureEntry(Component control, string image, Action<string, byte[]> write)
        {
            Camera camera = MenuCamera();
            Quaternion rotation = camera.transform.rotation;
            void Face(Camera current)
            {
                if (current == camera) camera.transform.rotation = Quaternion.LookRotation(CanvasPoint(control) - camera.transform.position);
            }
            Camera.onPreCull += Face;
            try
            {
                yield return new WaitForEndOfFrame();
                Texture2D shot = ScreenCapture.CaptureScreenshotAsTexture();
                try { write(image, MotionCapture.EncodeDisplayPng(shot, shot.GetPixels32())); }
                finally { Object.Destroy(shot); }
            }
            finally
            {
                Camera.onPreCull -= Face;
                camera.transform.rotation = rotation;
            }
        }

        private IEnumerable ClickNative(Component control)
        {
            target = control.gameObject;
            int before = hits;
            foreach (float offset in new[] { 0f, -0.25f, 0.25f })
            {
                aim = CanvasPoint(control, offset);
                yield return null;
                yield return null;
                if (hits != before) break;
            }
            if (hits == before)
                throw new InvalidDataException($"The native laser missed {control.name} at {aim}, {((RectTransform)control.transform).rect}, {lastRay}.");
            down = true;
            yield return null;
            down = false;
            yield return null;
            target = null;
            yield return null;
            yield return null;
        }

        private static void VerifySelection(ViewerPanel panel)
        {
            JObject state = State(panel);
            if ((string?)state["settings"]?["parts"]?[0] != Source
                || (string?)state["settings"]?["parts"]?[1] != Source
                || (string?)state["settings"]?["parts"]?[2] != Source
                || state["partContentIds"]?[0]?.Type != JTokenType.String)
                throw new InvalidDataException($"The {(panel.IsSoloTab ? "Solo tab" : "dedicated viewer")} did not load the selected work. {state}");
        }

        private static JObject State(ViewerPanel panel) => JObject.Parse(Encoding.UTF8.GetString(panel.Runtime.State()));
        private static bool HasWidth(byte[] input) => Encoding.UTF8.GetString(input).Contains("param width =");

        private IEnumerable SetAdjustments(ViewerPanel full, byte[] input)
        {
            foreach (object? step in SelectViewerPage(full, "adjustments")) yield return step;
            float Slider(float amount) => 25f + 395.2f * amount;
            float offset = 0f;
            float Row(int index) => 172f + 42f * index - offset;
            foreach (object? step in Click(full, Slider(0.4f), Row(1), Slider(0.33f))) yield return step;
            foreach (object? step in Click(full, Slider(0.4f), Row(2))) yield return step;
            foreach (object? step in Click(full, Slider(0.4f), Row(6))) yield return step;
            foreach (object? step in Click(full, Slider(0.45f), Row(7))) yield return step;
            foreach (object? step in Click(full, 180f, Row(9))) yield return step;
            offset = HasWidth(input) ? 200f : 116f;
            foreach (object? step in Scroll(full, 0.2f, 0.5f, offset)) yield return step;
            foreach (object? step in Click(full, Slider(74f / 255f), Row(10))) yield return step;
            foreach (object? step in Click(full, Slider(182f / 255f), Row(11))) yield return step;
            foreach (object? step in Click(full, Slider(222f / 255f), Row(12))) yield return step;
            if (HasWidth(input))
                foreach (object? step in Click(full, Slider(0.5f), Row(14))) yield return step;
            // Toggle a game event via the same viewer and restore it before the gameplay observation.
            foreach (object? step in SelectViewerPage(full, "events")) yield return step;
            foreach (object? step in Click(full, 180f, 130f)) yield return step;
            if ((bool)State(full)["settings"]!["events"]![0]!)
                throw new InvalidDataException("The viewer did not disable the selected event kind: " + State(full));
            foreach (object? step in Click(full, 180f, 130f)) yield return step;
        }

        private static SaberAppearance ReadAppearance(JObject? settings)
        {
            var rgb = settings?["trailColor"] as JArray;
            uint? color = rgb?.Count == 3 ? (uint?)(((uint)rgb[0] << 16) | ((uint)rgb[1] << 8) | (uint)rgb[2]) : null;
            return new SaberAppearance((int?)settings?["thickness"] ?? 100, (int?)settings?["length"] ?? 100,
                (int?)settings?["trailLength"] ?? 100, (int?)settings?["trailOpacity"] ?? 100,
                color, (bool?)settings?["trailVisible"] ?? true);
        }

        private IEnumerable Click(ViewerPanel panel, float x, float y, float? dragFrom = null)
        {
            target = panel.gameObject;
            float w = panel.IsSoloTab ? 840f : 960f, h = panel.IsSoloTab ? 480f : 600f;
            aim = World(panel, (dragFrom ?? x) / w, y / h);
            int before = hits;
            yield return null;
            down = true;
            yield return null;
            if (dragFrom.HasValue)
            {
                aim = World(panel, x / w, y / h);
                yield return null;
                yield return null;
            }
            down = false;
            yield return null;
            yield return null;
            target = null;
            if (hits == before)
                throw new InvalidDataException($"The game laser did not hit {panel.name} at ({x}, {y}).");
        }

        private static Vector3 World(ViewerPanel panel, float x, float y)
        {
            Rect bounds = panel.Bounds.rect;
            return panel.Bounds.TransformPoint(panel.Surface.Bend(bounds.xMin + x * bounds.width, bounds.yMax - y * bounds.height));
        }

        private IEnumerable Scroll(ViewerPanel panel, float x, float y, float pixels)
        {
            target = panel.gameObject;
            aim = World(panel, x, y);
            yield return null;
            yield return null;
            var before = panel.Runtime.UiMesh(panel.TargetPane).Vertices;
            int hitsBefore = hits;
            scroll = -pixels / 40f;
            yield return null;
            scroll = 0f;
            yield return null;
            target = null;
            var after = panel.Runtime.UiMesh(panel.TargetPane).Vertices;
            if (before.SequenceEqual(after))
                throw new InvalidDataException($"The viewer did not scroll through the stock pointer. Hits={hits - hitsBefore}; ray {lastRay}.");
        }

        private static Camera MenuCamera() => Camera.main ?? Object.FindObjectsOfType<Camera>().First(candidate =>
            candidate.isActiveAndEnabled && candidate.targetTexture == null && !candidate.stereoEnabled);

        private static float CheckPointer(ViewerPanel panel, Camera camera)
        {
            var settings = new CurvedCanvasSettingsHelper().GetCurvedCanvasSettings(panel.GetComponentInParent<Canvas>());
            float worst = 0f;
            Rect rect = panel.Bounds.rect;
            foreach (float x in new[] { 0.01f, 0.5f, 0.99f })
            {
                var expected = new Vector2(x, 0.5f);
                Vector3 world = World(panel, x, expected.y);
                if (settings != null)
                {
                    Vector3 stock = settings.TransformPointFromCanvasTo3D(new Vector2(rect.xMin + rect.width * x, rect.center.y));
                    if ((stock - panel.Bounds.InverseTransformPoint(world)).magnitude > 0.01f)
                        throw new InvalidDataException("The panel does not follow the game's canvas.");
                }
                var ray = new Ray(camera.transform.position, world - camera.transform.position);
                if (!panel.Surface.Intersect(panel.Bounds, ray, out float distance, out _))
                    throw new InvalidDataException("The pointer missed the curved panel.");
                worst = Mathf.Max(worst, (panel.Point(ray.GetPoint(distance)) - expected).magnitude);
            }
            if (panel.Surface.Radius <= 0f || !(worst < 0.001f))
                throw new InvalidDataException($"Invalid viewer radius or pointer error: {panel.Surface.Radius}, {worst}");
            return worst;
        }

        private static ScreenMeasurement Capture(ViewerPanel panel, Camera camera, string image, Action<string, byte[]> write)
        {
            MeshRenderer ui = panel.transform.Find("ScriptSaber vector UI").GetComponent<MeshRenderer>();
            Material[] batches = ui.sharedMaterials;
            Texture[] atlas = batches.Select(batch => batch.GetTexture("_Atlas")).Where(texture => texture != null).Distinct().ToArray();
            var parts = panel.transform.Find("ScriptSaber world exhibit").GetComponentsInChildren<MeshRenderer>();
            // Measure against the curved screen under each vertex, not the center of a different pane.
            float minDepth = float.PositiveInfinity;
            foreach (MeshRenderer part in parts)
            {
                if (!part.enabled || part.forceRenderingOff) continue;
                Matrix4x4 toPanel = panel.Bounds.worldToLocalMatrix * part.localToWorldMatrix;
                foreach (Vector3 vertex in part.GetComponent<MeshFilter>().sharedMesh.vertices)
                {
                    Vector3 point = toPanel.MultiplyPoint3x4(vertex);
                    float radius = panel.Surface.Radius;
                    var radial = new Vector2(point.x, point.z + radius);
                    float depth = radius - radial.magnitude;
                    minDepth = Mathf.Min(minDepth, depth * Mathf.Abs(panel.Bounds.lossyScale.x));
                }
            }
            var result = new ScreenMeasurement
            {
                Radius = panel.Surface.Radius,
                MaxPointerError = CheckPointer(panel, camera),
                CameraSamples = camera.allowMSAA ? QualitySettings.antiAliasing : 0,
                FrameMs = Time.unscaledDeltaTime * 1000f,
                Batches = batches.Length,
                GlyphBatches = batches.Count(batch => batch.GetTexture("_Atlas") != null),
                R8Pages = atlas.Count(texture => texture is Texture2D page && page.format == TextureFormat.R8),
                ExhibitParts = parts.Count(part => part.enabled && !part.forceRenderingOff),
                ExhibitDepth = float.IsPositiveInfinity(minDepth) ? 0f : minDepth,
                ClippedBatches = batches.Count(batch =>
                {
                    Vector4 clip = batch.GetVector("_ClipRect");
                    return clip.x > 0 && clip.y > 0 && clip.z < (panel.IsSoloTab ? 840 : 960) && clip.w < (panel.IsSoloTab ? 480 : 600);
                }),
            };

            if (panel.IsSoloTab)
            {
                var mount = (RectTransform)panel.Bounds.parent;
                Transform root = mount.GetComponentInParent<Canvas>().rootCanvas.transform;
                var center = root.InverseTransformPoint(mount.TransformPoint(mount.rect.center));
                Vector3 front = -panel.Bounds.forward;
                Vector3 eye = camera.transform.position - panel.Bounds.position;
                Vector3 tangent = (CanvasPoint(mount) - root.position) + root.forward *
                    (panel.Surface.Radius * panel.Bounds.lossyScale.x);
                result.TangentError = Vector3.Angle(Vector3.ProjectOnPlane(tangent, root.up), -front);
                result.PlayerAngle = Vector3.Angle(Vector3.ProjectOnPlane(front, Vector3.up), Vector3.ProjectOnPlane(eye, Vector3.up));
                result.CanvasOffset = center.x;
                result.PanelYaw = Mathf.DeltaAngle(0f, panel.Bounds.eulerAngles.y);
                if (result.TangentError > 0.1f || Vector3.Distance(CanvasPoint(mount), panel.Bounds.position) > 0.005f)
                    throw new InvalidDataException($"Tab does not follow the stock canvas: {result.TangentError}°, {center}.");
            }
            Texture2D shot = ScreenCapture.CaptureScreenshotAsTexture();
            try
            {
                Vector3[] corners = { World(panel, 0f, 0f), World(panel, 1f, 0f), World(panel, 0f, 1f), World(panel, 1f, 1f) };
                if (corners.Select(camera.WorldToScreenPoint).Any(corner => corner.z <= 0f || corner.x < 0f || corner.y < 0f
                    || corner.x >= shot.width || corner.y >= shot.height))
                    throw new InvalidDataException("The FPFC camera does not contain the entire viewer panel.");
                // Read the title's displayed pixels from the game's FPFC framebuffer.
                Vector3 a = camera.WorldToScreenPoint(World(panel, 0.01f, 0.02f));
                Vector3 b = camera.WorldToScreenPoint(World(panel, 0.24f, 0.095f));
                Color32[] pixels = shot.GetPixels32();
                for (int y = Mathf.Max(0, (int)Math.Min(a.y, b.y)); y < Mathf.Min(shot.height, (int)Math.Max(a.y, b.y)); y++)
                    for (int x = Mathf.Max(0, (int)Math.Min(a.x, b.x)); x < Mathf.Min(shot.width, (int)Math.Max(a.x, b.x)); x++)
                    {
                        Color32 pixel = pixels[y * shot.width + x];
                        if (pixel.r > 130 && pixel.g > 130 && pixel.b > 130) result.GlyphPixels++;
                    }
                write(image, MotionCapture.EncodeDisplayPng(shot, pixels));
            }
            finally
            {
                Object.Destroy(shot);
            }
            if (result.Batches < 2 || result.GlyphBatches < 1 || result.GlyphPixels < 5 || result.R8Pages < 1
                || result.ExhibitParts < 1 || result.ExhibitDepth <= 0.01f || result.ClippedBatches < 1)
                throw new InvalidDataException("The FPFC viewer measurement was incomplete: " + Newtonsoft.Json.JsonConvert.SerializeObject(result));
            return result;
        }

        private static void AimController(VRInputModule __instance)
        {
            if (active?.target == null) return;
            VRController selected = __instance.vrPointer.lastSelectedVrController;
            if (selected == null || selected.viewAnchorTransform == null) return;
            active.controller = selected;
            Transform anchor = selected.viewAnchorTransform;
            active.position = anchor.position;
            active.rotation = anchor.rotation;
            anchor.rotation = Quaternion.LookRotation(active.aim - anchor.position);
        }

        private static void RestoreController()
        {
            if (active?.controller == null) return;
            active.controller.viewAnchorTransform.SetPositionAndRotation(active.position, active.rotation);
            active.controller = null;
        }

        private static void Trigger(VRController __instance, ref float __result)
        {
            if (active?.controller == __instance) __result = active.down ? 1f : 0f;
        }

        private float ReadHorizontalStick(VRController selected) =>
            selected == controller ? horizontalStick : readHorizontalStick(selected);

        private static void ScrollInput(object __result)
        {
            if (active?.controller == null || active.scroll == 0f) return;
            object button = AccessTools.Method(__result.GetType(), "GetButtonState").Invoke(__result,
                new object[] { PointerEventData.InputButton.Left });
            object state = AccessTools.Property(button.GetType(), "eventData").GetValue(button);
            var data = (PointerEventData)AccessTools.Field(state.GetType(), "buttonData").GetValue(state);
            data.scrollDelta = new Vector2(0f, active.scroll);
        }

        private static void MeasureRay(VRPointer __instance, PointerEventData __0)
        {
            if (active?.target == null) return;
            var hit = __0.pointerCurrentRaycast;
            active.lastRay = $"name={hit.gameObject?.name ?? "none"} parent={hit.gameObject?.transform.parent?.name} text={hit.gameObject?.GetComponent<TMP_Text>()?.text}, position={hit.worldPosition}, scroll={__0.scrollDelta}, target={active.target.name}";
            if (hit.gameObject == null || !hit.gameObject.transform.IsChildOf(active.target.transform)) return;
            active.hits++;
            Transform? laser = active.controller?.viewAnchorTransform.Find("Laser");
            if (laser == null)
            {
                object pointer = AccessTools.Field(typeof(VRPointer), "_laserPointer").GetValue(__instance);
                if (pointer is Component component) laser = component.transform;
            }
            active.laserPreserved &= laser != null && laser.gameObject.activeInHierarchy;
        }

        private static void CheckDeadline(float deadline, string step)
        {
            if (Time.realtimeSinceStartup >= deadline) throw new TimeoutException($"Could not observe {step}.");
        }

        public void Dispose()
        {
            RestoreController();
            ViewerMenu.ReadHorizontalStick = readHorizontalStick;
            harmony.UnpatchSelf();
            GameplaySetup.Instance.RemoveTab(Peer);
            active = null;
        }
    }
}
