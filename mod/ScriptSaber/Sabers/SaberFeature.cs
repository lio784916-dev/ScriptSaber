using System;
using System.Collections.ObjectModel;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using ScriptSaber.Host;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.SceneManagement;
using Logger = IPA.Logging.Logger;
using Object = UnityEngine.Object;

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
        private readonly SaberTrailOrder trailOrder = new SaberTrailOrder();
        private FieldInfo? bladeBottom;
        private FieldInfo? bladeTop;
        private FieldInfo? saberLight;
        private FieldInfo? saberTrail;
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

        internal void Start()
        {
            bladeBottom = AccessTools.DeclaredField(typeof(Saber), "_saberBladeBottomTransform")
                ?? throw new MissingFieldException(nameof(Saber), "_saberBladeBottomTransform");
            bladeTop = AccessTools.DeclaredField(typeof(Saber), "_saberBladeTopTransform")
                ?? throw new MissingFieldException(nameof(Saber), "_saberBladeTopTransform");
            saberLight = AccessTools.DeclaredField(typeof(SaberModelController), "_saberLight")
                ?? throw new MissingFieldException(nameof(SaberModelController), "_saberLight");
            saberTrail = AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail")
                ?? throw new MissingFieldException(nameof(SaberModelController), "_saberTrail");
        }

        internal void Patch(Harmony harmony)
        {
            var init = AccessTools.DeclaredMethod(typeof(SaberModelController), nameof(SaberModelController.Init),
                new[] { typeof(Transform), typeof(Saber), typeof(Color) })
                ?? throw new MissingMethodException(nameof(SaberModelController), nameof(SaberModelController.Init));
            var initColor = AccessTools.DeclaredMethod(typeof(SaberModelController), nameof(SaberModelController.InitColor),
                new[] { typeof(SaberType) })
                ?? throw new MissingMethodException(nameof(SaberModelController), nameof(SaberModelController.InitColor));
            var setColorScheme = AccessTools.DeclaredMethod(typeof(ColorManager), nameof(ColorManager.SetColorScheme),
                new[] { typeof(ColorScheme) })
                ?? throw new MissingMethodException(nameof(ColorManager), nameof(ColorManager.SetColorScheme));
            var setup = AccessTools.DeclaredMethod(typeof(LevelScenesTransitionSetupDataSO),
                nameof(LevelScenesTransitionSetupDataSO.BeforeScenesWillBeActivatedAsync), Type.EmptyTypes)
                ?? throw new MissingMethodException(nameof(LevelScenesTransitionSetupDataSO),
                    nameof(LevelScenesTransitionSetupDataSO.BeforeScenesWillBeActivatedAsync));
            var update = AccessTools.DeclaredMethod(typeof(Saber), nameof(Saber.ManualUpdate), Type.EmptyTypes)
                ?? throw new MissingMethodException(nameof(Saber), nameof(Saber.ManualUpdate));

            var startCombo = AccessTools.DeclaredMethod(typeof(ComboController), "Start", Type.EmptyTypes)
                ?? throw new MissingMethodException(nameof(ComboController), "Start");
            var seek = AccessTools.DeclaredMethod(typeof(AudioTimeSyncController), "SeekTo", new[] { typeof(float) })
                ?? throw new MissingMethodException(nameof(AudioTimeSyncController), "SeekTo");

            harmony.Patch(setup, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(RecordLevelMode)));
            harmony.Patch(init, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterModelInitialized)));
            harmony.Patch(initColor, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterModelColorInitialized)));
            harmony.Patch(setColorScheme, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterColorSchemeChanged)));
            var siraSetColor = AccessTools.Method("SiraUtil.Extras.SaberExtensions:SetColor",
                new[] { typeof(SaberModelController), typeof(Color) });
            if (siraSetColor != null)
                harmony.Patch(siraSetColor, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterExternalColorSet)));
            harmony.Patch(update, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterSaberUpdated)));
            harmony.Patch(startCombo, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterComboStarted)));
            harmony.Patch(seek, postfix: new HarmonyMethod(typeof(SaberFeature), nameof(AfterSeek)));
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

        private static void AfterComboStarted(ComboController __instance, BeatmapObjectManager ____beatmapObjectManager,
            int ____combo)
        {
            if (!(active is SaberFeature feature) || !feature.standardLevelIsSolo
                || feature.eventSetup == null || __instance.gameObject.scene.name != StandardGameplayScene)
                return;

            int sceneHandle = __instance.gameObject.scene.handle;
            if (feature.gameplayEvents?.SceneHandle == sceneHandle)
                return;
            try
            {
                AudioTimeSyncController? audio = Object.FindObjectsOfType<AudioTimeSyncController>(includeInactive: true)
                    .SingleOrDefault(controller => controller.gameObject.scene.handle == sceneHandle);
                if (audio == null)
                    return;
                feature.PrepareGame(sceneHandle);
                if (feature.hasGameplaySaber)
                    feature.gameplayEvents = new GameplayEvents(feature.gameplay!, audio, __instance, ____beatmapObjectManager,
                        feature.eventSetup, ____combo);
            }
            catch (Exception error)
            {
                feature.logger.Warn($"ScriptSaber could not subscribe to song events. {error.Message}");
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

        private static void AfterModelInitialized(SaberModelController __instance, Saber __1, ColorManager ____colorManager)
        {
            active?.PrepareVisual(__instance, __1, ____colorManager);
        }

        private static void AfterModelColorInitialized(SaberModelController __instance, SaberType __0, ColorManager ____colorManager)
        {
            if (!(active is SaberFeature feature) || ____colorManager == null)
                return;
            Color color = ____colorManager.ColorForSaberType(__0);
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
            if (feature == null || !feature.standardLevelIsSolo || !feature.gameplaySceneHandle.HasValue)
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
                files.Refresh(gameplay);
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

                var bottom = (Transform)bladeBottom!.GetValue(saber);
                var top = (Transform)bladeTop!.GetValue(saber);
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

                var light = saberLight?.GetValue(model) as TubeBloomPrePassLight;
                var trail = saberTrail?.GetValue(model) as SaberTrail;
                slot = new GameplaySaberVisual(model, saber, bottom.position, top.position, colors, light, trail, gameplay!, shaders);
                if (saberA == null || saberB == null) return;

                saberA.Show();
                saberB.Show();
                logger.Info(
                    $"ScriptSaber applied {saberA.Parts.Count} left ({SaberShaders.FormatRgb(saberA.PlayerColor)}) and {saberB.Parts.Count} right ({SaberShaders.FormatRgb(saberB.PlayerColor)}) meshes.");
            }
            catch (Exception error)
            {
                ClearSaber();
                logger.Error("ScriptSaber restored the standard saber models.");
                logger.Error(error);
            }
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
