using System;
using System.Collections.ObjectModel;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Game;
using ScriptSaber.Host;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.SceneManagement;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.Sabers
{
    internal sealed class SaberFeature
    {
        private const string StandardGameplayScene = "StandardGameplay";
        private const string SoloGameMode = "Solo";
        private static SaberFeature? active;

        internal static event Action<ReadOnlyCollection<byte>>? GameplaySourceRead;

        private readonly Logger logger;
        private readonly NativeMethods native;
        private readonly SourceFiles files;
        private readonly SaberShaders shaders;
        private readonly Func<ActionKind, byte[], (uint Result, byte[]? Response)> respond;
        private RuntimeSession? gameplay;
        private bool hasGameplaySaber;
        private SaberParticleVisual? particles;
        private readonly SaberTrailOrder trailOrder = new SaberTrailOrder();
        private int? gameplaySceneHandle;
        private bool standardLevelIsSolo;
        private StandardLevelScenesTransitionSetupDataSO? eventSetup;
        private GameplayEvents? gameplayEvents;
        private GameplaySaberVisual? saberA;
        private GameplaySaberVisual? saberB;

        internal SaberFeature(NativeMethods native, SourceFiles files, SaberShaders shaders, Logger logger,
            Func<ActionKind, byte[], (uint Result, byte[]? Response)> respond)
        {
            this.native = native;
            this.files = files;
            this.shaders = shaders;
            this.logger = logger;
            this.respond = respond;
        }

        internal void Patch(Harmony harmony)
        {
            harmony.Patch(GameMembers.BeforeActivation, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(RecordLevelMode)));
            SaberColorHooks.Patch(harmony, AfterModelInitialized, AfterModelColorInitialized, AfterColorSchemeChanged);
            var siraSetColor = GameMembers.SiraSetColor();
            if (siraSetColor != null)
                harmony.Patch(siraSetColor, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterExternalColorSet)));
            harmony.Patch(GameMembers.ManualUpdate, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterSaberUpdated)));
            harmony.Patch(GameMembers.ComboStart, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterComboStarted)));
            harmony.Patch(GameMembers.SeekTo, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterSeek)));
            StockTrailAppearance.Patch(harmony);
            active = this;
            SceneManager.sceneUnloaded += OnSceneUnloaded;
        }

        internal void Stop()
        {
            active = null;
            SceneManager.sceneUnloaded -= OnSceneUnloaded;
            ClearSaber();
            gameplaySceneHandle = null;
            standardLevelIsSolo = false;
        }

        private static void RecordLevelMode(LevelScenesTransitionSetupDataSO __instance)
        {
            if (!(active is SaberFeature feature))
                return;
            feature.eventSetup = __instance as StandardLevelScenesTransitionSetupDataSO;
            feature.standardLevelIsSolo = feature.eventSetup != null
                && string.Equals(feature.eventSetup.gameMode, SoloGameMode, StringComparison.Ordinal);
        }

        private static void AfterComboStarted(ComboController __instance)
        {
            if (!(active is SaberFeature feature) || !feature.standardLevelIsSolo
                || feature.eventSetup == null || __instance.gameObject.scene.name != StandardGameplayScene)
                return;

            int sceneHandle = __instance.gameObject.scene.handle;
            if (feature.gameplayEvents?.SceneHandle == sceneHandle)
                return;
            string operation = "prepare the gameplay session";
            try
            {
                feature.PrepareGame(sceneHandle);
                if (!feature.hasGameplaySaber) return;
                operation = "find the song clock";
                AudioTimeSyncController? audio = Resources.FindObjectsOfTypeAll<AudioTimeSyncController>()
                    .SingleOrDefault(controller => controller.gameObject.scene.handle == sceneHandle);
                if (audio == null)
                    throw new InvalidOperationException("No audio clock was found in the gameplay scene.");
                operation = "subscribe to song events";
                feature.gameplayEvents = new GameplayEvents(feature.gameplay!, audio, __instance, GameMembers.BeatmapObjects(__instance),
                    feature.eventSetup, GameMembers.Combo(__instance));
                operation = "show the saber models";
                feature.ShowReadySabers();
            }
            catch (Exception error)
            {
                feature.ClearSaber();
                feature.logger.Warn($"ScriptSaber could not {operation}. Using standard saber models. {error.Message}");
            }
        }

        private static void AfterSeek(AudioTimeSyncController __instance)
        {
            if (!(active is SaberFeature feature) || feature.gameplayEvents?.SceneHandle != __instance.gameObject.scene.handle)
                return;
            feature.gameplayEvents.Seek(__instance);
            feature.saberA?.ClearTrails();
            feature.saberB?.ClearTrails();
        }

        private static void AfterModelInitialized(SaberModelController __instance, Saber __1, ColorManager colors)
        {
            active?.PrepareVisual(__instance, __1, colors);
            HandheldTrail.OnModelInitialized();
        }

        private static void AfterModelColorInitialized(SaberModelController __instance, SaberType __0, ColorManager colors)
        {
            if (!(active is SaberFeature feature) || colors == null)
                return;
            Color color = colors.ColorForSaberType(__0);
            if (feature.saberA?.Model == __instance)
                feature.saberA.OnModelColorInitialized(color);
            if (feature.saberB?.Model == __instance)
                feature.saberB.OnModelColorInitialized(color);
        }

        private static void AfterColorSchemeChanged(ColorManager __instance)
        {
            if (!(active is SaberFeature feature))
                return;
            feature.saberA?.OnColorManagerChanged(__instance);
            feature.saberB?.OnColorManagerChanged(__instance);
        }

        private static void AfterExternalColorSet(SaberModelController __0, Color __1)
        {
            if (!(active is SaberFeature feature) || __0 == null)
                return;
            if (feature.saberA?.Model == __0)
                feature.saberA.OnExternalColorSet(__1);
            if (feature.saberB?.Model == __0)
                feature.saberB.OnExternalColorSet(__1);
        }

        private static void AfterSaberUpdated(Saber __instance)
        {
            if (!(active is SaberFeature feature))
                return;

            try
            {
                GameplaySaberVisual? visual = GetGameplayBlade(__instance);
                if (visual == null)
                    return;
                if (feature.gameplayEvents == null)
                    return;
                float speed = __instance.bladeSpeed;
                var frame = feature.gameplayEvents.Snapshot(visual.HandIndex, RuntimeSession.ValidSpeed(speed) ? speed : 0f);
                visual.Update(frame.Sample, frame.TrailTime);
                feature.trailOrder.Update(feature.saberA, feature.saberB);
            }
            catch (Exception error)
            {
                feature.ClearSaber();
                feature.logger.Error("ScriptSaber restored the standard saber models after a frame update failed.");
                feature.logger.Error(error);
            }
        }

        internal static GameplaySaberVisual? GetGameplayBlade(Saber saber)
        {
            SaberFeature? feature = active;
            if (feature == null || !feature.standardLevelIsSolo || feature.gameplayEvents == null)
                return null;

            GameplaySaberVisual? visual = saber.saberType == SaberType.SaberA ? feature.saberA : feature.saberB;
            return visual != null && visual.Saber == saber && visual.IsAlive ? visual : null;
        }

        private void PrepareGame(int sceneHandle)
        {
            if (gameplaySceneHandle == sceneHandle) return;

            ClearSaber();
            gameplaySceneHandle = sceneHandle;
            gameplay = new RuntimeSession(native, HostKind.Vr);
            try
            {
                files.RefreshGameplay(gameplay);
                files.Drain(gameplay, respond,
                    onRead: source => GameplaySourceRead?.Invoke(Array.AsReadOnly(source)));
                SaberInfo left = gameplay.Saber(RuntimeSession.Left);
                SaberInfo right = gameplay.Saber(RuntimeSession.Right);
                hasGameplaySaber = left.Enabled != 0 && left.MeshCount != 0 && right.MeshCount != 0;
                if (!hasGameplaySaber) return;
                trailOrder.Resize(checked((int)(left.TrailCount + right.TrailCount)));
            }
            catch
            {
                ClearSaber();
                throw;
            }
        }

        private void PrepareVisual(SaberModelController model, Saber saber, ColorManager colors)
        {
            if (!standardLevelIsSolo)
                return;
            var standardGameplay = SceneManager.GetSceneByName(StandardGameplayScene);
            if (!standardGameplay.IsValid() || !standardGameplay.isLoaded)
                return;

            try
            {
                PrepareGame(standardGameplay.handle);
                if (!hasGameplaySaber) return;

                bool lostSaberA = DiscardDestroyedVisual(ref saberA);
                bool lostSaberB = DiscardDestroyedVisual(ref saberB);
                if (lostSaberA || lostSaberB)
                {
                    saberA?.Hide();
                    saberB?.Hide();
                    gameplay!.ResetTrails();
                }

                var bottom = GameMembers.BladeBottom(saber);
                var top = GameMembers.BladeTop(saber);
                var type = saber.saberType;
                ref GameplaySaberVisual? slot = ref (type == SaberType.SaberA ? ref saberA : ref saberB);
                if (slot?.Model == model && slot.Saber == saber)
                    return;
                if (slot != null)
                {
                    saberA?.Hide();
                    saberB?.Hide();
                    slot.Dispose();
                    slot = null;
                    gameplay!.ResetTrails();
                }

                var light = GameMembers.Light(model);
                var trail = GameMembers.Trail(model);
                slot = new GameplaySaberVisual(model, saber, bottom.position, top.position, colors, light, trail, gameplay!, shaders);
                ShowReadySabers();
            }
            catch (Exception error)
            {
                ClearSaber();
                logger.Error("ScriptSaber restored the standard saber models.");
                logger.Error(error);
            }
        }

        private void ShowReadySabers()
        {
            // Model initialization and ComboController.Start can run in either order.
            if (gameplayEvents == null || saberA == null || saberB == null) return;
            particles ??= new SaberParticleVisual(shaders, saberA.Layer);
            saberA.Particles = saberB.Particles = particles;
            saberA.Show();
            saberB.Show();
            logger.Info(
                $"ScriptSaber applied {saberA.Parts.Count} left ({SaberShaders.FormatRgb(saberA.PlayerColor)}) and {saberB.Parts.Count} right ({SaberShaders.FormatRgb(saberB.PlayerColor)}) meshes.");
        }

        private void OnSceneUnloaded(Scene scene)
        {
            if (gameplaySceneHandle != scene.handle)
                return;

            ClearSaber();
            gameplaySceneHandle = null;
        }

        private void ClearSaber()
        {
            gameplayEvents?.Dispose();
            particles?.Dispose();
            particles = null;
            gameplayEvents = null;
            saberA?.Dispose();
            saberB?.Dispose();
            saberA = null;
            saberB = null;
            gameplay?.Dispose();
            gameplay = null;
            hasGameplaySaber = false;
            trailOrder.Resize(0);
        }

        private static bool DiscardDestroyedVisual(ref GameplaySaberVisual? visual)
        {
            if (visual == null || visual.IsAlive)
                return false;

            visual.Dispose();
            visual = null;
            return true;
        }
    }
}
