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
using IPA.Utilities;
using Newtonsoft.Json.Linq;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Gameplay;
using ScriptSaber.TestHarness.Checks.Events;
using ScriptSaber.TestHarness.Checks.Handheld;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Surface;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using ScriptSaber.Unity;
using ScriptSaber.Viewer;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.SceneManagement;
using UnityEngine.Rendering;
using UnityEngine.UI;
using VRUIControls;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Checks.Menu
{
    internal sealed class SaberMenuProbe : IDisposable
    {
        internal static IEnumerable CheckDisabledGameplay(SoloGameplay off, BeatmapDifficulty difficulty, CaseContext context,
            Action<(object Observation, bool Passed)> report)
        {
            int gameplaySceneHandle = off.Scene.handle;
            using (var cutProbe = new GameplayEventProbe(off.Scene, off.Setup, off.Sabers, off.Camera, off.Effect,
                context.Deadline, new List<GameplayEventProbe.Frame>(), context.WriteImage, StockTrailObservation.Inspect))
            {
                foreach (object? step in cutProbe.CheckFirstCut()) yield return step;
                yield return null;
                yield return new WaitForEndOfFrame();
                var note = cutProbe.Notes.Single();
                var leftOff = StockTrailObservation.ObserveStandard(off.Sabers.leftSaber, off.Camera);
                var rightOff = StockTrailObservation.ObserveStandard(off.Sabers.rightSaber, off.Camera);
                int replacements = GameplaySaberChecks.CountReplacementRenderers();
                bool eventsSubscribed = GameplayEventsFor(off.Scene);
                var runtime = (RuntimeSession?)AccessTools.Field(typeof(SaberFeature), "gameplay").GetValue(ActiveSaberFeature())
                    ?? throw new InvalidDataException("ScriptSaber did not initialize its gameplay runtime.");
                FrameContext frame = runtime.SongContext(new FrameSample { Hand = RuntimeSession.Left, Time = note.SongTime + 0.1 });
                uint cutEvents = frame.NoteCut.Count;
                var disabled = new
                {
                    gameplaySceneHandle,
                    difficulty = difficulty.ToString(),
                    note,
                    replacementRendererCount = replacements,
                    eventsSubscribed,
                    noteCutEvents = cutEvents,
                    left = new { leftOff.StandardBody, leftOff.StandardTrailRendererId },
                    right = new { rightOff.StandardBody, rightOff.StandardTrailRendererId },
                };
                bool offPassed = cutProbe.CutInputsMatched && note.AllOK == true && cutEvents == 0
                    && replacements == 0 && !eventsSubscribed
                    && leftOff.StandardBody && rightOff.StandardBody
                    && leftOff.StandardTrailRendererId.HasValue && rightOff.StandardTrailRendererId.HasValue
                    && leftOff.StandardTrailRendererId != rightOff.StandardTrailRendererId;
                DisplayCapture.WriteScreenshot("gameplay-mod-off.png", context.WriteImage);
                report((disabled, offPassed));
            }
        }

        internal static bool? CompareGameplay(SoloGameplay solo, SaberObservation left, SaberObservation right,
            SaberExpectation? expectedSaber,
            (object Observation, bool Passed)? disabled, Dictionary<string, bool> assertions)
        {
            SaberManager sabers = solo.Sabers;
            assertions["menuStockTrailRestored"] = expectedSaber?.StockTrail == null
                || (StockTrailObservation.RestoresStockTrail(sabers.leftSaber)
                    && StockTrailObservation.RestoresStockTrail(sabers.rightSaber));

            if (!disabled.HasValue)
                return null;

            assertions["modOffPreservesStandard"] = disabled.Value.Passed;
            bool enabledEvents = GameplayEventsFor(solo.Scene) && left.AppliedEventFrame != null
                && right.AppliedEventFrame != null;
            assertions["modOnRestoresCustom"] = enabledEvents && expectedSaber != null
                && left.StandardRenderersHidden && right.StandardRenderersHidden
                && left.ReplacementRendererCount == expectedSaber.Parts.Count
                && right.ReplacementRendererCount == expectedSaber.Parts.Count;
            return enabledEvents;
        }

        private static object ActiveSaberFeature() => AccessTools.Field(typeof(SaberFeature), "active").GetValue(null)
            ?? throw new InvalidDataException("The ScriptSaber saber feature was not active.");

        private static bool GameplayEventsFor(Scene scene)
        {
            return AccessTools.Field(typeof(SaberFeature), "gameplayEvents").GetValue(ActiveSaberFeature()) is GameplayEvents events
                && events.SceneHandle == scene.handle;
        }

        private const string Source = "active.scriptsaber";
        private static readonly string UserDirectory = Path.Combine(UnityGame.UserDataPath, "ScriptSaber");
        private const string Peer = "Harness";
        private readonly MenuInput menuInput = new MenuInput();
        private readonly MenuHandheldProbe handheld = new MenuHandheldProbe();
        private readonly Func<VRController, Vector2> readStick;
        private int hits;
        private Vector3 hitPosition;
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
            public Dictionary<string, int> SourcePaneVertices { get; } = new Dictionary<string, int>(StringComparer.Ordinal);
            public ScreenMeasurement? Left { get; set; }
            public ScreenMeasurement? Main { get; set; }
            public ScreenMeasurement? Right { get; set; }
            public ScreenMeasurement? Solo { get; set; }
            public ScreenMeasurement? SourceMain { get; set; }
            public ScreenMeasurement? SourceRight { get; set; }
            public StickMeasurement? Stick { get; set; }
            public StickMeasurement? SoloStick { get; set; }
            public MenuHandheldProbe.HandheldMeasurements? Handheld { get; set; }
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
            public float? ModelCenterErrorMetres { get; set; }
            public float? ModelFitFraction { get; set; }
            public float? PanelClearanceMetres { get; set; }
            public float? ModelProjectionMargin { get; set; }
            public bool? GridActive { get; set; }
            public float? GridExhibitClearanceMetres { get; set; }
            public float[] PanelCenter { get; set; } = Array.Empty<float>();
            public float[] PanelForward { get; set; } = Array.Empty<float>();
            public float[] CameraPosition { get; set; } = Array.Empty<float>();
            public float[] CameraForward { get; set; } = Array.Empty<float>();
            public float AimAngle { get; set; }
            public int CameraSamples { get; set; }
            public float FrameMs { get; set; }
            public float? SwingTravel { get; set; }
            public int? RibbonPixels { get; set; }
        }

        internal sealed class StickMeasurement
        {
            public float LeftTravel { get; set; }
            public float RightTravel { get; set; }
            public float? DeadZoneTravel { get; set; }
            public float MainTravel { get; set; }
            public float ZoomScaleRatio { get; set; }
            public float MinZoomScaleRatio { get; set; }
        }

        // Keep the same BSML peer across Solo entries without leaving the menu input patches active.
        internal sealed class PeerTab : IDisposable
        {
            internal PeerTab() =>
                GameplaySetup.Instance.AddTab(Peer, "ScriptSaber.TestHarness.ProbeTab.bsml", this, MenuType.Solo);

            public void Dispose() => GameplaySetup.Instance.RemoveTab(Peer);
        }

        internal SaberMenuProbe()
        {
            if (MenuInput.IsActive) throw new InvalidOperationException("A menu probe is already active.");
            readStick = ViewerMenu.ReadStick;
            try
            {
                menuInput.Activate(MeasureRay);
                ViewerMenu.ReadStick = ReadStick;
                menuInput.Patch();
            }
            catch
            {
                Dispose();
                throw;
            }
        }


        internal IEnumerable Run(string mode, byte[] input, CaseContext context, Measurements measured,
            SurfaceReflectionProbe? reflections, bool checkWidth)
        {
            float deadline = context.Deadline;
            Action<string, byte[]> write = context.WriteImage;
            measured.Mode = mode;
            string parentHash = Hash(input);
            string parentId = ContentId(input);
            string derivative = DerivativePath(parentId);
            var mainMenu = MenuNavigation.MainMenu();
            yield return new WaitForSecondsRealtime(0.8f);
            Button entry = MainEntry(mainMenu);
            foreach (object? step in CaptureEntry(entry, "menu-left.png", write)) yield return step;
            foreach (object? step in ClickNative(entry)) yield return step;

            ViewerPanel[] panes;
            ViewerFlow flow;
            do
            {
                MenuNavigation.CheckDeadline(deadline, "the three viewer panes");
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

            if (mode == "handheld")
            {
                foreach (object? step in VerifyHandheld(mainMenu, flow, panes, main, right, input, deadline, measured, write, reflections))
                    yield return step;
                yield break;
            }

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
                foreach (object? step in SetAdjustments(right, checkWidth)) yield return step;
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
            foreach (object? step in ProbeStick(main, stick, left, right)) yield return step;
            measured.Stick = stick;
            foreach (object? step in Measure(left, main, "viewer-left.png", write, value => measured.Left = value)) yield return step;
            foreach (object? step in Measure(main, main, "viewer-main.png", write, value => measured.Main = value)) yield return step;
            foreach (object? step in Measure(right, main, "viewer-right.png", write, value => measured.Right = value)) yield return step;
            foreach (object? step in ProbeSwing(main, measured.Main!, checkWidth)) yield return step;
            foreach (object? step in ProbeSource(main, right, applied, measured, write)) yield return step;

            MethodInfoBack(flow, main);
            while (flow.isActivated || flow.isInTransition || panes.Any(panel => panel.CanReceivePointer))
            {
                MenuNavigation.CheckDeadline(deadline, "return from the dedicated viewer");
                yield return null;
            }
            if (Exhibit(main).gameObject.activeInHierarchy || Grid(main).gameObject.activeInHierarchy)
                throw new InvalidDataException("Leaving the dedicated viewer did not hide the model and its grid.");

            ViewerPanel compact = null!;
            SoloVisit solo = null!;
            for (int visit = 0; visit < 2; visit++)
            {
                foreach (object? step in OpenSolo(deadline, value => solo = value, visit == 0 ? write : null))
                    yield return step;
                compact = solo.Panel;
                VerifySelection(compact, applied, adjusted: true);
                VerifySettings(compact, true);
                if (visit != 0) break;
                foreach (object? step in ClickNative(MenuNavigation.Cell(solo.Peer))) yield return step;
                if (!solo.Peer.isActiveAndEnabled || compact.CanReceivePointer || Exhibit(compact).gameObject.activeInHierarchy
                    || Grid(compact).gameObject.activeInHierarchy)
                    throw new InvalidDataException("Switching Mods tabs did not release the Solo viewer.");
                foreach (object? step in MenuNavigation.ExitSolo(deadline, solo.Flow, solo.Setup, solo.Mods, mainMenu, ClickNative)) yield return step;
                MainEntry(mainMenu);
            }

            // The far right of the Solo strip must still be Events. It would be Source with four tabs.
            foreach (string page in new[] { "adjustments", "events", "sabers" })
                foreach (object? step in SelectPage(compact, page)) yield return step;
            measured.SoloTabsVerified = (string?)State(compact)["page"] == "sabers" && solo.Entry.isActiveAndEnabled;
            if (mode == "hide")
            {
                foreach (object? step in SelectPage(compact, "adjustments")) yield return step;
                foreach (object? step in Click(compact, 600f, RowCenter(compact, ShowTrailRow))) yield return step;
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
            var soloStick = new StickMeasurement();
            foreach (object? step in ProbeStick(compact, soloStick)) yield return step;
            measured.SoloStick = soloStick;
            foreach (object? step in Measure(compact, compact, "viewer-solo.png", write, value => measured.Solo = value)) yield return step;
            foreach (object? step in ProbeSwing(compact, measured.Solo!, checkWidth, mode == "hide")) yield return step;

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
            foreach (object? step in MenuNavigation.ExitSolo(deadline, solo.Flow, solo.Setup, solo.Mods, mainMenu, ClickNative,
                () => measured.PreviewReleased = !compact.CanReceivePointer && !Exhibit(compact).gameObject.activeInHierarchy
                    && !Grid(compact).gameObject.activeInHierarchy))
                yield return step;
            measured.LaserPreserved = laserPreserved;
            measured.Hits = hits;
        }

        internal IEnumerable EnableFromSolo(CaseContext context, Measurements measured)
        {
            float deadline = context.Deadline;
            MainMenuViewController mainMenu = MenuNavigation.MainMenu();
            SoloVisit solo = null!;
            foreach (object? step in OpenSolo(deadline, value => solo = value))
                yield return step;
            var compact = solo.Panel;
            VerifySettings(compact, false);
            foreach (object? step in SetEnabled(compact, true)) yield return step;
            VerifySelection(compact, measured.AppliedSource, adjusted: true);
            foreach (object? step in MenuNavigation.ExitSolo(deadline, solo.Flow, solo.Setup, solo.Mods, mainMenu, ClickNative))
                yield return step;
            measured.SoloOnVerified = true;
            measured.LaserPreserved &= laserPreserved;
            measured.Hits += hits;
        }

        private IEnumerable VerifyHandheld(MainMenuViewController mainMenu, ViewerFlow flow, ViewerPanel[] panes,
            ViewerPanel main, ViewerPanel right, byte[] input, float deadline, Measurements measured, Action<string, byte[]> write,
            SurfaceReflectionProbe? reflections)
        {
            var result = measured.Handheld = new MenuHandheldProbe.HandheldMeasurements();
            VerifySelection(main, input, adjusted: false);
            float switchY = Height(main) - 12f - 6f - 36f - 4f - 18f;
            SoloVisit solo = null!;
            foreach (object? step in handheld.Run(flow, panes, main, switchY, deadline, result, write, reflections,
                clickMain: (x, y) => Click(main, x, y),
                triggerTrial: TriggerTrial,
                selectSource: () => SelectPage(right, "source"),
                sourcePosition: () =>
                {
                    var source = State(main)["source"];
                    return ((int?)source?["stop"], (int?)source?["steps"]);
                },
                captureExhibit: CaptureExhibit,
                close: () => MethodInfoBack(flow, main),
                reopen: () => ClickNative(MainEntry(mainMenu)),
                openSolo: OpenHandheldSolo,
                exitSolo: () => MenuNavigation.ExitSolo(deadline, solo.Flow, solo.Setup, solo.Mods, mainMenu, ClickNative),
                complete: () =>
                {
                    measured.ParentSha256 = Hash(File.ReadAllBytes(Path.Combine(UserDirectory, Source)));
                    measured.AppliedSource = input;
                }))
                yield return step;

            IEnumerable TriggerTrial()
            {
                foreach (object? step in SelectPage(right, "events")) yield return step;
                foreach (object? step in Click(right, Width(right) - 76f, BodyTop(right) + 19f)) yield return step;
            }

            IEnumerable CaptureExhibit()
            {
                if (reflections == null)
                    yield break;

                var model = ExhibitRenderers(main);
                reflections.Capture(SurfaceReflectionProbe.MenuModel, model);
                if (model.Length > 0)
                    foreach (object? step in CaptureModel(main, MenuNavigation.MenuCamera(), "surface-reflection-menu-model.png", write))
                        yield return step;
            }

            IEnumerable OpenHandheldSolo()
            {
                foreach (object? step in OpenSolo(deadline, value => solo = value))
                    yield return step;
                VerifySelection(solo.Panel, input, adjusted: false);
            }
        }

        private sealed class SoloVisit
        {
            internal ViewerPanel Panel = null!;
            internal Tab Mods = null!, Peer = null!, Entry = null!;
            internal GameplaySetupViewController Setup = null!;
            internal SoloFreePlayFlowCoordinator Flow = null!;
        }

        private IEnumerable OpenSolo(float deadline, Action<SoloVisit> opened,
            Action<string, byte[]>? write = null)
        {
            var registration = ((IEnumerable)AccessTools.Field(typeof(GameplaySetup), "menus").GetValue(GameplaySetup.Instance))
                .Cast<object>().Single(menu => (string)AccessTools.Property(menu.GetType(), "Name").GetValue(menu) == "ScriptSaber");
            if ((MenuType)AccessTools.Property(registration.GetType(), "MenuType").GetValue(registration) != MenuType.Solo)
                throw new InvalidDataException("ScriptSaber is not registered exclusively for Solo.");
            GameplaySetupViewController setup = null!;
            SoloFreePlayFlowCoordinator flow = null!;
            foreach (object? step in MenuNavigation.EnterSolo(deadline, (controller, coordinator) => (setup, flow) = (controller, coordinator)))
                yield return step;

            Tab[] tabs = setup.GetComponentsInChildren<Tab>(true);
            Tab entry = tabs.Single(tab => tab.TabName == "ScriptSaber");
            Tab peer = tabs.Single(tab => tab.TabName == Peer);
            Tab mods = entry.transform.parent.GetComponentInParent<Tab>(true);
            if (mods == null || mods != ((Transform)AccessTools.Field(typeof(GameplaySetup), "modsTab")
                .GetValue(GameplaySetup.Instance)).GetComponent<Tab>() || !peer.transform.IsChildOf(mods.transform)
                || entry.Selector == mods.Selector || !entry.IsVisible)
                throw new InvalidDataException("The Solo entry must be a visible child of Mods alongside other mods.");
            if (!mods.isActiveAndEnabled)
                foreach (object? step in ClickNative(MenuNavigation.Cell(mods))) yield return step;
            if (write != null)
                foreach (object? step in CaptureEntry(entry.Selector, "menu-mods.png", write)) yield return step;
            if (!entry.isActiveAndEnabled)
                foreach (object? step in ClickNative(MenuNavigation.Cell(entry))) yield return step;
            ViewerPanel compact;
            do
            {
                MenuNavigation.CheckDeadline(deadline, "the Solo quick tab");
                yield return null;
                compact = entry.GetComponentInChildren<ViewerPanel>();
            } while (compact == null || !compact.CanReceivePointer);
            if (!compact.IsSoloTab || compact.TargetPane != Pane.Main)
                throw new InvalidDataException("The selected tab did not host the Solo viewer.");
            opened(new SoloVisit { Panel = compact, Mods = mods, Peer = peer, Entry = entry, Setup = setup, Flow = flow });
        }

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
            float x = tabsLeft + (tabsRight - tabsLeft) * Target(panel.IsSoloTab ? "soloTabs" : "vrTabs", page);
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
            float modeY = after.Top - 12f;
            const float sectionX = 115f;
            foreach (object? step in Click(main, 139.5f, stepY)) yield return step;
            foreach (object? step in Click(main, sectionX, modeY)) yield return step;
            if ((string?)State(main)["source"]?["displayMode"] != "preview")
                throw new InvalidDataException("The unavailable section mode accepted a laser click.");

            // Check each pane display available in this source.
            for (int stop = 1; stop <= steps; stop++)
            {
                foreach (object? step in Click(main, 593.5f, stepY)) yield return step;
                JToken? selected = State(main)["source"];
                if ((int?)selected?["stop"] != stop)
                    throw new InvalidDataException("The next-step button did not advance the Source preview.");
                string? display = (string?)selected?["displayMode"];
                float modeX = display switch
                {
                    "section" => sectionX,
                    "texture" => 188f,
                    "material" => 252f,
                    _ => 0f,
                };
                if (modeX == 0f || display == null || measured.SourcePaneVertices.ContainsKey(display)) continue;
                foreach (object? step in Click(main, 53f, modeY)) yield return step;
                if ((string?)State(main)["source"]?["displayMode"] != "preview")
                    throw new InvalidDataException($"The laser could not switch from {display} to 3D.");
                foreach (object? step in Click(main, modeX, modeY)) yield return step;
                selected = State(main)["source"];
                if ((string?)selected?["displayMode"] != display || (int?)selected?["stop"] != stop)
                    throw new InvalidDataException($"The laser could not restore {display} at stop {stop}.");
                measured.SourcePaneVertices.Add(display, MeasureSourcePane(main, display));
                foreach (object? step in CaptureEntry(main, $"source-{display}.png", write)) yield return step;
            }
            foreach (object? step in Click(main, 820.5f, stepY)) yield return step;
            measured.SourceSteps = steps;
            foreach (object? step in Measure(main, main, "source-main.png", write, value => measured.SourceMain = value)) yield return step;
            foreach (object? step in Measure(right, main, "source-right.png", write, value => measured.SourceRight = value)) yield return step;
            foreach (object? step in SelectPage(right, "sabers")) yield return step;
            if (main.Runtime.Preview().Top != before.Top)
                throw new InvalidDataException("The Source strip stayed visible after changing tabs.");
        }

        private static int MeasureSourcePane(ViewerPanel panel, string mode)
        {
            PreviewScene scene = panel.Runtime.Preview();
            if (Exhibit(panel).gameObject.activeInHierarchy || Grid(panel).gameObject.activeInHierarchy)
                throw new InvalidDataException($"Source {mode} left a world model active.");

            var preview = panel.transform.Find("ScriptSaber vector UI/ScriptSaber pane material");
            if (mode == "material")
            {
                if (scene.Visible == 0 || preview == null || !preview.gameObject.activeInHierarchy)
                    throw new InvalidDataException("Source material did not render onto the pane.");
                var surface = preview.GetComponent<MeshFilter>().sharedMesh;
                float radius = panel.Surface.Radius;
                if (surface.vertices.Any(vertex =>
                    Mathf.Abs(new Vector2(vertex.x, vertex.z + radius).magnitude - radius) > 0.11f))
                    throw new InvalidDataException("The material image escaped the pane surface.");

                var texture = (RenderTexture)preview.GetComponent<MeshRenderer>().sharedMaterial.mainTexture;
                var readbackTarget = RenderTextureReadback.SaveActive();
                var readback = new Texture2D(texture.width, texture.height, TextureFormat.RGBA32, false);
                try
                {
                    RenderTextureReadback.ReadPixels(texture, readback, recalculateMipMaps: true);
                    Color32[] pixels = readback.GetPixels32();
                    if (!pixels.Any(pixel => pixel.a == 255) || !pixels.Any(pixel => pixel.a == 0))
                        throw new InvalidDataException("The material image has no rendered sample over a transparent background.");
                }
                finally
                {
                    readbackTarget.RestoreActive();
                    Object.Destroy(readback);
                }
                return surface.vertexCount;
            }

            if (scene.Visible != 0 || (preview != null && preview.gameObject.activeInHierarchy))
                throw new InvalidDataException($"Source {mode} did not use the vector UI pane.");
            Rect clip = Rect.MinMaxRect(scene.Left, scene.Top, scene.Right, scene.Bottom);
            int vertices = panel.Runtime.UiMesh(Pane.Main).Vertices.Count(vertex =>
                vertex.Kind == 0 && clip.Contains(new Vector2(vertex.X, vertex.Y)));
            if (vertices == 0) throw new InvalidDataException($"Source {mode} did not draw inside the pane.");
            return vertices;
        }

        private static readonly JObject Targets = ReadTargets();

        private static JObject ReadTargets()
        {
            using var stream = typeof(SaberMenuProbe).Assembly.GetManifestResourceStream("workspace-targets.json")
                ?? throw new InvalidDataException("Missing workspace targets.");
            using var reader = new StreamReader(stream);
            return JObject.Parse(reader.ReadToEnd());
        }

        private static float Target(string row, string name) => (float?)Targets[row]?[name]
            ?? throw new InvalidDataException($"Missing target {row}.{name}.");

        private static float SwingControlX(ViewerPanel panel, string name)
        {
            float previewWidth = panel.IsSoloTab ? 0.48f * (Width(panel) - 36f) : Width(panel) - 24f;
            return 22f + (previewWidth - 20f) * Target("swing", name);
        }

        private static int MeasureRibbon(MeshRenderer renderer)
        {
            // Isolate the actual exhibit geometry and material from the grid, UI and opaque parts.
            var mesh = renderer.GetComponent<MeshFilter>().sharedMesh;
            var bounds = mesh.bounds;
            var projection = Matrix4x4.zero;
            projection.m01 = 0.9f / Mathf.Max(bounds.extents.y, 0.0001f);
            projection.m12 = 0.9f / Mathf.Max(bounds.extents.z, 0.0001f);
            projection.m03 = -projection.m01 * bounds.center.y;
            projection.m13 = -projection.m12 * bounds.center.z;
            projection.m23 = 0.5f;
            projection.m33 = 1f;
            var target = RenderTexture.GetTemporary(128, 128, 0, RenderTextureFormat.ARGB32, RenderTextureReadWrite.Linear);
            var readback = RenderTextureReadback.SaveActive();
            Texture2D? pixels = null;
            try
            {
                pixels = new Texture2D(128, 128, TextureFormat.RGBA32, false, true);
                using var commands = new CommandBuffer();
                commands.SetRenderTarget(target);
                commands.ClearRenderTarget(false, true, Color.clear);
                // Line width uses the world-space eye. Preserve the exhibit's orientation and scale.
                commands.SetViewProjectionMatrices(renderer.worldToLocalMatrix, projection);
                commands.DrawMesh(mesh, renderer.localToWorldMatrix, renderer.sharedMaterial, 0, 0);
                Graphics.ExecuteCommandBuffer(commands);
                RenderTextureReadback.ReadPixels(target, pixels, false);
                return pixels.GetPixels32().Count(c => c.r > 2 || c.g > 2 || c.b > 2);
            }
            finally
            {
                readback.RestoreActive();
                RenderTexture.ReleaseTemporary(target);
                if (pixels != null) Object.Destroy(pixels);
            }
        }

        private IEnumerable ProbeSwing(ViewerPanel panel, ScreenMeasurement screen, bool checkRibbon, bool hidden = false)
        {
            float slower = SwingControlX(panel, "slower"), faster = SwingControlX(panel, "faster");
            float y = Height(panel) - 36f;
            if (State(panel)["swingPlayback"]?.Type != JTokenType.Null)
                throw new InvalidDataException("Viewer did not start stopped.");
            Transform grid = Grid(panel);
            Vector3 gridPosition = grid.localPosition, gridScale = grid.localScale;
            Quaternion gridRotation = grid.localRotation;
            var mesh = ExhibitRenderers(panel).First().GetComponent<MeshFilter>().sharedMesh;
            Vector3[] before = mesh.vertices;
            PreviewScene fit = panel.Runtime.Preview();
            if (fit.EyeXM >= fit.TargetXM || fit.EyeYM != fit.TargetYM || fit.EyeZM != fit.TargetZM || fit.UpZ != 1f)
                throw new InvalidDataException("Viewer did not use the fixed upright view.");
            float left = fit.Left + (fit.Right - fit.Left) * 0.25f;
            float center = (fit.Left + fit.Right) * 0.5f;
            float middle = (fit.Top + fit.Bottom) * 0.5f;
            foreach (object? step in Click(panel, center, middle, left)) yield return step;
            PreviewScene turned = panel.Runtime.Preview();
            if (MeshTravel(before, mesh.vertices) <= 0.00001f || turned.ModelScale != fit.ModelScale || turned.EyeXM != fit.EyeXM)
                throw new InvalidDataException("Viewer laser drag did not turn the saber at a fixed fit.");
            VerifyGridFrame();
            foreach (object? step in Click(panel, left, middle, center)) yield return step;
            if (MeshTravel(before, mesh.vertices) > 0.00001f)
                throw new InvalidDataException("Viewer inverse laser drag did not restore the starting rotation.");
            before = mesh.vertices;
            foreach (object? step in Click(panel, faster, y)) yield return step;
            if ((double?)State(panel)["swingPlayback"]?["bpm"] != 15)
                throw new InvalidDataException("Viewer Faster did not start at 15 BPM.");
            if (checkRibbon)
            {
                float deadline = Time.realtimeSinceStartup + 0.45f;
                while (Time.realtimeSinceStartup < deadline) yield return null;
                var ribbons = ExhibitRenderers(panel).Where(r => r.sharedMaterial.shader.name == "ScriptSaber/Trail").ToArray();
                if ((ribbons.Length == 0) != hidden || ribbons.Length != panel.Runtime.Preview().TrailCount)
                    throw new InvalidDataException("The swinging exhibit ribbon visibility does not match the adjustment.");
                screen.RibbonPixels = hidden ? 0 : ribbons.Min(MeasureRibbon);
                if (!hidden && screen.RibbonPixels < 16)
                    throw new InvalidDataException($"The swinging exhibit ribbon drew only {screen.RibbonPixels} pixels.");
            }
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
            screen.PanelClearanceMetres = Mathf.Min(screen.PanelClearanceMetres!.Value,
                PanelClearance(panel, ExhibitRenderers(panel)));
            screen.GridExhibitClearanceMetres = Mathf.Min(screen.GridExhibitClearanceMetres!.Value,
                MeasureGrid(panel, ExhibitRenderers(panel)));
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


        private IEnumerable ProbeStick(ViewerPanel main, StickMeasurement result, params ViewerPanel[] sidePanes)
        {
            Mesh mesh = ExhibitRenderers(main).First().GetComponent<MeshFilter>().sharedMesh;
            Vector3[] before = mesh.vertices;
            PreviewScene baseline = main.Runtime.Preview();
            foreach (ViewerPanel panel in sidePanes.Concat(new[] { main, main }))
            {
                bool deadZone = panel == main && result.DeadZoneTravel == null;
                menuInput.Target = panel.gameObject;
                menuInput.Aim = World(panel, 0.5f, 0.5f);
                int previousHits = hits;
                menuInput.StickAxis = deadZone ? Vector2.one * 0.1f : panel == main ? Vector2.right : Vector2.one;
                try
                {
                    float until = Time.realtimeSinceStartup + 0.2f;
                    do { yield return null; } while (Time.realtimeSinceStartup < until);
                    if (hits == previousHits)
                        throw new InvalidDataException($"The stick check did not hit {panel.name}: {lastRay}.");
                    if (main.Runtime.Preview().ModelScale != baseline.ModelScale)
                        throw new InvalidDataException($"Unexpected zoom from the stick check on {panel.name}.");
                    float travel = MeshTravel(before, mesh.vertices);
                    if (panel.TargetPane == Pane.Left) result.LeftTravel = travel;
                    else if (panel.TargetPane == Pane.Right) result.RightTravel = travel;
                    else if (deadZone) result.DeadZoneTravel = travel;
                    else result.MainTravel = travel;
                }
                finally
                {
                    menuInput.StickAxis = Vector2.zero;
                    menuInput.Target = null;
                }
            }
            yield return null;
            yield return null;
            Vector3[] rotated = mesh.vertices;
            Vector3 anchor = ModelCenter(main, baseline);
            float initialScale = Exhibit(main).lossyScale.x;
            Vector3 normal = Exhibit(main).TransformDirection(Vector3.right);
            if (baseline.ModelZoomMin != 0.5f || baseline.ModelZoomMax != 4f)
                throw new InvalidDataException("The runtime did not supply the VR zoom limits.");

            foreach (float axis in new[] { 1f, -1f })
            {
                float limit = axis > 0 ? baseline.ModelZoomMax : baseline.ModelZoomMin;
                menuInput.Target = main.gameObject;
                menuInput.Aim = World(main, 0.5f, 0.5f);
                menuInput.StickAxis = Vector2.up * axis;
                try
                {
                    float ratio, until = Time.realtimeSinceStartup + 4f;
                    do
                    {
                        yield return null;
                        ratio = main.Runtime.Preview().ModelScale / baseline.ModelScale;
                    } while (Mathf.Abs(ratio - limit) > 0.00001f && Time.realtimeSinceStartup < until);

                    yield return null;
                    PreviewScene zoomed = main.Runtime.Preview();
                    ratio = Exhibit(main).lossyScale.x / initialScale;
                    float travel = MeshTravel(rotated, mesh.vertices);
                    float shift = Vector3.ProjectOnPlane(ModelCenter(main, zoomed) - anchor, normal).magnitude;
                    if (Mathf.Abs(ratio - limit) > 0.00001f || zoomed.GridCount != baseline.GridCount
                        || !Grid(main).gameObject.activeInHierarchy || travel > 0.00001f || shift > 0.00001f)
                        throw new InvalidDataException(
                            $"Stick zoom did not stop at {limit} with a centered pivot and rotation " +
                            $"(ratio={ratio}, shift={shift}, travel={travel}, gridLines={zoomed.GridCount}).");
                    if (axis > 0) result.ZoomScaleRatio = ratio;
                    else result.MinZoomScaleRatio = ratio;
                    var parts = ExhibitRenderers(main);
                    MeasureGrid(main, parts);
                    PanelClearance(main, parts);
                }
                finally
                {
                    menuInput.StickAxis = Vector2.zero;
                    menuInput.Target = null;
                }
            }
            foreach (object? step in Click(main, SwingControlX(main, "reset"), Height(main) - 36f)) yield return step;
            PreviewScene reset = main.Runtime.Preview();
            if (reset.ModelScale != baseline.ModelScale || Mathf.Abs(Exhibit(main).lossyScale.x - initialScale) > 0.00001f
                || !Grid(main).gameObject.activeInHierarchy || MeshTravel(before, mesh.vertices) > 0.00001f
                || Vector3.Distance(anchor, ModelCenter(main, reset)) > 0.00001f)
                throw new InvalidDataException("Reset view did not restore the model's starting scale, position and rotation.");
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

        private static IEnumerable CaptureEntry(Component control, string image, Action<string, byte[]> write)
        {
            Camera camera = MenuNavigation.MenuCamera();
            return CaptureOriented(camera, image,
                () => camera.transform.rotation = Quaternion.LookRotation(MenuNavigation.CanvasPoint(control) - camera.transform.position),
                () => DisplayCapture.WriteScreenshot(image, write));
        }

        private static IEnumerable CaptureOriented(Camera camera, string image, Action orient, Action capture)
        {
            Quaternion original = camera.transform.rotation;
            float fov = camera.fieldOfView;
            int cameraFrame = -1;
            void Face(Camera current)
            {
                if (current != camera) return;
                orient();
                cameraFrame = Time.frameCount;
            }
            Camera.onPreCull += Face;
            try
            {
                yield return new WaitForEndOfFrame();
                if (cameraFrame != Time.frameCount)
                    throw new InvalidDataException($"The FPFC camera did not render {image}.");
                capture();
            }
            finally
            {
                Camera.onPreCull -= Face;
                camera.transform.rotation = original;
                camera.fieldOfView = fov;
            }
        }

        private IEnumerable ClickNative(Component control) => menuInput.ClickNative(control, () => hits, () => lastRay);

        private static readonly System.Reflection.FieldInfo ExhibitField = AccessTools.Field(typeof(ViewerPanel), "exhibit");
        private static Transform Exhibit(ViewerPanel panel) => ((GameObject)ExhibitField.GetValue(panel)).transform;
        private static Transform Grid(ViewerPanel panel) => Exhibit(panel).Find("ScriptSaber world grid");

        private static MeshRenderer[] ExhibitRenderers(ViewerPanel panel) => Exhibit(panel).GetComponentsInChildren<MeshRenderer>()
            .Where(part => part.transform != Grid(panel) && part.name != SaberParticleVisual.ObjectName
                && part.enabled && !part.forceRenderingOff).ToArray();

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

        private const int ShowTrailRow = 6;
        private const int TrailColorRow = 7;
        private const int RedRow = 8;
        private const int GreenRow = 9;
        private const int BlueRow = 10;
        private const int AuthorWidthRow = 12;

        private IEnumerable SetAdjustments(ViewerPanel panel, bool checkWidth)
        {
            foreach (object? step in SelectPage(panel, "adjustments")) yield return step;
            // List body is [28, width - 35]. The track adds shear, panel inset and track padding.
            const float trackInset = (42f - 4f) * 0.12f / 2f + 1.5f + 10f;
            float trackLeft = 28f + trackInset, trackRight = Width(panel) - 35f - trackInset;
            float SliderX(int row, float amount)
            {
                float left = row >= RedRow && row <= BlueRow ? trackLeft : trackLeft + 34f + 4f;
                return left + (trackRight - left) * amount;
            }
            // Track center is 9 px above the fitted row's bottom, after the 1.5 px panel inset.
            IEnumerable SetSlider(int row, float amount, float? from = null) =>
                Click(panel, SliderX(row, amount), RowCenter(panel, row) + 8.5f, from.HasValue ? SliderX(row, from.Value) : (float?)null);
            // The wide sliders map their first 70% to values from 0% to 200%.
            const float wideAmount = 0.385f;
            foreach (object? step in SetSlider(1, wideAmount, 0.35f)) yield return step;
            foreach (object? step in SetSlider(2, 0.55f)) yield return step;
            foreach (object? step in SetSlider(3, wideAmount)) yield return step;
            foreach (object? step in SetSlider(4, 0.45f)) yield return step;
            foreach (object? step in Click(panel, 180f, RowCenter(panel, TrailColorRow))) yield return step;
            foreach (object? step in SetSlider(RedRow, 74f / 255f)) yield return step;
            foreach (object? step in SetSlider(GreenRow, 182f / 255f)) yield return step;
            foreach (object? step in SetSlider(BlueRow, 222f / 255f)) yield return step;
            if (checkWidth)
            {
                foreach (object? step in Scroll(panel, 0.5f, 0.5f, 64f)) yield return step;
                foreach (object? step in SetSlider(AuthorWidthRow, 0.5f)) yield return step;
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
            menuInput.Target = panel.gameObject;
            float w = Width(panel), h = Height(panel);
            menuInput.Aim = World(panel, (dragFrom ?? x) / w, y / h);
            int before = hits;
            Func<Vector3>? drag = dragFrom.HasValue ? () => World(panel, x / w, y / h) : (Func<Vector3>?)null;
            foreach (object? step in menuInput.Click(drag))
                yield return step;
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
            UiVertex[] before = Array.Empty<UiVertex>();
            int hitsBefore = 0;
            foreach (object? step in menuInput.Scroll(panel.gameObject, () => World(panel, x, y), -pixels / 40f, () =>
            {
                before = panel.Runtime.UiMesh(panel.TargetPane).Vertices;
                hitsBefore = hits;
            })) yield return step;
            var after = panel.Runtime.UiMesh(panel.TargetPane).Vertices;
            if (before.SequenceEqual(after))
                throw new InvalidDataException($"The viewer did not scroll through the stock pointer. Hits={hits - hitsBefore}; ray {lastRay}.");
        }

        private IEnumerable Measure(ViewerPanel panel, ViewerPanel main, string image, Action<string, byte[]> write,
            Action<ScreenMeasurement> record)
        {
            float pointerError = 0f;
            menuInput.Target = panel.gameObject;
            try
            {
                foreach (float x in new[] { 0.02f, 0.5f, 0.98f })
                {
                    var expected = new Vector2(x, 0.5f);
                    menuInput.Aim = World(panel, x, expected.y);
                    int before = hits;
                    yield return null;
                    yield return null;
                    if (hits == before)
                        throw new InvalidDataException($"The game laser missed {panel.name} at {x}: {lastRay}.");
                    pointerError = Mathf.Max(pointerError, (panel.Point(hitPosition) - expected).magnitude);
                }
            }
            finally { menuInput.Target = null; }

            Camera camera = MenuNavigation.MenuCamera();
            Vector3 center = World(panel, 0.5f, 0.5f);
            foreach (object? step in CaptureOriented(camera, image,
                () => camera.transform.rotation = Quaternion.LookRotation(center - camera.transform.position, panel.Bounds.up),
                () => record(Capture(panel, main, camera, pointerError, image, write))))
                yield return step;
            if (panel == main)
                foreach (object? step in CaptureModel(panel, camera, image.Replace(".png", "-model.png"), write))
                    yield return step;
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
            Vector3 panelCenter = World(panel, 0.5f, 0.5f);
            var result = new ScreenMeasurement
            {
                Radius = radius,
                CurveError = meshError,
                MaxPointerError = pointerError,
                PanelCenter = UnityValues.Components(panelCenter),
                PanelForward = UnityValues.Components(panel.Bounds.forward),
                CameraPosition = UnityValues.Components(camera.transform.position),
                CameraForward = UnityValues.Components(camera.transform.forward),
                AimAngle = Vector3.Angle(camera.transform.forward, panelCenter - camera.transform.position),
                CameraSamples = camera.allowMSAA ? QualitySettings.antiAliasing : 0,
                FrameMs = Time.unscaledDeltaTime * 1000f,
                Batches = batches.Length,
                GlyphBatches = batches.Count(batch => batch.GetTexture("_Atlas") != null),
                R8Pages = atlas.Count(texture => texture is Texture2D page && page.format == TextureFormat.R8),
                MainExhibitParts = parts.Length,
            };
            if (panel == main) MeasureModel(panel, parts, camera, result);

            using var shot = Screenshot.Capture(image);
            Vector3[] corners = { World(panel, 0f, 0f), World(panel, 1f, 0f), World(panel, 0f, 1f), World(panel, 1f, 1f) };
            Vector3[] bounds = corners.Select(camera.WorldToScreenPoint).ToArray();
            if (bounds.Any(corner => corner.z <= 0f || corner.x < 0f || corner.y < 0f
                || corner.x >= shot.Width || corner.y >= shot.Height))
                throw new InvalidDataException($"The FPFC camera does not contain the entire {panel.name}.");
            Color32[] pixels = shot.GetPixels32();
            int minX = Mathf.Max(0, (int)bounds.Min(point => point.x));
            int minY = Mathf.Max(0, (int)bounds.Min(point => point.y));
            int maxX = Mathf.Min(shot.Width, Mathf.CeilToInt(bounds.Max(point => point.x)));
            int maxY = Mathf.Min(shot.Height, Mathf.CeilToInt(bounds.Max(point => point.y)));
            for (int y = minY; y < maxY; y++)
                for (int x = minX; x < maxX; x++)
                {
                    Color32 pixel = pixels[y * shot.Width + x];
                    if (pixel.r > 130 && pixel.g > 130 && pixel.b > 130) result.BrightPixels++;
                }
            write(image, shot.EncodePng(pixels));

            return result;
        }

        private static Vector3 ModelCenter(ViewerPanel panel, PreviewScene scene) => Exhibit(panel).TransformPoint(
            new Vector3(scene.FitCenterXM, scene.FitCenterYM, scene.FitCenterZM));

        private static IEnumerable<Vector3> WorldVertices(MeshRenderer part) =>
            part.GetComponent<MeshFilter>().sharedMesh.vertices.Select(part.transform.TransformPoint);

        private static IEnumerable<Vector3> PanelEdges(ViewerPanel panel) =>
            Enumerable.Range(0, 9).SelectMany(i => new[] { World(panel, i / 8f, 0f), World(panel, i / 8f, 1f) });

        private static void MeasureModel(ViewerPanel panel, MeshRenderer[] parts, Camera camera, ScreenMeasurement result)
        {
            PreviewScene scene = panel.Runtime.Preview();
            float u = (scene.Left + scene.Right) / (2f * Width(panel));
            float v = (scene.Top + scene.Bottom) / (2f * Height(panel));
            Vector3 center = World(panel, u, v);
            Rect rect = panel.Bounds.rect;
            float radius = panel.Surface.Radius;
            float angle = radius > 0f ? (rect.xMin + u * rect.width) / radius : 0f;
            Vector3 normal = panel.Bounds.TransformDirection(new Vector3(Mathf.Sin(angle), 0f, Mathf.Cos(angle)));
            Vector3 offset = ModelCenter(panel, scene) - center;
            float error = Vector3.ProjectOnPlane(offset, normal).magnitude;
            var model = Exhibit(panel);
            float width = rect.width * panel.Bounds.lossyScale.x * (scene.Right - scene.Left) / Width(panel);
            float height = rect.height * panel.Bounds.lossyScale.y * (scene.Bottom - scene.Top) / Height(panel);
            float fraction = 2f * model.lossyScale.x * Mathf.Max(scene.FitHalfSizeYM / width, scene.FitHalfSizeZM / height);
            if (parts.Length == 0 || scene.ModelScale != 1f || !(error <= 0.001f)
                || !(Mathf.Abs(fraction - 0.84f) <= 0.001f)
                || Vector3.Angle(model.TransformDirection(Vector3.forward), panel.Bounds.up) > 0.1f
                || Vector3.Angle(model.TransformDirection(Vector3.right), normal) > 0.1f)
                throw new InvalidDataException($"Invalid exhibit in {panel.name}: center error={error}, fit={fraction}.");

            float margin = float.PositiveInfinity;
            foreach (Vector3 point in parts.SelectMany(WorldVertices).Concat(WorldVertices(Grid(panel).GetComponent<MeshRenderer>())))
            {
                var ray = new Ray(camera.transform.position, point - camera.transform.position);
                if (!panel.Surface.Intersect(panel.Bounds, ray, out float distance, out _))
                    throw new InvalidDataException($"Cannot project exhibit onto {panel.name}.");
                Vector2 local = panel.Surface.Unbend(panel.Bounds.InverseTransformPoint(ray.GetPoint(distance)));
                float x = ((local.x - rect.xMin) / rect.width * Width(panel) - scene.Left) / (scene.Right - scene.Left);
                float y = ((rect.yMax - local.y) / rect.height * Height(panel) - scene.Top) / (scene.Bottom - scene.Top);
                margin = Mathf.Min(margin, Mathf.Min(Mathf.Min(x, 1f - x), Mathf.Min(y, 1f - y)));
            }
            if (!(margin >= 0f) || float.IsInfinity(margin))
                throw new InvalidDataException($"Exhibit projects outside {panel.name} (margin={margin}).");
            result.ModelCenterErrorMetres = error;
            result.ModelFitFraction = fraction;
            result.ModelProjectionMargin = margin;
            result.PanelClearanceMetres = PanelClearance(panel, parts);
            result.GridExhibitClearanceMetres = MeasureGrid(panel, parts);
            result.GridActive = true;
        }

        private static float PanelClearance(ViewerPanel panel, MeshRenderer[] parts)
        {
            float radius = panel.Surface.Radius;
            float clearance = parts.SelectMany(WorldVertices).Concat(WorldVertices(Grid(panel).GetComponent<MeshRenderer>()))
                .Min(point =>
                {
                    Vector3 local = panel.Bounds.InverseTransformPoint(point);
                    if (radius <= 0f) return -local.z * panel.Bounds.lossyScale.z;
                    // Zoom can extend beyond the finite arc. Only the actual panel can occlude it.
                    float x = panel.Surface.Unbend(local).x;
                    Rect rect = panel.Bounds.rect;
                    if (x < rect.xMin || x > rect.xMax)
                    {
                        Vector3 edge = panel.Surface.Bend(Mathf.Clamp(x, rect.xMin, rect.xMax), local.y);
                        return Vector3.Distance(point, panel.Bounds.TransformPoint(edge));
                    }
                    return (radius - new Vector2(local.x, local.z + radius).magnitude) * panel.Bounds.lossyScale.x;
                });
            if (!(clearance > 0f)) throw new InvalidDataException($"Exhibit intersects {panel.name}: {clearance} m.");
            return clearance;
        }

        private static float MeasureGrid(ViewerPanel panel, MeshRenderer[] parts)
        {
            Transform grid = Grid(panel);
            if (grid == null || !grid.gameObject.activeInHierarchy || !grid.TryGetComponent(out MeshRenderer renderer)
                || !renderer.enabled || renderer.forceRenderingOff)
                throw new InvalidDataException($"The world grid is inactive in {panel.name}.");
            Mesh gridMesh = grid.GetComponent<MeshFilter>().sharedMesh;
            if (gridMesh.vertexCount == 0)
                throw new InvalidDataException($"The world grid has no geometry in {panel.name}.");

            Vector3 gridPoint = grid.TransformPoint(gridMesh.bounds.center);
            Vector3 depth = grid.TransformDirection(Vector3.right);
            Transform model = Exhibit(panel);
            if (Vector3.Angle(depth, model.TransformDirection(Vector3.right)) > 0.1f
                || Vector3.Distance(grid.lossyScale, model.lossyScale) > 0.00001f)
                throw new InvalidDataException($"The world grid in {panel.name} did not follow the model's orientation and scale.");
            float clearance = parts.SelectMany(WorldVertices)
                .Min(point => Vector3.Dot(gridPoint - point, depth));
            if (!(clearance > 0.01f) || float.IsInfinity(clearance))
                throw new InvalidDataException($"The world grid in {panel.name} is only {clearance} m behind the model.");
            return clearance;
        }

        private static IEnumerable CaptureModel(ViewerPanel panel, Camera camera, string image, Action<string, byte[]> write)
        {
            Vector3[] model = ExhibitRenderers(panel).SelectMany(WorldVertices)
                .Concat(WorldVertices(Grid(panel).GetComponent<MeshRenderer>())).ToArray();
            var modelBounds = new Bounds(model[0], Vector3.zero);
            foreach (Vector3 point in model) modelBounds.Encapsulate(point);
            float fov = camera.fieldOfView;
            void Face()
            {
                Vector3 eye = camera.transform.position;
                Vector3 panelDirection = (World(panel, 0.5f, 0.5f) - eye).normalized;
                Vector3 modelDirection = (modelBounds.center - eye).normalized;
                camera.transform.rotation = Quaternion.LookRotation(panelDirection + modelDirection);
                float extent = PanelEdges(panel).Concat(model).Max(point =>
                {
                    Vector3 local = camera.transform.InverseTransformPoint(point);
                    return Mathf.Max(Mathf.Abs(local.x) / camera.aspect, Mathf.Abs(local.y)) / local.z;
                });
                camera.fieldOfView = Mathf.Max(fov, 2f * Mathf.Atan(extent * 1.1f) * Mathf.Rad2Deg);
            }
            return CaptureOriented(camera, image, Face, () => DisplayCapture.WriteScreenshot(image, write));
        }

        private Vector2 ReadStick(VRController selected) => menuInput.ReadStick(selected, readStick);

        private void MeasureRay(VRPointer pointer, PointerEventData data)
        {
            var target = menuInput.Target;
            if (target == null) return;
            var hit = data.pointerCurrentRaycast;
            lastRay = $"name={hit.gameObject?.name ?? "none"} parent={hit.gameObject?.transform.parent?.name} text={hit.gameObject?.GetComponent<TMP_Text>()?.text}, position={hit.worldPosition}, scroll={data.scrollDelta}, target={target.name}";
            if (hit.gameObject == null || !hit.gameObject.transform.IsChildOf(target.transform)) return;
            hits++;
            hitPosition = hit.worldPosition;
            Transform? laser = menuInput.Controller?.viewAnchorTransform.Find("Laser");
            if (laser == null)
            {
                object laserPointer = AccessTools.Field(typeof(VRPointer), "_laserPointer").GetValue(pointer);
                if (laserPointer is Component component) laser = component.transform;
            }
            laserPreserved &= laser != null && laser.gameObject.activeInHierarchy;
            handheld.MeasureLaser(pointer, menuInput.Controller);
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

        public void Dispose()
        {
            menuInput.RestoreController();
            ViewerMenu.ReadStick = readStick;
            menuInput.Unpatch();
            menuInput.Deactivate();
        }
    }
}
