using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Smoke;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Execution.Contracts;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;
using UnityEngine.SceneManagement;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Checks.Events
{
    internal sealed class GameplayEventProbe : IDisposable
    {
        internal static IEnumerable RunCase(string check, string expectedHash, bool definitionOpened,
            GameFlow flow, SoloFixture fixture, MenuTransitionsHelper transitions, GameplayModifiers modifiers,
            CaseContext context, Action<SaberManager>? observeFirstCut, ObserveStockTrail? observeStockTrail)
        {
            var handheld = check == "Smoke" && HandheldStock.LoadsInGameplay ? new SmokeHandheld() : null;
            if (handheld != null)
            {
                context.ReportDiagnostics(() => new { handheld });
                foreach (object? step in handheld.Measure(context, false)) yield return step;
            }
            using var smoke = check == "Smoke" ? new SmokeInputs() : null;
            flow.StartSolo(transitions, fixture, modifiers, null);
            SoloGameplay solo = null!;
            foreach (object? step in flow.WaitForSolo(fixture, null, value => solo = value))
                yield return step;

            bool fullCombo = check == "FullCombo";
            var frames = new List<Frame>();
            GameplayEventProbe CreateProbe(SoloGameplay level) => new GameplayEventProbe(level.Scene, level.Setup,
                level.Sabers, level.Camera, level.Effect, context.Deadline, frames, context.WriteImage, observeStockTrail, smoke);

            var levelInfo = new
            {
                scene = solo.Scene.name,
                gameplaySceneHandle = solo.Scene.handle,
                mode = solo.Description.Mode,
                levelId = fixture.LevelId,
                song = solo.Description.SongName,
                characteristic = fixture.Characteristic.serializedName,
                difficulty = fixture.Difficulty.ToString(),
                environment = solo.Description.EnvironmentName,
                fpfc = true,
                camera = solo.CameraName,
            };
            context.SetPhase(smoke == null ? "gameplayEvents" : "capture");
            context.WriteLog($"Running the opt-in {check} gameplay events check.");
            using var probe = CreateProbe(solo);
            context.ReportDiagnostics(() =>
            {
                var events = new { check, levelInfo, frames, notes = probe.Notes,
                    comboChanges = probe.ComboChanges, finishes = probe.Finishes };
                return smoke == null ? (object)events : new { events, smoke, handheld };
            });
            foreach (object step in probe.Run(fullCombo, () => observeFirstCut?.Invoke(solo.Sabers)))
                yield return step;

            var assertions = new Dictionary<string, bool>
            {
                ["expectedDefinitionOpened"] = definitionOpened,
                ["gameNoteNotifications"] = probe.CutInputsMatched && probe.Notes.Count == (fullCombo ? 2 : 9),
            };
            if (fullCombo)
                assertions["naturalFullCombo"] = probe.NaturalFullCombo;
            else
            {
                assertions["pauseAndResume"] = probe.PauseAndResumeMatched;
                assertions["seekResetsHistory"] = probe.SeekMatched;
                smoke?.BeforeRestart();
                flow.RestartLevel();
                probe.Dispose();

                SoloGameplay restarted = null!;
                foreach (object? step in flow.WaitForSolo(fixture, solo.Scene.handle, value => restarted = value))
                    yield return step;
                using (var restartedProbe = CreateProbe(restarted))
                    foreach (object step in restartedProbe.Capture("restart"))
                        yield return step;
                var restart = frames[frames.Count - 1];
                assertions["restartStartsFresh"] = probe.RestartRequested && restart.Name == "restart"
                    && restart.SceneHandle != solo.Scene.handle && restart.SongTime < 4f && restart.HistoryMatches;
            }

            var sourceHashes = context.FinishSourceRead();
            assertions["inputMatchesRequest"] = sourceHashes.Count == (fullCombo ? 1 : 2)
                && sourceHashes.All(hash => hash == expectedHash);
            assertions["eventFrames"] = frames.Count == (fullCombo ? 4 : 15) && frames.All(frame => frame.HistoryMatches);
            assertions["eventRenderers"] = frames.All(frame => frame.MaterialMatches);
            assertions["eventPixels"] = frames.All(frame => frame.PixelsMatch);
            var observations = new Dictionary<string, object?>
            {
                ["eventCheck"] = check,
                ["levelInfo"] = levelInfo,
                ["processId"] = context.ProcessId,
                ["inputSha256"] = sourceHashes.LastOrDefault(),
                ["expectedInputSha256"] = expectedHash,
                ["sourceReads"] = sourceHashes.Count,
                ["sourceHashes"] = sourceHashes,
                ["notes"] = probe.Notes,
                ["comboChanges"] = probe.ComboChanges,
                ["finishes"] = probe.Finishes,
            };
            if (smoke != null)
            {
                smoke.Check(assertions);
                observations["smoke"] = smoke;
                if (handheld != null)
                {
                    context.SetPhase("returnToMenu");
                    var returning = flow.ReturnToMenu();
                    while (returning.MoveNext()) yield return returning.Current;
                    foreach (object? step in handheld.Measure(context, true)) yield return step;
                    handheld.Check(assertions);
                    observations["handheld"] = handheld;
                }
            }
            context.Complete(new EventCaseResult(check, assertions, () => frames[frames.Count - 1].Image, observations, frames));
        }

        private static readonly Cut[] CutPlan =
        {
            new Cut("left-cut", 4, SaberType.SaberA, 1),
            new Cut("right-cut", 6, SaberType.SaberB, 2),
            new Cut("wrong-direction", 8, SaberType.SaberA, 0, directionOK: false),
            new Cut("wrong-hand", 10, SaberType.SaberB, 0, handOK: false),
            new Cut("both-errors", 12, SaberType.SaberA, 0, directionOK: false, handOK: false),
            new Cut("bomb", 14, SaberType.SaberB, 0, bomb: true),
            new Cut("right-repeat", 16, SaberType.SaberB, 1),
            new Cut("miss", 18, null, 0),
        };

        private sealed class Cut
        {
            internal Cut(string name, float time, SaberType? hand, int combo,
                bool directionOK = true, bool handOK = true, bool bomb = false)
            {
                Name = name;
                Time = time;
                Hand = hand;
                Combo = combo;
                DirectionOK = directionOK;
                HandOK = handOK;
                Bomb = bomb;
            }

            internal string Name { get; }
            internal float Time { get; }
            internal SaberType? Hand { get; }
            internal int Combo { get; }
            internal bool DirectionOK { get; }
            internal bool HandOK { get; }
            internal bool Bomb { get; }
        }

        private static GameplayEventProbe? active;
        private readonly Harmony harmony = new Harmony("ScriptSaber.TestHarness.GameplayEvents");
        private readonly Scene scene;
        private readonly StandardLevelScenesTransitionSetupDataSO setup;
        private readonly Camera camera;
        private readonly MainEffectController effect;
        private readonly AudioTimeSyncController audio;
        private readonly GameSongController song;
        private readonly BeatmapObjectManager beatmap;
        private readonly ComboController combo;
        private readonly ControlledSaber left;
        private readonly ControlledSaber right;
        private readonly GameplayPoseInput poseInput;
        private readonly Action<string, byte[]> write;
        private readonly ObserveStockTrail? observeStockTrail;
        private readonly SmokeInputs? smoke;
        private readonly float deadline;
        private readonly List<NoteController> activeNotes = new List<NoteController>();
        private readonly List<NoteNotice> notes = new List<NoteNotice>();
        private readonly List<Frame> frames;
        private readonly EventHistory[] expectedHands = { new EventHistory(), new EventHistory() };
        private readonly List<int> comboChanges = new List<int>();
        private readonly List<Completion> finishes = new List<Completion>();
        private float? fullComboAt;
        private int renderedFrame = -1;
        private int cameraFrame = -1;
        private int expectedCombo;
        private int gameCombo;

        internal GameplayEventProbe(Scene scene, StandardLevelScenesTransitionSetupDataSO setup,
            SaberManager sabers, Camera camera, MainEffectController effect, float deadline,
            List<Frame> frames, Action<string, byte[]> write, ObserveStockTrail? observeStockTrail, SmokeInputs? smoke = null)
        {
            this.smoke = smoke;
            this.scene = scene;
            this.setup = setup;
            this.camera = camera;
            this.effect = effect;
            this.deadline = deadline;
            this.frames = frames;
            this.write = write;
            this.observeStockTrail = observeStockTrail;
            audio = FindInScene<AudioTimeSyncController>(scene);
            song = FindInScene<GameSongController>(scene);
            combo = FindInScene<ComboController>(scene);
            var comboState = Traverse.Create(combo);
            beatmap = comboState.Field("_beatmapObjectManager").GetValue<BeatmapObjectManager>()
                ?? throw new InvalidOperationException("The game's combo controller has no beatmap object manager.");
            gameCombo = comboState.Field("_combo").GetValue<int>();
            var models = Object.FindObjectsOfType<SaberModelContainer>();
            left = new ControlledSaber(sabers.leftSaber, models);
            right = new ControlledSaber(sabers.rightSaber, models);
            if (active != null || left.InputTransform == right.InputTransform)
                throw new InvalidOperationException("The event capture does not have exclusive left and right pose input.");
            poseInput = new GameplayPoseInput(harmony, sabers, left, right, ApplyDisplayPoses);

            try
            {
                active = this;
                poseInput.PatchEvents();
                Camera.onPreCull += FrameCamera;
                effect.afterImageEffectEvent += OnRendered;
                beatmap.noteWasSpawnedEvent += OnSpawn;
                beatmap.noteWasDespawnedEvent += OnDespawn;
                beatmap.noteWasCutEvent += OnCut;
                beatmap.noteWasMissedEvent += OnMiss;
                combo.comboDidChangeEvent += OnCombo;
                setup.didFinishEvent += OnFinish;
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal IReadOnlyList<NoteNotice> Notes => notes;
        internal IReadOnlyList<int> ComboChanges => comboChanges;
        internal IReadOnlyList<Completion> Finishes => finishes;
        internal bool CutInputsMatched { get; private set; } = true;
        internal bool PauseAndResumeMatched { get; private set; }
        internal bool SeekMatched { get; private set; }
        internal bool NaturalFullCombo { get; private set; }
        internal bool RestartRequested => finishes.Count == 1
            && finishes[0].Action == LevelCompletionResults.LevelEndAction.Restart.ToString();

        internal IEnumerable Run(bool fullCombo, Action? observeFirstCut)
        {
            foreach (object step in Capture("initial"))
                yield return step;

            foreach (Cut cut in fullCombo ? CutPlan.Take(2) : CutPlan)
            {
                foreach (object step in Judge(cut))
                    yield return step;
                observeFirstCut?.Invoke();
                observeFirstCut = null;
            }

            if (fullCombo)
            {
                while (finishes.Count == 0)
                    yield return Tick("natural Solo completion");

                var finish = finishes[0];
                NaturalFullCombo = finishes.Count == 1 && finish.State == LevelCompletionResults.LevelEndStateType.Cleared.ToString()
                    && finish.Action == LevelCompletionResults.LevelEndAction.None.ToString()
                    && finish.FullCombo && finish.GoodCuts == 2 && finish.BadCuts == 0 && finish.Misses == 0
                    && Math.Abs(finish.EndSongTime - audio.songEndTime) < 1f && notes.Count == 2;
                fullComboAt = finish.EndSongTime;
                foreach (object step in Capture("full-combo"))
                    yield return step;
                yield break;
            }

            GameFlow.PauseSong(song);
            foreach (object step in Capture("paused"))
                yield return step;
            Frame paused = frames[frames.Count - 1];
            foreach (object? step in GameFlow.HoldPause(0.5f, Tick))
                yield return step;
            foreach (object step in Capture("paused-held"))
                yield return step;
            Frame held = frames[frames.Count - 1];
            bool stopped = audio.state == AudioTimeSyncController.State.Paused
                && Math.Abs(held.SongTime - paused.SongTime) < 0.001f && held.HistoryMatches;

            foreach (object? step in GameFlow.ResumeSong(song, audio, paused.SongTime, 0.25f, Tick))
                yield return step;
            foreach (object step in Capture("resumed"))
                yield return step;
            PauseAndResumeMatched = stopped && audio.state == AudioTimeSyncController.State.Playing
                && paused.HistoryMatches && frames[frames.Count - 1].HistoryMatches;

            // Seek forward to a quiet section so the next scheduled note remains in the same run.
            const float seekTime = 24f;
            smoke?.BeforeSeek();
            GameFlow.SeekSong(song, seekTime);
            smoke?.AfterSeek();
            foreach (var hand in expectedHands)
                hand.Clear();
            expectedCombo = 0;
            foreach (object step in Capture("seek"))
                yield return step;
            var seek = frames[frames.Count - 1];
            SeekMatched = seek.SongTime >= seekTime - 0.05f && seek.SongTime < seekTime + 1f && seek.HistoryMatches;

            foreach (object step in Judge(new Cut("before-restart", 27f, SaberType.SaberA, 1)))
                yield return step;
        }

        internal IEnumerable Capture(string name)
        {
            // The level fades in over the first frames of a new Solo scene.
            if (name == "initial" || name == "restart")
                while (audio.songTime < (smoke != null && name == "initial" ? 2f : 1f))
                    yield return Tick(name);

            // The coroutine can submit input after SaberManager.Update. Measure only a
            // subsequent rendered frame, when ScriptSaber has evaluated the new history.
            int inputFrame = Time.frameCount;
            do
            {
                Tick(name);
                yield return new WaitForEndOfFrame();
            }
            while (Time.frameCount == inputFrame || cameraFrame != Time.frameCount || renderedFrame != Time.frameCount);

            smoke?.RestoreScene();
            float time = audio.songTime;
            var leftFrame = ProbeHand(left.Saber, time);
            var rightFrame = ProbeHand(right.Saber, time);
            string image = "events-" + name + ".png";
            using var screenshot = Screenshot.Capture(image);
            Color32[] pixels = screenshot.GetPixels32();
            leftFrame.MeasurePixels(pixels, screenshot.Width, screenshot.Height);
            rightFrame.MeasurePixels(pixels, screenshot.Width, screenshot.Height);
            smoke?.Capture(name, left.Saber, leftFrame.Observation!, camera, pixels, screenshot.Width, screenshot.Height);
            smoke?.Capture(name, right.Saber, rightFrame.Observation!, camera, pixels, screenshot.Width, screenshot.Height);
            var frame = new Frame
            {
                Name = name,
                Image = image,
                Number = Time.frameCount,
                Width = screenshot.Width,
                Height = screenshot.Height,
                SceneHandle = scene.handle,
                SongTime = time,
                GameCombo = gameCombo,
                ExpectedCombo = expectedCombo,
                Left = leftFrame,
                Right = rightFrame,
            };
            write(frame.Image, screenshot.EncodePng(pixels));
            frames.Add(frame);
        }

        internal IEnumerable CheckFirstCut() => ObserveCut(CutPlan[0]);

        private IEnumerable Judge(Cut cut)
        {
            int previous = notes.Count;
            foreach (object? step in ObserveCut(cut))
                yield return step;
            NoteNotice notice = notes[previous];
            if (cut.Hand is SaberType actualHand)
            {
                var history = expectedHands[actualHand == SaberType.SaberA ? 0 : 1];
                if (cut.Bomb)
                    history.Record(FrameEvent.BombCut, notice.SongTime);
                else if (cut.DirectionOK && cut.HandOK)
                    history.Record(FrameEvent.NoteCut, notice.SongTime);
                else
                {
                    if (!cut.DirectionOK) history.Record(FrameEvent.WrongDirection, notice.SongTime);
                    if (!cut.HandOK) history.Record(FrameEvent.WrongHand, notice.SongTime);
                }
            }
            expectedCombo = cut.Combo;

            foreach (object step in Capture(cut.Name))
                yield return step;
        }

        private IEnumerable ObserveCut(Cut cut)
        {
            int previous = notes.Count;
            // Bombs stop accepting contact at the halfway point of their jump (the chart time).
            float contactTime = cut.Bomb ? cut.Time - 0.15f : cut.Time;
            while (audio.songTime < contactTime || audio.state != AudioTimeSyncController.State.Playing)
                yield return Tick(cut.Name);

            if (cut.Hand is SaberType hand)
            {
                var note = activeNotes.SingleOrDefault(n => SameNote(n, cut.Time))
                    ?? throw new InvalidOperationException($"The game did not spawn the scripted note for {cut.Name} at {cut.Time}s.");
                Touch(note, hand == SaberType.SaberA ? left.Saber : right.Saber, cut);
            }

            while (notes.Count == previous)
                yield return Tick($"game notification for {cut.Name}");

            NoteNotice notice = notes[previous];
            bool matchesNotification = notes.Count == previous + 1 && Math.Abs(notice.ChartTime - cut.Time) < 0.01f
                && notice.Hand == cut.Hand?.ToString() && notice.Bomb == cut.Bomb
                && (cut.Hand == null ? notice.Missed : !notice.Missed && notice.SpeedOK == true
                    && Math.Abs(notice.SongTime - cut.Time) <= 0.25f
                    && (cut.Bomb || (notice.DirectionOK == cut.DirectionOK && notice.HandOK == cut.HandOK
                        && notice.AllOK == (cut.DirectionOK && cut.HandOK))));
            CutInputsMatched &= matchesNotification;
        }

        private static bool SameNote(NoteController note, float time) => Math.Abs(note.noteData.time - time) < 0.01f;

        private static void Touch(NoteController note, Saber saber, Cut cut)
        {
            // Supply contact to the same cuttable used by the game. The narrow cube cuttable
            // reports bad cuts, and the sphere cuttable routes to the game's bomb handler.
            CuttableBySaber? cuttable;
            var contact = Traverse.Create(note);
            if (cut.Bomb && note is BombNoteController)
                cuttable = contact.Field("_cuttableBySaber").GetValue<CuttableBySaber>();
            else if (!cut.Bomb && note is GameNoteController)
                cuttable = contact.Field("_smallCuttableBySaberList").GetValue<BoxCuttableBySaber[]>()?
                    .FirstOrDefault(candidate => candidate.canBeCut);
            else
                throw new InvalidOperationException($"The spawned note for {cut.Name} has the wrong gameplay type.");

            if (cuttable == null || !cuttable.canBeCut)
                throw new InvalidOperationException($"The game's cuttable is unavailable for {cut.Name}.");

            Transform target = note.noteTransform;
            Vector3 direction = target.TransformDirection(cut.DirectionOK ? Vector3.down : Vector3.up);
            Vector3 center = target.position;
            // Give the game's speed calculation two movement samples. The native cut handler
            // reads the resulting speed, hand, and direction and creates the notification.
            SaberMovementData movement = SaberMotion.LogicMovement(saber);
            float time = movement.lastAddedData.time;
            Vector3 bladeAxis = target.TransformDirection(Vector3.forward);
            movement.AddNewData(center + bladeAxis * 0.7f - direction * 0.4f,
                center - bladeAxis * 0.3f - direction * 0.4f, time + 0.001f);
            movement.AddNewData(center + bladeAxis * 0.7f, center - bladeAxis * 0.3f, time + 0.011f);
            cuttable.Cut(saber, center, Quaternion.FromToRotation(Vector3.up, Vector3.Cross(bladeAxis, direction)), direction);
        }

        private HandFrame ProbeHand(Saber saber, float time)
        {
            var trails = SaberTrailObservation.Inspect(saber, null, camera, null, false, true, observeStockTrail);
            SaberObservation observation = trails.Saber;
            var history = expectedHands[saber.saberType == SaberType.SaberA ? 0 : 1];
            FrameEvent latest = fullComboAt.HasValue ? FrameEvent.FullCombo : history.Latest;
            FrameContext reference = history.At(time, fullComboAt, (uint)expectedCombo);
            FrameContext? applied = observation.AppliedEventFrame;
            bool historyMatches = applied.HasValue && Matches(applied.Value, reference) && gameCombo == expectedCombo;
            PartObservation? part = observation.Parts.SingleOrDefault();
            float[] expectedColor = smoke != null && latest == FrameEvent.NoteCut && reference.NoteCut.Elapsed >= 1.0
                ? new[] { 0f, 1f, 1f, 0f } : ColorFor(latest);
            bool materialMatches = part?.RendererShown == true && part.InViewport
                && observation.StandardRenderersHidden && observation.ReplacementRendererCount == 1
                && MaterialExpectation.Matches(part.MaterialRgba, expectedColor);
            return new HandFrame
            {
                ExpectedEventFrame = SaberObservation.DescribeEvents(reference),
                ExpectedMaterial = expectedColor,
                HistoryMatches = historyMatches,
                MaterialMatches = materialMatches,
                Observation = trails,
            };
        }

        private static bool Matches(FrameContext actual, FrameContext expected) => actual.Latest == expected.Latest
            && actual.Combo == expected.Combo && Matches(actual.NoteCut, expected.NoteCut)
            && Matches(actual.WrongDirection, expected.WrongDirection) && Matches(actual.WrongHand, expected.WrongHand)
            && Matches(actual.BombCut, expected.BombCut) && Matches(actual.FullCombo, expected.FullCombo);

        private static bool Matches(FrameEventState actual, FrameEventState expected) => actual.Count == expected.Count
            && (expected.Count == 0 ? double.IsPositiveInfinity(actual.Elapsed)
                : Math.Abs(actual.Elapsed - expected.Elapsed) <= SmokeInputs.TimeTolerance);

        private static float[] ColorFor(FrameEvent kind)
        {
            switch (kind)
            {
                case FrameEvent.NoteCut: return new[] { 0f, 1f, 0f, 0f };
                case FrameEvent.WrongDirection: return new[] { 1f, 0f, 0f, 0f };
                case FrameEvent.WrongHand: return new[] { 1f, 0f, 1f, 0f };
                case FrameEvent.BombCut: return new[] { 1f, 1f, 0f, 0f };
                case FrameEvent.FullCombo: return new[] { 0f, 1f, 1f, 0f };
                default: return new[] { 0f, 0f, 1f, 0f };
            }
        }

        private object? Tick(string checkpoint)
        {
            if (Time.realtimeSinceStartup >= deadline)
                throw new TimeoutException($"Gameplay events did not reach {checkpoint}. Song time {audio.songTime:F3}s.");
            if (!scene.isLoaded)
                throw new InvalidOperationException($"The game left Solo before {checkpoint} was measured.");
            return null;
        }

        private static T FindInScene<T>(Scene target) where T : Component =>
            Object.FindObjectsOfType<T>().Single(component => component.gameObject.scene == target);

        private void OnSpawn(NoteController note) => activeNotes.Add(note);
        private void OnDespawn(NoteController note) => activeNotes.Remove(note);
        private void OnCombo(int value)
        {
            gameCombo = value;
            comboChanges.Add(value);
            smoke?.Expect(FrameEvent.None, RuntimeSession.Song, audio.songTime, (uint)value);
        }

        private void OnCut(NoteController note, in NoteCutInfo cut)
        {
            var notice = new NoteNotice
            {
                ChartTime = note.noteData.time,
                SongTime = audio.songTime,
                Hand = cut.saberType.ToString(),
                Bomb = note.noteData.gameplayType == NoteData.GameplayType.Bomb,
                SpeedOK = cut.speedOK,
                SaberSpeed = cut.saberSpeed,
                DirectionOK = cut.directionOK,
                HandOK = cut.saberTypeOK,
                AllOK = cut.allIsOK,
            };
            notes.Add(notice);
            if (smoke == null) return;
            uint hand = cut.saberType == SaberType.SaberA ? RuntimeSession.Left : RuntimeSession.Right;
            if (notice.Bomb) smoke.Expect(FrameEvent.BombCut, hand, notice.SongTime);
            else if (cut.allIsOK) smoke.Expect(FrameEvent.NoteCut, hand, notice.SongTime);
            else
            {
                if (!cut.directionOK) smoke.Expect(FrameEvent.WrongDirection, hand, notice.SongTime);
                if (!cut.saberTypeOK) smoke.Expect(FrameEvent.WrongHand, hand, notice.SongTime);
            }
        }

        private void OnMiss(NoteController note) => notes.Add(new NoteNotice
        {
            ChartTime = note.noteData.time,
            SongTime = audio.songTime,
            Missed = true,
        });

        private void OnFinish(StandardLevelScenesTransitionSetupDataSO level, LevelCompletionResults result)
        {
            if (setup != level)
                return;
            finishes.Add(new Completion
            {
                State = result.levelEndStateType.ToString(),
                Action = result.levelEndAction.ToString(),
                FullCombo = result.fullCombo,
                GoodCuts = result.goodCutsCount,
                BadCuts = result.badCutsCount,
                Misses = result.missedCount,
                EndSongTime = result.endSongTime,
            });
        }

        private void ApplyDisplayPoses()
        {
            if (smoke != null && frames.Count == 0)
            {
                float phase = Mathf.Clamp01((audio.songTime - 1.5f) / 0.8f);
                left.Apply(SaberSweepPose.At(-1f, phase));
                right.Apply(SaberSweepPose.At(1f, phase));
                return;
            }
            left.Apply(DisplayPose(-1f));
            right.Apply(DisplayPose(1f));
        }

        private static Pose DisplayPose(float side) => new Pose(new Vector3(side * 0.51f, 1.12f, 0.16f),
            Quaternion.LookRotation(new Vector3(side * 0.2f, 0.85f, 0.34f)));

        private void FrameCamera(Camera candidate)
        {
            if (candidate != camera)
                return;
            var position = new Vector3(0f, 1.65f, -1.75f);
            camera.transform.SetPositionAndRotation(position, Quaternion.LookRotation(new Vector3(0f, 1.41f, 0.16f) - position));
            if (smoke != null && frames.Count == 0 && audio.songTime >= 2f)
                smoke.IsolateSweep(left.Saber, right.Saber);
            cameraFrame = Time.frameCount;
        }

        private void OnRendered(RenderTexture destination) => renderedFrame = Time.frameCount;

        public void Dispose()
        {
            if (active != this)
                return;
            active = null;
            poseInput.StopEvents();
            poseInput.Unpatch();
            Camera.onPreCull -= FrameCamera;
            effect.afterImageEffectEvent -= OnRendered;
            beatmap.noteWasSpawnedEvent -= OnSpawn;
            beatmap.noteWasDespawnedEvent -= OnDespawn;
            beatmap.noteWasCutEvent -= OnCut;
            beatmap.noteWasMissedEvent -= OnMiss;
            combo.comboDidChangeEvent -= OnCombo;
            setup.didFinishEvent -= OnFinish;
            left.Restore();
            right.Restore();
        }

        internal sealed class Frame
        {
            public string Name { get; set; } = "";
            public string Image { get; set; } = "";
            public int Number { get; set; }
            public int Width { get; set; }
            public int Height { get; set; }
            public int SceneHandle { get; set; }
            public float SongTime { get; set; }
            public int GameCombo { get; set; }
            public int ExpectedCombo { get; set; }
            public HandFrame? Left { get; set; }
            public HandFrame? Right { get; set; }
            public bool HistoryMatches => Left?.HistoryMatches == true && Right?.HistoryMatches == true;
            public bool MaterialMatches => Left?.MaterialMatches == true && Right?.MaterialMatches == true;
            public bool PixelsMatch => Left?.PixelsMatch == true && Right?.PixelsMatch == true;
        }

        internal sealed class HandFrame
        {
            public object? ExpectedEventFrame { get; set; }
            public float[] ExpectedMaterial { get; set; } = Array.Empty<float>();
            public bool HistoryMatches { get; set; }
            public bool MaterialMatches { get; set; }
            public bool PixelsMatch { get; private set; }
            public object? Saber => Observation?.ToJson();

            internal SaberTrailObservation? Observation { get; set; }

            internal void MeasurePixels(Color32[] pixels, int width, int height)
            {
                if (Observation == null)
                    return;
                Observation.Saber.MeasureDisplayPixels(pixels, width, height);
                BladePixelMeasurement? measurement = Observation.Saber.Parts.SingleOrDefault()?.Pixels;
                if (measurement == null || measurement.SampleCount < 64)
                    return;
                double[] rgb = measurement.MeanRgb;
                double weakestExpected = Enumerable.Range(0, 3).Where(channel => ExpectedMaterial[channel] == 1f).Min(channel => rgb[channel]);
                double strongestOther = Enumerable.Range(0, 3).Where(channel => ExpectedMaterial[channel] == 0f).Max(channel => rgb[channel]);
                PixelsMatch = weakestExpected >= 0.25 && weakestExpected - strongestOther >= 0.10;
            }
        }

        internal sealed class NoteNotice
        {
            public float ChartTime { get; set; }
            public float SongTime { get; set; }
            public bool Missed { get; set; }
            public string? Hand { get; set; }
            public bool Bomb { get; set; }
            public bool? SpeedOK { get; set; }
            public float? SaberSpeed { get; set; }
            public bool? DirectionOK { get; set; }
            public bool? HandOK { get; set; }
            public bool? AllOK { get; set; }
        }

        internal sealed class Completion
        {
            public string State { get; set; } = "";
            public string Action { get; set; } = "";
            public bool FullCombo { get; set; }
            public int GoodCuts { get; set; }
            public int BadCuts { get; set; }
            public int Misses { get; set; }
            public float EndSongTime { get; set; }
        }

        private sealed class EventHistory
        {
            private readonly uint[] counts = new uint[4];
            private readonly float[] times = new float[4];
            internal FrameEvent Latest { get; private set; }

            internal void Record(FrameEvent kind, float at)
            {
                int index = (int)kind - 1;
                counts[index]++;
                times[index] = at;
                Latest = kind;
            }

            internal void Clear()
            {
                Array.Clear(counts, 0, counts.Length);
                Latest = FrameEvent.None;
            }

            internal FrameContext At(float time, float? fullCombo, uint combo)
            {
                FrameEventState State(int index) => counts[index] == 0 ? FrameEventState.Missing
                    : new FrameEventState { Count = counts[index], Elapsed = (double)time - times[index] };
                return new FrameContext
                {
                    Latest = fullCombo.HasValue ? FrameEvent.FullCombo : Latest,
                    Combo = combo,
                    NoteCut = State(0),
                    WrongDirection = State(1),
                    WrongHand = State(2),
                    BombCut = State(3),
                    FullCombo = fullCombo.HasValue
                        ? new FrameEventState { Count = 1, Elapsed = Math.Max(0d, (double)time - fullCombo.Value) }
                        : FrameEventState.Missing,
                };
            }
        }
    }
}
