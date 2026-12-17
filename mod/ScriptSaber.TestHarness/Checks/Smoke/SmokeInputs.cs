using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Smoke
{
    internal sealed class SmokeInputs : IDisposable
    {
        internal const double TimeTolerance = 0.075;
        private static SmokeInputs? active;
        private readonly Harmony patches = new Harmony("ScriptSaber.TestHarness.Smoke");
        private RuntimeSession? session;
        private AudioTimeSyncController audio = null!;
        private int scene;
        private int starts;
        private int? pendingReset;
        private int beforeSeek;
        private bool seeking, restarting, playing;
        private float startedAt, played;
        private bool resetsMatch = true;
        private readonly List<Renderer> hidden = new List<Renderer>();
        private readonly Sample[] latest = { new Sample(), new Sample() };
        public object? FirstColorMismatch { get; private set; }
        public object? FirstClockMismatch { get; private set; }
        public List<Notice> Expected { get; } = new List<Notice>();
        public List<Notice> Actual { get; } = new List<Notice>();
        public List<object> ExpectedResets { get; } = new List<object>();
        public List<object> Resets { get; } = new List<object>();
        public List<object> Samples { get; } = new List<object>();
        public List<Sweep> Sweeps { get; } = new List<Sweep>();
        public TrailTiming TrailTiming { get; } = new TrailTiming();
        public ParticleCapacity ParticleCapacity { get; } = new ParticleCapacity();
        public TrailCapacity TrailCapacity { get; } = new TrailCapacity();

        internal SmokeInputs()
        {
            active = this;
            try
            {
                void Prefix(MethodBase target, string method) =>
                    patches.Patch(target, prefix: new HarmonyMethod(typeof(SmokeInputs), method));
                var runtime = typeof(RuntimeSession);
                patches.Patch(AccessTools.DeclaredMethod(typeof(SaberTrailVisual), nameof(SaberTrailVisual.Update)),
                    prefix: new HarmonyMethod(typeof(SmokeInputs), nameof(BeforeTrail)),
                    postfix: new HarmonyMethod(typeof(SmokeInputs), nameof(AfterTrail)));
                patches.Patch(AccessTools.GetDeclaredConstructors(typeof(GameplayEvents)).Single(),
                    prefix: new HarmonyMethod(typeof(SmokeInputs), nameof(Begin)),
                    postfix: new HarmonyMethod(typeof(SmokeInputs), nameof(EndConstruction)));
                patches.Patch(AccessTools.DeclaredMethod(typeof(AudioTimeSyncController), "SeekTo", new[] { typeof(float) }),
                    prefix: new HarmonyMethod(typeof(SmokeInputs), nameof(BeginSeek)),
                    postfix: new HarmonyMethod(typeof(SmokeInputs), nameof(EndSeek)) { after = new[] { "ScriptSaber" } });
                Prefix(AccessTools.DeclaredMethod(runtime, nameof(RuntimeSession.ResetSong)), nameof(Reset));
                Prefix(AccessTools.DeclaredMethod(runtime, nameof(RuntimeSession.Notify)), nameof(Notify));
                Prefix(AccessTools.GetDeclaredMethods(runtime).Single(m => m.Name == nameof(RuntimeSession.Evaluate)
                    && m.GetParameters().Length == 4), nameof(Evaluate));
                Prefix(AccessTools.DeclaredMethod(runtime, nameof(RuntimeSession.Geometry)), nameof(Geometry));
                Prefix(AccessTools.DeclaredMethod(runtime, nameof(RuntimeSession.TrailColors)), nameof(TrailColors));
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        public void Dispose()
        {
            RestoreScene();
            if (audio != null) audio.stateChangedEvent -= ClockChanged;
            active = null;
            patches.UnpatchSelf();
        }

        private static void BeforeTrail(out TrailTiming.Start __state) => __state = TrailTiming.Begin();
        private static void AfterTrail(SaberTrailVisual __instance, TrailTiming.Start __state)
        {
            if (active!.playing) active.TrailTiming.End(__instance, __state);
        }

        // Bind before the constructor's first ResetSong. Menu and expectation runtimes are unrelated.
        private static void Begin(RuntimeSession runtime, AudioTimeSyncController audio)
        {
            var run = active!;
            if (run.audio != null) run.audio.stateChangedEvent -= run.ClockChanged;
            int scene = audio.gameObject.scene.handle;
            run.resetsMatch &= run.starts == 0 || (run.restarting && scene != run.scene && runtime != run.session);
            run.starts++;
            run.scene = scene;
            run.session = runtime;
            run.audio = audio;
            run.ExpectReset("constructor");
            run.playing = false;
            run.played = 0;
            run.ClockChanged();
            audio.stateChangedEvent += run.ClockChanged;
        }

        private float TrailTime => played + (playing ? Time.time - startedAt : 0f);

        private void ClockChanged()
        {
            played = TrailTime;
            startedAt = Time.time;
            playing = audio.state == AudioTimeSyncController.State.Playing;
        }

        // Exclude illuminated scenery and stock effects from the projected trail pixels.
        internal void IsolateSweep(Saber left, Saber right)
        {
            if (hidden.Count != 0) return;
            var targets = new HashSet<Renderer>();
            foreach (var saber in new[] { left, right })
            {
                var visual = SaberFeature.GetGameplayBlade(saber);
                if (visual == null) return;
                foreach (var part in visual.Parts) targets.Add(part.Renderer);
                foreach (var trail in visual.Trails) targets.Add(trail.Renderer);
            }
            foreach (var renderer in UnityEngine.Object.FindObjectsOfType<Renderer>())
            {
                if (!renderer.enabled || renderer.forceRenderingOff || targets.Contains(renderer)) continue;
                renderer.forceRenderingOff = true;
                hidden.Add(renderer);
            }
        }

        internal void RestoreScene()
        {
            foreach (var renderer in hidden)
                if (renderer != null) renderer.forceRenderingOff = false;
            hidden.Clear();
        }

        private string Phase => seeking ? "seek" : restarting ? "restart" : "start";

        private void ExpectReset(string cause)
        {
            resetsMatch &= pendingReset == null && Resets.Count == ExpectedResets.Count;
            pendingReset = ExpectedResets.Count;
            ExpectedResets.Add(new { phase = Phase, cause, scene, session = starts });
        }

        private void EndReset()
        {
            resetsMatch &= pendingReset.HasValue && Resets.Count == ExpectedResets.Count;
            pendingReset = null;
        }

        private static void EndConstruction() => active!.EndReset();

        private static void BeginSeek(AudioTimeSyncController __instance)
        {
            if (active!.audio == __instance) active.ExpectReset("SeekTo");
        }

        // The product calls ResetSong in its SeekTo postfix, including the game's own startup seeks.
        private static void EndSeek(AudioTimeSyncController __instance)
        {
            var run = active!;
            if (run.audio != __instance) return;
            run.EndReset();
            run.played = 0;
            run.startedAt = Time.time;
        }

        internal void BeforeSeek()
        {
            beforeSeek = ExpectedResets.Count;
            seeking = true;
        }

        internal void AfterSeek()
        {
            resetsMatch &= ExpectedResets.Count > beforeSeek && starts == 1;
            seeking = false;
        }

        internal void BeforeRestart() => restarting = true;

        private static void Reset(RuntimeSession __instance)
        {
            var run = active!;
            if (run.session != __instance) return;
            run.resetsMatch &= run.pendingReset == run.Resets.Count;
            run.Resets.Add(new { phase = run.Phase, run.scene, session = run.starts, expectedIndex = run.pendingReset,
                run.audio.songTime, notifications = run.Actual.Count });
            run.latest[0] = new Sample();
            run.latest[1] = new Sample();
        }

        internal sealed class Notice
        {
            public FrameEvent Kind { get; set; }
            public uint Hand { get; set; }
            public double Time { get; set; }
            public uint Value { get; set; }

            internal bool Matches(Notice other) => Kind == other.Kind && Hand == other.Hand && Value == other.Value
                && Math.Abs(Time - other.Time) <= TimeTolerance;
        }

        internal void Expect(FrameEvent kind, uint hand, double time, uint value = 0) =>
            Expected.Add(new Notice { Kind = kind, Hand = hand, Time = time, Value = value });

        private static void Notify(RuntimeSession __instance, GameNotification notification)
        {
            if (active!.session == __instance)
                active.Actual.Add(new Notice { Kind = notification.Kind, Hand = notification.Hand,
                    Time = notification.Time, Value = notification.Value });
        }

        private sealed class Sample
        {
            internal int Frame = -1, GeometryFrame = -1, ColorFrame = -1;
            internal double Time, ColorTime;
            internal float Trail;
            internal uint Player;
            internal double PausedTime;
            internal float PausedTrail;
            internal uint? FirstPlayer;
        }

        private static void Evaluate(RuntimeSession __instance, FrameSample frame)
        {
            var run = active!;
            if (run.session != __instance) return;
            var sample = run.latest[frame.Hand];
            sample.Frame = Time.frameCount;
            sample.Time = frame.Time;
            run.CompareClock("Evaluate", frame.Hand, frame.Time, Math.Max(0, run.audio.songTime));
        }

        private static void Geometry(RuntimeSession __instance, uint hand, TrailFrame frame)
        {
            var run = active!;
            if (run.session != __instance) return;
            var sample = run.latest[hand];
            sample.GeometryFrame = Time.frameCount;
            sample.Trail = frame.Time;
            run.CompareClock("Geometry", hand, frame.Time, run.TrailTime);
            if (!run.playing)
                run.FirstClockMismatch ??= new { method = "Geometry", condition = "playing", run.scene, hand,
                    frame = Time.frameCount, actual = false, expected = true };
        }

        private static void TrailColors(RuntimeSession __instance, FrameSample? frame, uint player)
        {
            var run = active!;
            if (run.session != __instance) return;
            if (!frame.HasValue)
            {
                run.FirstColorMismatch ??= new { method = "TrailColors", condition = "missingFrame", run.scene,
                    hand = (uint?)null, frame = Time.frameCount };
                return;
            }
            var sample = run.latest[frame.Value.Hand];
            sample.ColorFrame = Time.frameCount;
            sample.FirstPlayer ??= player;
            if (sample.FirstPlayer != player)
                run.FirstColorMismatch ??= new { method = "TrailColors", condition = "player", run.scene,
                    hand = frame.Value.Hand, frame = Time.frameCount, actual = player, expected = sample.FirstPlayer };
            sample.Player = player;
            sample.ColorTime = frame.Value.Time;
            if (sample.Frame != Time.frameCount || sample.Time != sample.ColorTime)
                run.FirstClockMismatch ??= new { method = "TrailColors", condition = "evaluation", run.scene,
                    hand = frame.Value.Hand, frame = Time.frameCount, evaluatedFrame = sample.Frame,
                    actual = sample.ColorTime, expected = sample.Time };
        }

        private void CompareClock(string method, uint hand, double actual, double expected)
        {
            if (Math.Abs(actual - expected) <= TimeTolerance) return;
            FirstClockMismatch ??= new { method, condition = "time", scene, hand, frame = Time.frameCount, actual, expected };
        }

        internal void Capture(string name, Saber saber, SaberTrailObservation observation, Camera camera,
            Color32[] pixels, int width, int height)
        {
            var visual = SaberFeature.GetGameplayBlade(saber);
            uint hand = observation.Saber.Hand;
            var sample = latest[hand];
            var game = observation.Saber.PlayerColorRgba;
            var stored = UnityValues.Rgba(visual?.PlayerColor);
            var trail = observation.Trails?.SingleOrDefault();
            bool paused = name == "paused" || name == "paused-held";
            bool clock = visual?.Runtime == session && sample.Frame >= 0
                && Math.Abs(sample.Time - audio.songTime) <= TimeTolerance
                && Math.Abs(sample.Trail - TrailTime) <= TimeTolerance
                && (paused || (sample.Frame == Time.frameCount && sample.GeometryFrame == sample.Frame
                    && sample.ColorFrame == sample.Frame));
            if (name == "paused")
            {
                sample.PausedTime = sample.Time;
                sample.PausedTrail = sample.Trail;
            }
            if (name == "paused-held")
                clock &= Math.Abs(sample.Time - sample.PausedTime) <= TimeTolerance && sample.Trail == sample.PausedTrail;
            if (name == "resumed")
                clock &= sample.Time > sample.PausedTime + TimeTolerance && sample.Trail > sample.PausedTrail;
            if (!clock)
                FirstClockMismatch ??= new { method = "Capture", condition = name, scene, hand, frame = Time.frameCount };
            uint? expectedPlayer = null;
            if (game != null)
            {
                Color32 bytes = new Color(game[0], game[1], game[2], game[3]);
                expectedPlayer = (uint)(bytes.r | bytes.g << 8 | bytes.b << 16 | bytes.a << 24);
            }
            bool color = MaterialExpectation.Matches(stored, game) && sample.Player == expectedPlayer
                && sample.ColorFrame >= 0;
            if (!color)
                FirstColorMismatch ??= new { method = "Capture", condition = name, scene, hand, frame = Time.frameCount };
            Samples.Add(new { name, scene, hand, sample.Frame, sample.Time, audio.songTime, sample.Trail,
                expectedTrail = TrailTime, sample.GeometryFrame, sample.ColorFrame, sample.ColorTime, game, stored,
                sample.FirstPlayer, sample.Player, expectedPlayer, clock, color });
            if (name == "initial")
                Sweeps.Add(new Sweep(hand, trail, game, camera, pixels, width, height));
        }

        internal void Check(Dictionary<string, bool> assertions)
        {
            assertions["runtimeNotifications"] = Expected.Count > 0 && Expected.Count == Actual.Count
                && Expected.Zip(Actual, (expected, actual) => expected.Matches(actual)).All(match => match);
            assertions["runtimeResets"] = resetsMatch && starts == 2 && pendingReset == null
                && Resets.Count == ExpectedResets.Count;
            assertions["runtimeClocks"] = FirstClockMismatch == null;
            assertions["runtimeColors"] = FirstColorMismatch == null;
            assertions["smokeParticleCapacity"] = ParticleCapacity.Matches;
            assertions["smokeTrailCapacity"] = TrailCapacity.Matches;
            assertions["smokeTrailAllocations"] = TrailTiming.Small.Calls + TrailTiming.Large.Calls > 0
                && (TrailTiming.Small.ManagedBytes ?? 0) == 0 && (TrailTiming.Large.ManagedBytes ?? 0) == 0;
            assertions["smokeTrailMesh"] = Sweeps.Count == 2 && Sweeps.All(s => s.MeshMatches);
            assertions["smokeTrailPixels"] = Sweeps.Count == 2 && Sweeps.All(s => s.PixelsMatch);
        }
    }
}
