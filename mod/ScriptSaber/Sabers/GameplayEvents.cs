using System;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber.Sabers
{
    internal sealed class GameplayEvents : IDisposable
    {
        private readonly RuntimeSession runtime;
        private readonly AudioTimeSyncController audio;
        private readonly ComboController comboController;
        private readonly BeatmapObjectManager beatmap;
        private readonly StandardLevelScenesTransitionSetupDataSO setup;
        private double clockTime;
        private float trailTime, lastTrailUpdate;
        private bool playing;
        private int sampleFrame = -1;
        private Exception? failure;

        internal GameplayEvents(RuntimeSession runtime, AudioTimeSyncController audio, ComboController comboController,
            BeatmapObjectManager beatmap, StandardLevelScenesTransitionSetupDataSO setup, int currentCombo)
        {
            this.runtime = runtime;
            this.audio = audio;
            this.comboController = comboController;
            this.beatmap = beatmap;
            this.setup = setup;
            SceneHandle = comboController.gameObject.scene.handle;
            playing = audio.state == AudioTimeSyncController.State.Playing;
            clockTime = TimeAt(audio.songTime);
            lastTrailUpdate = Time.time;
            runtime.ResetSong();
            if (currentCombo > 0)
            {
                OnComboChanged(currentCombo);
                if (failure != null) throw failure;
            }
            if (beatmap == null) throw new InvalidOperationException("No beatmap object manager was found.");
            try
            {
                audio.stateChangedEvent += OnClockState;
                comboController.comboDidChangeEvent += OnComboChanged;
                beatmap.noteWasCutEvent += OnNoteCut;
                setup.didFinishEvent += OnLevelFinished;
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal int SceneHandle { get; }

        internal void Seek(AudioTimeSyncController controller)
        {
            if (audio != controller) return;
            try
            {
                clockTime = TimeAt(audio.songTime);
                runtime.ResetSong();
                playing = audio.state == AudioTimeSyncController.State.Playing;
                trailTime = 0f;
                lastTrailUpdate = Time.time;
                sampleFrame = -1;
            }
            catch (Exception error)
            {
                failure = error;
            }
        }

        internal (FrameSample Sample, float TrailTime) Snapshot(uint hand, float speed)
        {
            if (failure != null)
                throw new InvalidOperationException("The ScriptSaber song runtime rejected a notification.", failure);
            if (sampleFrame != Time.frameCount)
            {
                sampleFrame = Time.frameCount;
                ReadTime();
                float now = Time.time;
                if (playing)
                    trailTime += Mathf.Max(0f, now - lastTrailUpdate);
                lastTrailUpdate = now;
            }
            return (new FrameSample { Time = clockTime, Hand = hand, Speed = speed }, playing ? trailTime : float.NaN);
        }

        private void OnNoteCut(NoteController note, in NoteCutInfo cut)
        {
            if (!playing) return;
            uint hand = cut.saberType == SaberType.SaberA ? RuntimeSession.Left : RuntimeSession.Right;
            double time = ReadTime();
            if (note.noteData.gameplayType == NoteData.GameplayType.Bomb)
            {
                Record(time, FrameEvent.BombCut, hand);
                return;
            }

            if (cut.allIsOK) Record(time, FrameEvent.NoteCut, hand);
            if (!cut.directionOK) Record(time, FrameEvent.WrongDirection, hand);
            if (!cut.saberTypeOK) Record(time, FrameEvent.WrongHand, hand);
        }

        private void OnLevelFinished(StandardLevelScenesTransitionSetupDataSO level, LevelCompletionResults result)
        {
            if (level != setup || result.levelEndStateType != LevelCompletionResults.LevelEndStateType.Cleared
                || result.levelEndAction != LevelCompletionResults.LevelEndAction.None || !result.fullCombo)
                return;
            clockTime = Math.Max(ReadTime(), TimeAt(result.endSongTime));
            Record(clockTime, FrameEvent.FullCombo, RuntimeSession.Song);
        }

        private void OnComboChanged(int value) =>
            Record(ReadTime(), (FrameEvent)AbiConstants.EVENT_COMBO, RuntimeSession.Song, (uint)Math.Max(0, value));

        private void Record(double time, FrameEvent kind, uint hand, uint value = 0)
        {
            if (failure != null) return;
            try
            {
                var notice = new GameNotification { Time = time, Hand = hand, Kind = kind, Value = value };
                runtime.Notify(notice);
            }
            catch (Exception error)
            {
                failure = error;
            }
        }

        private void OnClockState()
        {
            ReadTime();
            playing = audio.state == AudioTimeSyncController.State.Playing;
            lastTrailUpdate = Time.time;
        }

        private double ReadTime()
        {
            if (playing)
                clockTime = Math.Max(clockTime, TimeAt(audio.songTime));
            return clockTime;
        }

        private static double TimeAt(float time) => float.IsNaN(time) || float.IsInfinity(time) ? 0.0 : Math.Max(0.0, time);

        public void Dispose()
        {
            audio.stateChangedEvent -= OnClockState;
            comboController.comboDidChangeEvent -= OnComboChanged;
            beatmap.noteWasCutEvent -= OnNoteCut;
            setup.didFinishEvent -= OnLevelFinished;
        }
    }
}
