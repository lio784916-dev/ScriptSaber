using System;
using System.Collections;
using System.IO;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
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
        private static readonly string UserDirectory = Path.Combine(UnityGame.UserDataPath, "ScriptSaber");
        internal static readonly string[] ImageNames = {
            "menu-left.png", "menu-mods.png", "viewer-left.png", "viewer-main.png", "viewer-right.png",
            "viewer-solo.png", "source-main.png", "source-right.png", "gameplay-mod-off.png"
        };
        private const string Peer = "Harness";
        private static SaberMenuProbe? active;

        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.ViewerInput");
        private readonly Func<VRController, Vector2> readStick;
        private GameObject? target;
        private VRController? controller;
        private Vector3 position;
        private Quaternion rotation;
        private Vector3 aim;
        private Vector3 hitPosition;
        private bool down;
        private float scroll;
        private Vector2 stickAxis;
        private int hits;
        private string lastRay = "no pointer frame";
        private bool laserPreserved = true;


        internal sealed class Measurements
        {
            internal byte[] AppliedSource = Array.Empty<byte>();
            public string Mode { get; set; } = "";
            public string ParentSha256 { get; set; } = "";
            public string ParentContentId { get; set; } = "";
            public string AppliedContentId { get; set; } = "";
            public string AdjustedContentIdBefore { get; set; } = "";
            public string? AdjustedContentId { get; set; }
            public JObject? Adjustments { get; set; }
            public bool LeftToggleVerified { get; set; }
            public bool PreviewColorOverrideVerified { get; set; }
            public bool SoloOffVerified { get; set; }
            public bool SoloOnVerified { get; set; }
            public bool SoloTabsVerified { get; set; }
            public bool PreviewReleased { get; set; }
            public bool LaserPreserved { get; set; }
            public int Hits { get; set; }
            public int SourceSteps { get; set; }
            public ScreenMeasurement? Left { get; set; }
            public ScreenMeasurement? Main { get; set; }
            public ScreenMeasurement? Right { get; set; }
            public ScreenMeasurement? Solo { get; set; }
            public ScreenMeasurement? SourceMain { get; set; }
            public ScreenMeasurement? SourceRight { get; set; }
            public StickMeasurement? Stick { get; set; }
        }

        internal sealed class ScreenMeasurement
        {
            public int Batches { get; set; }
            public int GlyphBatches { get; set; }
            public int BrightPixels { get; set; }
            public int R8Pages { get; set; }
            public int MainExhibitParts { get; set; }
            public float Radius { get; set; }
            public float CurveError { get; set; }
            public float MaxPointerError { get; set; }
            public float ClearanceMetres { get; set; }
            public bool? GridActive { get; set; }
            public float? GridPanelClearanceMetres { get; set; }
            public float? GridExhibitClearanceMetres { get; set; }
            public float[] PanelCenter { get; set; } = Array.Empty<float>();
            public float[] PanelForward { get; set; } = Array.Empty<float>();
            public float[] CameraPosition { get; set; } = Array.Empty<float>();
            public float[] CameraForward { get; set; } = Array.Empty<float>();
            public float AimAngle { get; set; }
            public int CameraSamples { get; set; }
            public float FrameMs { get; set; }
            public float? SwingTravel { get; set; }
        }

        internal sealed class StickMeasurement
        {
            public float LeftTravel { get; set; }
            public float RightTravel { get; set; }
            public float? DeadZoneTravel { get; set; }
            public float MainTravel { get; set; }
            public float ZoomScaleRatio { get; set; }
            public float ZoomClearance { get; set; }
        }

        internal SaberMenuProbe()
        {
            if (active != null) throw new InvalidOperationException("A menu probe is already active.");
            readStick = ViewerMenu.ReadStick;
            try
            {
                active = this;
                ViewerMenu.ReadStick = ReadStick;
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


        internal IEnumerable Run(string mode, byte[] input, float deadline, Measurements measured, Action<string, byte[]> write)
        {
            measured.Mode = mode;
            string parentHash = Hash(input);
            string parentId = ContentId(input);
            string derivative = DerivativePath(parentId);
            var mainMenu = MainMenu();
            yield return new WaitForSecondsRealtime(0.8f);
            Button entry = MainEntry(mainMenu);
            foreach (object? step in CaptureEntry(entry, "menu-left.png", write)) yield return step;
            foreach (object? step in ClickNative(entry)) yield return step;

            ViewerPanel[] panes;
            ViewerFlow flow;
            do
            {
                CheckDeadline(deadline, "the three viewer panes");
                yield return null;
                flow = Object.FindObjectOfType<ViewerFlow>();
                panes = Object.FindObjectsOfType<ViewerPanel>().Where(panel => !panel.IsSoloTab).ToArray();
            } while (flow == null || !flow.isActivated || flow.isInTransition
                || panes.Length != 3 || panes.Any(panel => !panel.CanReceivePointer));
            ViewerPanel main = panes.Single(panel => panel.TargetPane == Pane.Main);
            ViewerPanel left = panes.Single(panel => panel.TargetPane == Pane.Left);
            ViewerPanel right = panes.Single(panel => panel.TargetPane == Pane.Right);
            if (panes.Any(panel => panel.Runtime != main.Runtime))
                throw new InvalidDataException("The flow panes do not share a viewer session.");

            if (mode == "save")
            {
                if (File.Exists(derivative))
                    throw new InvalidDataException("Save requires a clean adjusted directory.");
                foreach (object? step in VerifyPreviewColorOverride(main, measured)) yield return step;
                foreach (object? step in Click(left, 0.5f * Width(left), 30f + 3f * (36f + 6f))) yield return step;
                JArray catalog = JArray.Parse(Encoding.UTF8.GetString(right.Runtime.Catalog()));
                int index = catalog.ToList().FindIndex(item => (string?)item["id"] == Source);
                if (index < 0) throw new InvalidDataException("The trial source is missing from the catalog.");
                const float rowHeight = 59f;
                float center = BodyTop(right) + index * rowHeight + (rowHeight - 4f) / 2f;
                float listBottom = Height(right) - 24f;
                float visibleCenter = center - ScrollOffset(right);
                if (visibleCenter >= listBottom)
                    foreach (object? step in Scroll(right, 0.5f, 0.5f, visibleCenter - (listBottom - rowHeight))) yield return step;
                foreach (object? step in Click(right, (28f + Width(right) - 35f) / 2f, center - ScrollOffset(right))) yield return step;
                foreach (object? step in SetAdjustments(right, input)) yield return step;
            }

            byte[] applied = File.ReadAllBytes(derivative);
            VerifySelection(main, applied, adjusted: true);
            VerifySettings(main, true);
            if ((string?)State(main)["settings"]?["language"] != "ja")
                throw new InvalidDataException("The viewer did not save or restore Japanese.");
            measured.AdjustedContentIdBefore = ContentId(applied);

            foreach (object? step in SetEnabled(left, false)) yield return step;
            foreach (object? step in SetEnabled(left, true)) yield return step;
            measured.LeftToggleVerified = true;
            foreach (object? step in SelectPage(right, "sabers")) yield return step;
            var stick = new StickMeasurement();
            foreach (object? step in ProbeStick(main, left, right, stick)) yield return step;
            measured.Stick = stick;
            foreach (object? step in Measure(left, main, "viewer-left.png", write, value => measured.Left = value)) yield return step;
            foreach (object? step in Measure(main, main, "viewer-main.png", write, value => measured.Main = value)) yield return step;
            foreach (object? step in Measure(right, main, "viewer-right.png", write, value => measured.Right = value)) yield return step;
            foreach (object? step in ProbeSwing(main, measured.Main!)) yield return step;
            foreach (object? step in ProbeSource(main, right, applied, measured, write)) yield return step;

            MethodInfoBack(flow, main);
            while (flow.isActivated || flow.isInTransition || panes.Any(panel => panel.CanReceivePointer))
            {
                CheckDeadline(deadline, "return from the dedicated viewer");
                yield return null;
            }
            if (Grid(main).gameObject.activeInHierarchy)
                throw new InvalidDataException("Leaving the dedicated viewer did not hide the world grid.");

            ViewerPanel compact = null!;
            Tab mods = null!, peer = null!, soloEntry = null!;
            SoloFreePlayFlowCoordinator soloFlow = null!;
            GameplaySetupViewController setup = null!;
            for (int visit = 0; visit < 2; visit++)
            {
                foreach (object? step in OpenSolo(deadline, (panel, nativeMods, other, tab, selection, selectionFlow) =>
                {
                    (compact, mods, peer, soloEntry, setup, soloFlow) = (panel, nativeMods, other, tab, selection, selectionFlow);
                }, visit == 0 ? write : null)) yield return step;
                VerifySelection(compact, applied, adjusted: true);
                VerifySettings(compact, true);
                if (visit != 0) break;
                foreach (object? step in ClickNative(Cell(peer))) yield return step;
                if (!peer.isActiveAndEnabled || compact.CanReceivePointer || Exhibit(compact).gameObject.activeInHierarchy
                    || Grid(compact).gameObject.activeInHierarchy)
                    throw new InvalidDataException("Switching Mods tabs did not release the Solo viewer.");
                foreach (object? step in ExitSolo(deadline, soloFlow, setup, mods, mainMenu)) yield return step;
                MainEntry(mainMenu);
            }

            // The far right of the Solo strip must still be Events. It would be Source with four tabs.
            foreach (string page in new[] { "adjustments", "events", "sabers" })
                foreach (object? step in SelectPage(compact, page)) yield return step;
            measured.SoloTabsVerified = (string?)State(compact)["page"] == "sabers" && soloEntry.isActiveAndEnabled;
            if (mode == "hide")
            {
                foreach (object? step in SelectPage(compact, "adjustments")) yield return step;
                foreach (object? step in Click(compact, 600f, RowCenter(compact, 5))) yield return step;
                applied = File.ReadAllBytes(derivative);
            }
            if (mode == "reset")
            {
                foreach (object? step in SelectPage(compact, "events")) yield return step;
                foreach (object? step in Click(compact, 510f, BodyTop(compact) + 19f)) yield return step;
                if ((bool?)SavedSettings()["events"]?[0] != false)
                    throw new InvalidDataException("Reset needs an event disabled before the click.");
                foreach (object? step in Click(compact, 240f, 29f)) yield return step;
                if (File.Exists(derivative) || !SavedSettings()["events"]!.Values<bool>().All(enabled => enabled))
                    throw new InvalidDataException("Reset did not remove the derivative and restore game events.");
                applied = input;
            }
            VerifySelection(compact, applied, adjusted: mode != "reset");
            foreach (object? step in SelectPage(compact, "sabers")) yield return step;
            foreach (object? step in Measure(compact, compact, "viewer-solo.png", write, value => measured.Solo = value)) yield return step;
            foreach (object? step in ProbeSwing(compact, measured.Solo!)) yield return step;

            measured.ParentSha256 = Hash(File.ReadAllBytes(Path.Combine(UserDirectory, Source)));
            if (measured.ParentSha256 != parentHash)
                throw new InvalidDataException("Adjusting the selected work changed the original file.");
            measured.ParentContentId = parentId;
            measured.AppliedContentId = ContentId(applied);
            measured.AdjustedContentId = mode == "reset" ? null : measured.AppliedContentId;
            measured.Adjustments = mode == "reset" ? null : ReadAdjustments(applied, parentId);
            measured.AppliedSource = applied;

            if (mode == "save")
            {
                foreach (object? step in SetEnabled(compact, false)) yield return step;
                measured.SoloOffVerified = true;
            }
            foreach (object? step in ExitSolo(deadline, soloFlow, setup, mods, mainMenu,
                () => measured.PreviewReleased = !compact.CanReceivePointer && !Exhibit(compact).gameObject.activeInHierarchy
                    && !Grid(compact).gameObject.activeInHierarchy))
                yield return step;
            measured.LaserPreserved = laserPreserved;
            measured.Hits = hits;
        }

        internal IEnumerable EnableFromSolo(float deadline, Measurements measured)
        {
            MainMenuViewController mainMenu = MainMenu();
            ViewerPanel compact = null!;
            Tab mods = null!;
            GameplaySetupViewController setup = null!;
            SoloFreePlayFlowCoordinator soloFlow = null!;
            foreach (object? step in OpenSolo(deadline, (panel, nativeMods, peer, entry, selection, selectionFlow) =>
                (compact, mods, setup, soloFlow) = (panel, nativeMods, selection, selectionFlow)))
                yield return step;
            VerifySettings(compact, false);
            foreach (object? step in SetEnabled(compact, true)) yield return step;
            VerifySelection(compact, measured.AppliedSource, adjusted: true);
            foreach (object? step in ExitSolo(deadline, soloFlow, setup, mods, mainMenu))
                yield return step;
            measured.SoloOnVerified = true;
            measured.LaserPreserved &= laserPreserved;
            measured.Hits += hits;
        }

        private IEnumerable ExitSolo(float deadline, SoloFreePlayFlowCoordinator soloFlow,
            GameplaySetupViewController setup, Tab mods, MainMenuViewController mainMenu,
            Action? afterModsClosed = null)
        {
            foreach (object? step in CloseSolo(mods)) yield return step;
            afterModsClosed?.Invoke();
            AccessTools.DeclaredMethod(typeof(SinglePlayerLevelSelectionFlowCoordinator), "BackButtonWasPressed")
                .Invoke(soloFlow, new object[] { setup });
            while (soloFlow.isActivated || soloFlow.isInTransition || !mainMenu.isActiveAndEnabled)
            {
                CheckDeadline(deadline, "return from Solo selection");
                yield return null;
            }
        }

        private static MainMenuViewController MainMenu() => Object.FindObjectOfType<MainMenuViewController>()
            ?? throw new InvalidDataException("The native main menu is unavailable.");

        private IEnumerable OpenSolo(float deadline,
            Action<ViewerPanel, Tab, Tab, Tab, GameplaySetupViewController, SoloFreePlayFlowCoordinator> opened,
            Action<string, byte[]>? write = null)
        {
            var registration = ((IEnumerable)AccessTools.Field(typeof(GameplaySetup), "menus").GetValue(GameplaySetup.Instance))
                .Cast<object>().Single(menu => (string)AccessTools.Property(menu.GetType(), "Name").GetValue(menu) == "ScriptSaber");
            if ((MenuType)AccessTools.Property(registration.GetType(), "MenuType").GetValue(registration) != MenuType.Solo)
                throw new InvalidDataException("ScriptSaber is not registered exclusively for Solo.");
            var solo = (Button)AccessTools.Field(typeof(MainMenuViewController), "_soloButton").GetValue(MainMenu());
            solo.onClick.Invoke();
            GameplaySetupViewController setup;
            SoloFreePlayFlowCoordinator flow;
            do
            {
                CheckDeadline(deadline, "the Solo selection transition");
                yield return null;
                setup = Object.FindObjectOfType<GameplaySetupViewController>();
                flow = Object.FindObjectOfType<SoloFreePlayFlowCoordinator>();
            } while (setup == null || !setup.isActivated || !setup.canvasGroup.interactable || flow == null || flow.isInTransition);

            Tab[] tabs = setup.GetComponentsInChildren<Tab>(true);
            Tab entry = tabs.Single(tab => tab.TabName == "ScriptSaber");
            Tab peer = tabs.Single(tab => tab.TabName == Peer);
            Tab mods = entry.transform.parent.GetComponentInParent<Tab>(true);
            if (mods == null || mods != ((Transform)AccessTools.Field(typeof(GameplaySetup), "modsTab")
                .GetValue(GameplaySetup.Instance)).GetComponent<Tab>() || !peer.transform.IsChildOf(mods.transform)
                || entry.Selector == mods.Selector || !entry.IsVisible)
                throw new InvalidDataException("The Solo entry must be a visible child of Mods alongside other mods.");
            if (!mods.isActiveAndEnabled)
                foreach (object? step in ClickNative(Cell(mods))) yield return step;
            if (write != null)
                foreach (object? step in CaptureEntry(entry.Selector, "menu-mods.png", write)) yield return step;
            if (!entry.isActiveAndEnabled)
                foreach (object? step in ClickNative(Cell(entry))) yield return step;
            ViewerPanel compact;
            do
            {
                CheckDeadline(deadline, "the Solo quick tab");
                yield return null;
                compact = entry.GetComponentInChildren<ViewerPanel>();
            } while (compact == null || !compact.CanReceivePointer);
            if (!compact.IsSoloTab || compact.TargetPane != Pane.Main)
                throw new InvalidDataException("The selected tab did not host the Solo viewer.");
            opened(compact, mods, peer, entry, setup, flow);
        }

        private IEnumerable CloseSolo(Tab mods) => ClickNative(mods.Selector.TextSegmentedControl.cells[0]);

        private IEnumerable SetEnabled(ViewerPanel panel, bool enabled)
        {
            VerifySettings(panel, !enabled);
            float x = panel.IsSoloTab ? 100f : Width(panel) * 0.5f;
            float y = panel.IsSoloTab ? 29f : 30f;
            foreach (object? step in Click(panel, x, y)) yield return step;
            VerifySettings(panel, enabled);
        }

        private static void VerifySettings(ViewerPanel panel, bool enabled)
        {
            JObject saved = SavedSettings();
            var keys = new[] { "version", "enabled", "language", "selected", "events", "swing_bpm" };
            if (!new HashSet<string>(saved.Properties().Select(property => property.Name)).SetEquals(keys)
                || (bool?)saved["enabled"] != enabled || (string?)saved["selected"] != Source
                || (panel.Runtime.Saber(RuntimeSession.Right).Enabled != 0) != enabled
                || !JToken.DeepEquals(saved, State(panel)["settings"]))
                throw new InvalidDataException("The viewer settings and runtime-state.json did not agree: " + saved);
        }

        private IEnumerable SelectPage(ViewerPanel panel, string page)
        {
            float width = Width(panel);
            // Panel padding is 10 px and the folder strip has a further 4 px horizontal inset.
            float tabsLeft = panel.IsSoloTab ? 38f + 0.48f * (width - 36f) : 26f;
            float tabsRight = width - 26f;
            float unit = (tabsRight - tabsLeft - (panel.IsSoloTab ? 8f : 12f)) / (panel.IsSoloTab ? 3.38f : 4.38f);
            float x = page switch
            {
                "sabers" => tabsLeft + unit * 0.5f,
                "adjustments" => tabsLeft + 4f + unit * 1.69f,
                "events" => panel.IsSoloTab ? tabsRight - 4f : tabsLeft + 8f + unit * 2.88f,
                "source" => tabsLeft + 12f + unit * 3.88f,
                _ => throw new ArgumentOutOfRangeException(nameof(page)),
            };
            foreach (object? step in Click(panel, x, BodyTop(panel) - 6f - 18f)) yield return step;
            if ((string?)State(panel)["page"] != page || (panel.IsSoloTab && State(panel)["source"]?.Type != JTokenType.Null))
                throw new InvalidDataException($"The laser did not select the expected {page} tab.");
        }

        private IEnumerable ProbeSource(ViewerPanel main, ViewerPanel right, byte[] source, Measurements measured,
            Action<string, byte[]> write)
        {
            PreviewScene before = main.Runtime.Preview();
            foreach (object? step in SelectPage(right, "source")) yield return step;
            JObject status = (JObject)State(right)["source"]!;
            int steps = (int)status["steps"]!;
            if ((string?)status["source"] != Encoding.UTF8.GetString(source).TrimStart('\uFEFF') || steps < 1
                || (int?)status["diagnostics"] != 0)
                throw new InvalidDataException("Source did not load the applied DSL and its geometry steps.");
            // Main is 960×600. The step row starts after the group padding and heading.
            // Its horizontal inset is 12 + 10 + 6 px, with three 4 px gaps between equal buttons.
            const float stepY = 12f + 6f + 4f + 18f + 4f + 14f;
            foreach (object? step in Click(main, 139.5f, stepY)) yield return step;
            if ((int?)State(main)["source"]?["stop"] != 0)
                throw new InvalidDataException("The Main step execution button << did not move to stop 0.");
            if (Grid(main).gameObject.activeInHierarchy)
                throw new InvalidDataException("The empty Source exhibit did not hide the world grid.");
            foreach (object? step in Click(main, 820.5f, stepY)) yield return step;
            if ((int?)State(main)["source"]?["stop"] != steps)
                throw new InvalidDataException("The Main step execution button >> did not move to the final stop.");
            PreviewScene after = main.Runtime.Preview();
            if ((string?)State(main)["source"]?["displayMode"] != "preview" || after.Top <= before.Top || after.MeshCount == 0)
                throw new InvalidDataException("The final line step did not show the 3D preview below the Source strip.");
            // The mode labels sit in the 24 px band above the 3D clip; 90 px in is the XY section label in both languages.
            foreach (object? step in Click(main, 22f + 90f, after.Top - 12f)) yield return step;
            if ((string?)State(main)["source"]?["displayMode"] != "preview")
                throw new InvalidDataException("Clicking the display mode labels changed the mode.");
            measured.SourceSteps = steps;
            foreach (object? step in Measure(main, main, "source-main.png", write, value => measured.SourceMain = value)) yield return step;
            foreach (object? step in Measure(right, main, "source-right.png", write, value => measured.SourceRight = value)) yield return step;
            foreach (object? step in SelectPage(right, "sabers")) yield return step;
            if (main.Runtime.Preview().Top != before.Top)
                throw new InvalidDataException("The Source strip stayed visible after changing tabs.");
        }

        private static float SwingControlX(ViewerPanel panel, int index)
        {
            float previewWidth = panel.IsSoloTab ? 0.48f * (Width(panel) - 36f) : Width(panel) - 24f;
            float[] weights = { 0.85f, 0.95f, 0.85f, 0.85f, 1.5f };
            float unit = (previewWidth - 20f - 4f * (weights.Length - 1)) / weights.Sum();
            return 22f + 4f * index + unit * (weights.Take(index).Sum() + weights[index] * 0.5f);
        }

        private IEnumerable ProbeSwing(ViewerPanel panel, ScreenMeasurement screen)
        {
            float slower = SwingControlX(panel, 0), faster = SwingControlX(panel, 2);
            float y = Height(panel) - 36f;
            if (State(panel)["swingPlayback"]?.Type != JTokenType.Null)
                throw new InvalidDataException("Viewer did not start stopped.");
            var exhibit = panel.transform.Find("ScriptSaber world exhibit");
            Transform grid = Grid(panel);
            Vector3 gridPosition = grid.localPosition, gridScale = grid.localScale;
            Quaternion gridRotation = grid.localRotation;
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
            VerifyGridFrame();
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
                VerifyGridFrame();
                travel = Mathf.Max(travel, MeshTravel(before, mesh.vertices));
            } while (travel <= 0.00001f && Time.realtimeSinceStartup < until);
            screen.SwingTravel = travel;
            if (!(travel > 0.00001f))
                throw new InvalidDataException($"Viewer playback did not move the selected mesh: {travel}.");
            MeasureGrid(panel, ExhibitRenderers(panel), screen);
            foreach (object? step in Click(panel, faster, y)) yield return step;
            if ((double?)State(panel)["swingPlayback"]?["bpm"] != 30
                || (double?)SavedSettings()["swing_bpm"] != 30)
                throw new InvalidDataException("Viewer Faster did not double and save the tempo.");
            foreach (object? step in Click(panel, slower, y)) yield return step;
            if ((double?)State(panel)["swingPlayback"]?["bpm"] != 15)
                throw new InvalidDataException("Viewer Slower did not halve the tempo.");
            foreach (object? step in Click(panel, slower, y)) yield return step;
            yield return null;
            PreviewScene stopped = panel.Runtime.Preview();
            if (State(panel)["swingPlayback"]?.Type != JTokenType.Null || stopped.Speed != 0f ||
                stopped.TrailCount != 0 || !mesh.vertices.SequenceEqual(before)
                || (double?)SavedSettings()["swing_bpm"] != 15)
                throw new InvalidDataException("Viewer did not stop upright with zero speed, no trails, and 15 BPM saved.");
            VerifyGridFrame();

            void VerifyGridFrame()
            {
                if (!grid.gameObject.activeInHierarchy || grid.localPosition != gridPosition
                    || grid.localScale != gridScale || grid.localRotation != gridRotation)
                    throw new InvalidDataException("The world grid moved with the saber rotation or swing.");
            }
        }


        private IEnumerable ProbeStick(ViewerPanel main, ViewerPanel left, ViewerPanel right, StickMeasurement result)
        {
            Mesh mesh = Exhibit(main).GetComponentInChildren<MeshFilter>().sharedMesh;
            Vector3[] before = mesh.vertices;
            PreviewScene baseline = main.Runtime.Preview();
            foreach (ViewerPanel panel in new[] { left, right, main, main })
            {
                bool deadZone = panel == main && result.DeadZoneTravel == null;
                target = panel.gameObject;
                aim = World(panel, 0.5f, 0.5f);
                int previousHits = hits;
                stickAxis = deadZone ? Vector2.one * 0.1f : panel == main ? Vector2.right : Vector2.one;
                try
                {
                    float until = Time.realtimeSinceStartup + 0.2f;
                    do { yield return null; } while (Time.realtimeSinceStartup < until);
                    if (hits == previousHits)
                        throw new InvalidDataException($"The stick check did not hit {panel.name}: {lastRay}.");
                    if (main.Runtime.Preview().Scale != baseline.Scale)
                        throw new InvalidDataException($"Unexpected zoom from the stick check on {panel.name}.");
                    float travel = MeshTravel(before, mesh.vertices);
                    if (panel == left) result.LeftTravel = travel;
                    else if (panel == right) result.RightTravel = travel;
                    else if (deadZone) result.DeadZoneTravel = travel;
                    else result.MainTravel = travel;
                }
                finally
                {
                    stickAxis = Vector2.zero;
                    target = null;
                }
            }
            yield return null;
            yield return null;
            Vector3[] rotated = mesh.vertices;
            target = main.gameObject;
            aim = World(main, 0.5f, 0.5f);
            stickAxis = Vector2.up;
            try
            {
                PreviewScene zoomed;
                float until = Time.realtimeSinceStartup + 4f;
                do
                {
                    yield return null;
                    zoomed = main.Runtime.Preview();
                } while (zoomed.Scale < baseline.Scale * 3.9999f && Time.realtimeSinceStartup < until);

                result.ZoomScaleRatio = zoomed.Scale / baseline.Scale;
                float zoomTravel = MeshTravel(rotated, mesh.vertices);
                if (Mathf.Abs(result.ZoomScaleRatio - 4f) > 0.0001f || zoomed.GridMinYTick < zoomed.GridMaxYTick
                    || zoomTravel > 0.00001f)
                    throw new InvalidDataException(
                        $"Vertical stick did not reach maximum zoom without rotating the exhibit " +
                        $"(ratio={result.ZoomScaleRatio}, grid=[{zoomed.GridMinYTick},{zoomed.GridMaxYTick}], travel={zoomTravel}).");
                result.ZoomClearance = PanelClearance(main, main);
                if (!(result.ZoomClearance > 0.01f))
                    throw new InvalidDataException($"Maximum zoom left only {result.ZoomClearance} m of panel clearance.");
            }
            finally
            {
                stickAxis = Vector2.zero;
                target = null;
            }
            foreach (object? step in Click(main, SwingControlX(main, 4), Height(main) - 36f)) yield return step;
            PreviewScene reset = main.Runtime.Preview();
            if (reset.Scale != baseline.Scale || reset.Fov != baseline.Fov || reset.EyeX != baseline.EyeX
                || !Grid(main).gameObject.activeInHierarchy || MeshTravel(before, mesh.vertices) > 0.00001f)
                throw new InvalidDataException("Reset view did not restore the exhibit's starting framing, rotation and grid.");
        }

        private static float MeshTravel(Vector3[] before, Vector3[] current)
        {
            float travel = 0f;
            for (int i = 0; i < current.Length; i++)
                travel = Mathf.Max(travel, Vector3.Distance(before[i], current[i]));
            return travel;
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


        private static Transform Exhibit(ViewerPanel panel) => panel.transform.Find("ScriptSaber world exhibit");
        private static Transform Grid(ViewerPanel panel) => panel.transform.Find("ScriptSaber world grid");

        private static MeshRenderer[] ExhibitRenderers(ViewerPanel panel) => Exhibit(panel).GetComponentsInChildren<MeshRenderer>()
            .Where(part => part.enabled && !part.forceRenderingOff).ToArray();

        private static void VerifySelection(ViewerPanel panel, byte[] source, bool adjusted)
        {
            JObject state = State(panel);
            if ((string?)state["settings"]?["selected"] != Source || (bool?)state["adjusted"] != adjusted
                || (string?)state["contentId"] != ContentId(source) || panel.Runtime.Preview().MeshCount == 0)
                throw new InvalidDataException("The viewer did not apply the expected selected source: " + state);
        }

        private static JObject State(ViewerPanel panel) => JObject.Parse(Encoding.UTF8.GetString(panel.Runtime.State()));
        private static JObject SavedSettings() => JObject.Parse(File.ReadAllText(Path.Combine(UserDirectory, "runtime-state.json")));
        private static string DerivativePath(string id) => Path.Combine(UserDirectory, "adjusted", id + ".scriptsaber");
        private static string ContentId(byte[] source) => Hash(Encoding.UTF8.GetBytes(Encoding.UTF8.GetString(source)
            .TrimStart('\uFEFF').Replace("\r\n", "\n").Replace('\r', '\n').TrimEnd('\n') + "\n"));
        private static string Hash(byte[] source)
        {
            using var sha = SHA256.Create();
            return BitConverter.ToString(sha.ComputeHash(source)).Replace("-", "").ToLowerInvariant();
        }

        private static JObject ReadAdjustments(byte[] source, string parentId)
        {
            string text = Encoding.UTF8.GetString(source);
            if (!Regex.IsMatch(text, "\"adjustedFrom\"\\s*:\\s*\"" + parentId + "\""))
                throw new InvalidDataException("The saved derivative does not identify its parent Content ID.");
            Match block = Regex.Match(text, @"(?m)^adjust \{\r?\n(?<rows>[^}]+)\}\s*\z");
            if (!block.Success) throw new InvalidDataException("The derivative is missing its generated adjust block.");
            var result = new JObject();
            foreach (string line in block.Groups["rows"].Value.Trim().Split('\n'))
            {
                string[] pair = line.Trim().Split(new[] { " = " }, 2, StringSplitOptions.None);
                if (pair.Length != 2) throw new InvalidDataException("Invalid generated adjustment: " + line);
                result.Add(pair[0], pair[1]);
            }
            return result;
        }

        private static float Width(ViewerPanel panel) => panel.IsSoloTab ? 840f : panel.TargetPane == Pane.Main
            ? 960f : Mathf.Max(1f, Mathf.Round(panel.Bounds.rect.width * 8f));
        private static float Height(ViewerPanel panel) => panel.IsSoloTab ? 480f : 600f;
        private static float ScrollOffset(ViewerPanel panel) => (float)State(panel)["scroll"]!;

        // Solo adds the 36 px header and 10 px gap above the shared folder tabs.
        private static float BodyTop(ViewerPanel panel) => panel.IsSoloTab ? 106f : 60f;
        private static float RowCenter(ViewerPanel panel, int row) =>
            BodyTop(panel) + (panel.IsSoloTab ? 0f : 32f + 6f) + row * 42f + 19f - ScrollOffset(panel);

        private IEnumerable SetAdjustments(ViewerPanel panel, byte[] input)
        {
            foreach (object? step in SelectPage(panel, "adjustments")) yield return step;
            // List body is [28, width - 35]. The track adds shear, panel inset and track padding.
            const float trackInset = (42f - 4f) * 0.12f / 2f + 1.5f + 10f;
            float trackLeft = 28f + trackInset, trackRight = Width(panel) - 35f - trackInset;
            float SliderX(int row, float amount)
            {
                float left = row >= 7 && row <= 9 ? trackLeft : trackLeft + 34f + 4f;
                return left + (trackRight - left) * amount;
            }
            // Track center is 9 px above the fitted row's bottom, after the 1.5 px panel inset.
            IEnumerable SetSlider(int row, float amount, float? from = null) =>
                Click(panel, SliderX(row, amount), RowCenter(panel, row) + 8.5f, from.HasValue ? SliderX(row, from.Value) : (float?)null);
            foreach (object? step in SetSlider(1, 0.4f, 0.33f)) yield return step;
            foreach (object? step in SetSlider(2, 0.4f)) yield return step;
            foreach (object? step in SetSlider(3, 0.4f)) yield return step;
            foreach (object? step in SetSlider(4, 0.45f)) yield return step;
            foreach (object? step in Click(panel, 180f, RowCenter(panel, 6))) yield return step;
            foreach (object? step in SetSlider(7, 74f / 255f)) yield return step;
            foreach (object? step in SetSlider(8, 182f / 255f)) yield return step;
            foreach (object? step in SetSlider(9, 222f / 255f)) yield return step;
            if (Encoding.UTF8.GetString(input).Contains("param width = 30mm range(20mm, 60mm) step(10mm)"))
            {
                foreach (object? step in Scroll(panel, 0.5f, 0.5f, 64f)) yield return step;
                foreach (object? step in SetSlider(11, 0.5f)) yield return step;
            }
            foreach (object? step in SelectPage(panel, "events")) yield return step;
            foreach (object? step in Click(panel, 180f, BodyTop(panel) + 19f)) yield return step;
            if ((bool?)SavedSettings()["events"]?[0] != false)
                throw new InvalidDataException("The selected event was not disabled and saved.");
            foreach (object? step in Click(panel, 180f, BodyTop(panel) + 19f)) yield return step;
            if ((bool?)SavedSettings()["events"]?[0] != true)
                throw new InvalidDataException("The selected event was not restored and saved.");
        }

        private IEnumerable Click(ViewerPanel panel, float x, float y, float? dragFrom = null)
        {
            target = panel.gameObject;
            float w = Width(panel), h = Height(panel);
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


        private IEnumerable Measure(ViewerPanel panel, ViewerPanel main, string image, Action<string, byte[]> write,
            Action<ScreenMeasurement> record)
        {
            float pointerError = 0f;
            target = panel.gameObject;
            try
            {
                foreach (float x in new[] { 0.02f, 0.5f, 0.98f })
                {
                    var expected = new Vector2(x, 0.5f);
                    aim = World(panel, x, expected.y);
                    int before = hits;
                    yield return null;
                    yield return null;
                    if (hits == before)
                        throw new InvalidDataException($"The game laser missed {panel.name} at {x}: {lastRay}.");
                    pointerError = Mathf.Max(pointerError, (panel.Point(hitPosition) - expected).magnitude);
                }
            }
            finally { target = null; }

            Camera camera = MenuCamera();
            Quaternion original = camera.transform.rotation;
            Vector3 center = World(panel, 0.5f, 0.5f);
            bool rendered = false;
            void Face(Camera current)
            {
                if (current != camera) return;
                camera.transform.rotation = Quaternion.LookRotation(center - camera.transform.position, panel.Bounds.up);
                rendered = true;
            }
            Camera.onPreCull += Face;
            try
            {
                yield return new WaitForEndOfFrame();
                if (!rendered) throw new InvalidDataException("The FPFC camera did not render the oriented panel.");
                record(Capture(panel, main, camera, pointerError, image, write));
            }
            finally
            {
                Camera.onPreCull -= Face;
                camera.transform.rotation = original;
            }
        }

        private static ScreenMeasurement Capture(ViewerPanel panel, ViewerPanel main, Camera camera, float pointerError,
            string image, Action<string, byte[]> write)
        {
            Transform ui = panel.transform.Find("ScriptSaber vector UI");
            Mesh mesh = ui.GetComponent<MeshFilter>().sharedMesh;
            Material[] batches = ui.GetComponent<MeshRenderer>().sharedMaterials;
            Texture[] atlas = batches.Select(batch => batch.GetTexture("_Atlas")).Where(texture => texture != null).Distinct().ToArray();
            float radius = panel.Surface.Radius;
            float Radial(Vector3 point) => new Vector2(point.x, point.z + radius).magnitude;
            float meshError = mesh.vertices.Max(vertex => Mathf.Abs(Radial(vertex) - radius));
            var parts = ExhibitRenderers(main);
            float clearance = PanelClearance(panel, main);
            Vector3 panelCenter = World(panel, 0.5f, 0.5f);
            var result = new ScreenMeasurement
            {
                Radius = radius,
                CurveError = meshError,
                MaxPointerError = pointerError,
                ClearanceMetres = clearance,
                PanelCenter = PartObservation.Components(panelCenter),
                PanelForward = PartObservation.Components(panel.Bounds.forward),
                CameraPosition = PartObservation.Components(camera.transform.position),
                CameraForward = PartObservation.Components(camera.transform.forward),
                AimAngle = Vector3.Angle(camera.transform.forward, panelCenter - camera.transform.position),
                CameraSamples = camera.allowMSAA ? QualitySettings.antiAliasing : 0,
                FrameMs = Time.unscaledDeltaTime * 1000f,
                Batches = batches.Length,
                GlyphBatches = batches.Count(batch => batch.GetTexture("_Atlas") != null),
                R8Pages = atlas.Count(texture => texture is Texture2D page && page.format == TextureFormat.R8),
                MainExhibitParts = parts.Length,
            };
            if (panel == main) MeasureGrid(panel, parts, result);

            Texture2D shot = ScreenCapture.CaptureScreenshotAsTexture();
            try
            {
                Vector3[] corners = { World(panel, 0f, 0f), World(panel, 1f, 0f), World(panel, 0f, 1f), World(panel, 1f, 1f) };
                Vector3[] bounds = corners.Select(camera.WorldToScreenPoint).ToArray();
                if (bounds.Any(corner => corner.z <= 0f || corner.x < 0f || corner.y < 0f
                    || corner.x >= shot.width || corner.y >= shot.height))
                    throw new InvalidDataException($"The FPFC camera does not contain the entire {panel.name}.");
                Color32[] pixels = shot.GetPixels32();
                int minX = Mathf.Max(0, (int)bounds.Min(point => point.x));
                int minY = Mathf.Max(0, (int)bounds.Min(point => point.y));
                int maxX = Mathf.Min(shot.width, Mathf.CeilToInt(bounds.Max(point => point.x)));
                int maxY = Mathf.Min(shot.height, Mathf.CeilToInt(bounds.Max(point => point.y)));
                for (int y = minY; y < maxY; y++)
                    for (int x = minX; x < maxX; x++)
                    {
                        Color32 pixel = pixels[y * shot.width + x];
                        if (pixel.r > 130 && pixel.g > 130 && pixel.b > 130) result.BrightPixels++;
                    }
                write(image, MotionCapture.EncodeDisplayPng(shot, pixels));
            }
            finally { Object.Destroy(shot); }

            return result;
        }

        private static float PanelClearance(ViewerPanel panel, ViewerPanel main)
        {
            Rect rect = panel.Bounds.rect;
            float radius = panel.Surface.Radius;
            float scale = Mathf.Abs(panel.Bounds.lossyScale.x);
            return ExhibitRenderers(main).SelectMany(part => part.GetComponent<MeshFilter>().sharedMesh.vertices
                .Select(vertex => Distance(part.transform.TransformPoint(vertex)))).DefaultIfEmpty(0f).Min();

            float Distance(Vector3 world)
            {
                Vector3 local = panel.Bounds.InverseTransformPoint(world);
                if (main == panel)
                    return (radius - new Vector2(local.x, local.z + radius).magnitude) * scale;
                Vector2 flat = panel.Surface.Unbend(local);
                Vector3 surface = panel.Surface.Bend(Mathf.Clamp(flat.x, rect.xMin, rect.xMax),
                    Mathf.Clamp(flat.y, rect.yMin, rect.yMax));
                return Vector3.Distance(world, panel.Bounds.TransformPoint(surface));
            }
        }

        private static void MeasureGrid(ViewerPanel panel, MeshRenderer[] parts, ScreenMeasurement result)
        {
            Transform grid = Grid(panel);
            if (grid == null || !grid.gameObject.activeInHierarchy || !grid.TryGetComponent(out MeshRenderer renderer)
                || !renderer.enabled || renderer.forceRenderingOff)
                throw new InvalidDataException($"The world grid is inactive in {panel.name}.");
            Mesh gridMesh = grid.GetComponent<MeshFilter>().sharedMesh;
            if (gridMesh.vertexCount == 0)
                throw new InvalidDataException($"The world grid has no geometry in {panel.name}.");

            float radius = panel.Surface.Radius;
            float panelScale = Mathf.Abs(panel.Bounds.lossyScale.x);
            float panelClearance = gridMesh.vertices.Min(vertex =>
            {
                Vector3 point = panel.Bounds.InverseTransformPoint(grid.TransformPoint(vertex));
                return (radius - new Vector2(point.x, point.z + radius).magnitude) * panelScale;
            });
            Vector3 gridPoint = grid.TransformPoint(gridMesh.bounds.center);
            Vector3 depth = grid.worldToLocalMatrix.transpose.MultiplyVector(Vector3.right).normalized;
            float exhibitClearance = float.PositiveInfinity;
            foreach (MeshRenderer part in parts)
                foreach (Vector3 vertex in part.GetComponent<MeshFilter>().sharedMesh.vertices)
                    exhibitClearance = Mathf.Min(exhibitClearance,
                        Vector3.Dot(gridPoint - part.transform.TransformPoint(vertex), depth));
            if (!(panelClearance > 0.01f) || float.IsInfinity(panelClearance)
                || !(exhibitClearance > 0.01f) || float.IsInfinity(exhibitClearance))
                throw new InvalidDataException($"The world grid in {panel.name} needs more than 10 mm clearance "
                    + $"(panel: {panelClearance} m, exhibit: {exhibitClearance} m).");

            result.GridActive = true;
            result.GridPanelClearanceMetres = Mathf.Min(result.GridPanelClearanceMetres ?? panelClearance, panelClearance);
            result.GridExhibitClearanceMetres = Mathf.Min(result.GridExhibitClearanceMetres ?? exhibitClearance, exhibitClearance);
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

        private Vector2 ReadStick(VRController selected) =>
            selected == controller ? stickAxis : readStick(selected);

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
            active.hitPosition = hit.worldPosition;
            Transform? laser = active.controller?.viewAnchorTransform.Find("Laser");
            if (laser == null)
            {
                object pointer = AccessTools.Field(typeof(VRPointer), "_laserPointer").GetValue(__instance);
                if (pointer is Component component) laser = component.transform;
            }
            active.laserPreserved &= laser != null && laser.gameObject.activeInHierarchy;
        }

        private static IEnumerable VerifyPreviewColorOverride(ViewerPanel main, Measurements measured)
        {
            var playerModel = Object.FindObjectOfType<PlayerDataModel>()
                ?? throw new InvalidDataException("PlayerDataModel was unavailable for preview color verification.");
            ColorSchemesSettings settings = playerModel.playerData.colorSchemesSettings;
            var session = (ViewerSession)AccessTools.Field(typeof(ViewerPanel), "session").GetValue(main);
            var colorsField = AccessTools.Field(typeof(ViewerSession), "colors");
            uint defaultLeft = (uint)AccessTools.Field(typeof(ViewerSession), "DefaultLeft").GetValue(null);
            uint defaultRight = (uint)AccessTools.Field(typeof(ViewerSession), "DefaultRight").GetValue(null);

            bool originalOverride = settings.overrideDefaultColors;
            string originalId = settings.selectedColorSchemeId;
            ColorScheme originalScheme = settings.GetSelectedColorScheme();
            Color pink = new Color32(0xFF, 0x32, 0xB4, 0xFF);
            Color green = new Color32(0x11, 0xFF, 0x24, 0xFF);
            ColorScheme custom = new ColorScheme(originalScheme, true, pink, green, false,
                originalScheme.environmentColor0, originalScheme.environmentColor1, originalScheme.environmentColorW,
                originalScheme.supportsEnvironmentColorBoost, originalScheme.environmentColor0Boost,
                originalScheme.environmentColor1Boost, originalScheme.environmentColorWBoost, originalScheme.obstaclesColor);
            try
            {
                settings.SetColorSchemeForId(custom);
                settings.overrideDefaultColors = false;
                yield return null;
                yield return null;
                var offColors = ((uint Left, uint Right)?)colorsField.GetValue(session);
                bool offUsesDefault = offColors.HasValue && offColors.Value.Left == defaultLeft
                    && offColors.Value.Right == defaultRight;

                settings.overrideDefaultColors = true;
                yield return null;
                yield return null;
                var onColors = ((uint Left, uint Right)?)colorsField.GetValue(session);
                bool onUsesOverride = onColors.HasValue
                    && onColors.Value.Left == SaberShaders.Rgba(pink)
                    && onColors.Value.Right == SaberShaders.Rgba(green);

                measured.PreviewColorOverrideVerified = offUsesDefault && onUsesOverride;
                if (!measured.PreviewColorOverrideVerified)
                    throw new InvalidDataException($"Preview player color override mismatch: off={offColors}, on={onColors}");
            }
            finally
            {
                settings.SetColorSchemeForId(originalScheme);
                settings.selectedColorSchemeId = originalId;
                settings.overrideDefaultColors = originalOverride;
            }
            yield return null;
        }

        private static void CheckDeadline(float deadline, string step)
        {
            if (Time.realtimeSinceStartup >= deadline) throw new TimeoutException($"Could not observe {step}.");
        }

        public void Dispose()
        {
            RestoreController();
            ViewerMenu.ReadStick = readStick;
            harmony.UnpatchSelf();
            GameplaySetup.Instance.RemoveTab(Peer);
            active = null;
        }
    }
}
