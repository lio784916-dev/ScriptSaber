using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using IPA;
using IPA.Utilities;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.SceneManagement;
using Logger = IPA.Logging.Logger;
using Object = UnityEngine.Object;

namespace ScriptSaber
{
    [Plugin(RuntimeOptions.SingleStartInit)]
    public sealed class Plugin
    {
        private const string StandardGameplayScene = "StandardGameplay";
        private const string SoloGameMode = "Solo";
        private static Plugin? activePlugin;

        private struct TrailOrderEntry
        {
            internal SaberTrailVisual? Trail;
            internal uint Hand;
            internal int Definition;
            internal float Distance;
        }

        internal static event Action<ReadOnlyCollection<byte>>? GameplaySourceRead;

        private readonly Logger logger;
        private ViewerMenu? menu;
        private NativeMethods? native;
        private ViewerFiles files = null!;
        private RuntimeSession? gameplay;
        private bool hasGameplaySaber;
        private readonly Harmony harmony = new Harmony("ScriptSaber");
        private readonly SaberShaders shaders = new SaberShaders();
        private TrailOrderEntry[] trailOrderEntries = Array.Empty<TrailOrderEntry>();
        private FieldInfo? bladeBottom;
        private FieldInfo? bladeTop;
        private FieldInfo? saberLight;
        private FieldInfo? saberTrail;
        private int? gameplaySceneHandle;
        private bool standardLevelIsSolo;
        private StandardLevelScenesTransitionSetupDataSO? eventSetup;
        private GameplayEvents? gameplayEvents;
        private SaberVisual? saberA;
        private SaberVisual? saberB;

        [Init]
        public Plugin(Logger logger)
        {
            this.logger = logger;
        }

        [OnStart]
        public void Start()
        {
            try
            {
                native = NativeMethods.Load(Path.Combine(UnityGame.InstallPath, "Libs", "Native", "scriptsaber.dll"));
                files = new ViewerFiles(Path.Combine(UnityGame.UserDataPath, "ScriptSaber"), message => logger.Warn(message));
                menu = new ViewerMenu(native, files, shaders, logger);
                menu.Patch(harmony);
                bladeBottom = AccessTools.DeclaredField(typeof(Saber), "_saberBladeBottomTransform")
                    ?? throw new MissingFieldException(nameof(Saber), "_saberBladeBottomTransform");
                bladeTop = AccessTools.DeclaredField(typeof(Saber), "_saberBladeTopTransform")
                    ?? throw new MissingFieldException(nameof(Saber), "_saberBladeTopTransform");
                saberLight = AccessTools.DeclaredField(typeof(SaberModelController), "_saberLight")
                    ?? throw new MissingFieldException(nameof(SaberModelController), "_saberLight");
                saberTrail = AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail")
                    ?? throw new MissingFieldException(nameof(SaberModelController), "_saberTrail");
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

                harmony.Patch(setup, postfix: new HarmonyMethod(typeof(Plugin), nameof(RecordLevelMode)));
                harmony.Patch(init, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterModelInitialized)));
                harmony.Patch(initColor, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterModelColorInitialized)));
                harmony.Patch(setColorScheme, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterColorSchemeChanged)));
                var siraSetColor = AccessTools.Method("SiraUtil.Extras.SaberExtensions:SetColor",
                    new[] { typeof(SaberModelController), typeof(Color) });
                if (siraSetColor != null)
                    harmony.Patch(siraSetColor, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterExternalColorSet)));
                harmony.Patch(update, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterSaberUpdated)));
                harmony.Patch(startCombo, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterComboStarted)));
                harmony.Patch(seek, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterSeek)));
                StockTrailAppearance.Patch(harmony);
                activePlugin = this;
                SceneManager.sceneUnloaded += OnSceneUnloaded;
                logger.Info("ScriptSaber runtime ready for standard solo play and the viewer.");
            }
            catch (Exception error)
            {
                logger.Error(error);
                Stop();
            }
        }

        [OnExit]
        public void Stop()
        {
            menu?.Dispose();
            menu = null;
            activePlugin = null;
            SceneManager.sceneUnloaded -= OnSceneUnloaded;
            ClearSaber();
            shaders.Dispose();
            native?.Dispose();
            native = null;
            gameplaySceneHandle = null;
            standardLevelIsSolo = false;
            harmony.UnpatchSelf();
        }

        private static void RecordLevelMode(LevelScenesTransitionSetupDataSO __instance)
        {
            if (!(activePlugin is Plugin plugin))
                return;
            plugin.eventSetup = __instance as StandardLevelScenesTransitionSetupDataSO;
            plugin.standardLevelIsSolo = plugin.eventSetup != null
                && string.Equals(plugin.eventSetup.gameMode, SoloGameMode, StringComparison.Ordinal);
        }

        private static void AfterComboStarted(ComboController __instance, BeatmapObjectManager ____beatmapObjectManager,
            int ____combo)
        {
            if (!(activePlugin is Plugin plugin) || !plugin.standardLevelIsSolo
                || plugin.eventSetup == null || __instance.gameObject.scene.name != StandardGameplayScene)
                return;

            int sceneHandle = __instance.gameObject.scene.handle;
            if (plugin.gameplayEvents?.SceneHandle == sceneHandle)
                return;
            try
            {
                AudioTimeSyncController? audio = Object.FindObjectsOfType<AudioTimeSyncController>(includeInactive: true)
                    .SingleOrDefault(controller => controller.gameObject.scene.handle == sceneHandle);
                if (audio == null)
                    return;
                plugin.PrepareGame(sceneHandle);
                if (plugin.hasGameplaySaber)
                    plugin.gameplayEvents = new GameplayEvents(plugin.gameplay!, audio, __instance, ____beatmapObjectManager,
                        plugin.eventSetup, ____combo);
            }
            catch (Exception error)
            {
                plugin.logger.Warn($"ScriptSaber could not subscribe to song events. {error.Message}");
            }
        }

        private static void AfterSeek(AudioTimeSyncController __instance)
        {
            if (!(activePlugin is Plugin plugin) || plugin.gameplayEvents?.SceneHandle != __instance.gameObject.scene.handle)
                return;
            plugin.gameplayEvents.Seek(__instance);
            plugin.saberA?.ClearTrails();
            plugin.saberB?.ClearTrails();
        }

        private static void AfterModelInitialized(SaberModelController __instance, Saber __1, ColorManager ____colorManager)
        {
            activePlugin?.PrepareVisual(__instance, __1, ____colorManager);
        }

        private static void AfterModelColorInitialized(SaberModelController __instance, SaberType __0, ColorManager ____colorManager)
        {
            if (!(activePlugin is Plugin plugin) || ____colorManager == null)
                return;
            Color color = ____colorManager.ColorForSaberType(__0);
            if (plugin.saberA?.Model == __instance)
                plugin.saberA.OnModelColorInitialized(color);
            if (plugin.saberB?.Model == __instance)
                plugin.saberB.OnModelColorInitialized(color);
        }

        private static void AfterColorSchemeChanged(ColorManager __instance)
        {
            if (!(activePlugin is Plugin plugin))
                return;
            plugin.saberA?.OnColorManagerChanged(__instance);
            plugin.saberB?.OnColorManagerChanged(__instance);
        }

        private static void AfterExternalColorSet(SaberModelController __0, Color __1)
        {
            if (!(activePlugin is Plugin plugin) || __0 == null)
                return;
            if (plugin.saberA?.Model == __0)
                plugin.saberA.OnExternalColorSet(__1);
            if (plugin.saberB?.Model == __0)
                plugin.saberB.OnExternalColorSet(__1);
        }

        private static void AfterSaberUpdated(Saber __instance)
        {
            if (!(activePlugin is Plugin plugin))
                return;

            try
            {
                SaberVisual? visual = GetGameplayBlade(__instance);
                if (visual == null)
                    return;
                if (plugin.gameplayEvents == null)
                    return;
                float speed = __instance.bladeSpeed;
                var frame = plugin.gameplayEvents.Snapshot(visual.HandIndex, RuntimeSession.ValidSpeed(speed) ? speed : 0f);
                visual.Update(frame.Sample, frame.TrailTime);
                plugin.UpdateTrailOrder();
            }
            catch (Exception error)
            {
                plugin.ClearSaber();
                plugin.logger.Error("ScriptSaber restored the standard saber models after a frame update failed.");
                plugin.logger.Error(error);
            }
        }

        internal static SaberVisual? GetGameplayBlade(Saber saber)
        {
            Plugin? plugin = activePlugin;
            if (plugin == null || !plugin.standardLevelIsSolo || !plugin.gameplaySceneHandle.HasValue)
                return null;

            SaberVisual? visual = saber.saberType == SaberType.SaberA ? plugin.saberA : plugin.saberB;
            return visual != null && visual.Saber == saber && visual.IsAlive ? visual : null;
        }

        /// <summary>
        /// Orders every Custom trail from the farthest to the nearest mesh center.
        /// Equal distances prefer the left hand and then the definition order.
        /// </summary>
        private void UpdateTrailOrder()
        {
            Camera? camera = Camera.main;
            if (camera == null || (saberA == null && saberB == null))
                return;

            Vector3 eye = camera.transform.position;
            int count = AddTrailEntries(saberA, eye, 0);
            count = AddTrailEntries(saberB, eye, count);
            if (count == 0)
                return;

            for (int index = 1; index < count; index++)
            {
                TrailOrderEntry entry = trailOrderEntries[index];
                int previous = index - 1;
                while (previous >= 0 && CompareTrailOrder(entry, trailOrderEntries[previous]) < 0)
                {
                    trailOrderEntries[previous + 1] = trailOrderEntries[previous];
                    previous--;
                }
                trailOrderEntries[previous + 1] = entry;
            }
            for (int index = 0; index < count; index++)
                trailOrderEntries[index].Trail!.SetSortingOrder(index);
        }

        private int AddTrailEntries(SaberVisual? visual, Vector3 eye, int count)
        {
            if (visual == null)
                return count;
            IReadOnlyList<SaberTrailVisual> trails = visual.Trails;
            for (int index = 0; index < trails.Count; index++)
            {
                if (count == trailOrderEntries.Length)
                    throw new InvalidOperationException("The trail order buffer is too small.");
                SaberTrailVisual trail = trails[index];
                trailOrderEntries[count++] = new TrailOrderEntry
                {
                    Trail = trail,
                    Hand = visual.HandIndex,
                    Definition = index,
                    Distance = trail.DistanceSquaredTo(eye),
                };
            }
            return count;
        }

        private static int CompareTrailOrder(TrailOrderEntry first, TrailOrderEntry second)
        {
            int comparison = second.Distance.CompareTo(first.Distance);
            if (comparison != 0)
                return comparison;
            comparison = first.Hand.CompareTo(second.Hand);
            return comparison != 0 ? comparison : first.Definition.CompareTo(second.Definition);
        }

        private void PrepareGame(int sceneHandle)
        {
            if (gameplaySceneHandle == sceneHandle) return;

            ClearSaber();
            gameplaySceneHandle = sceneHandle;
            gameplay = new RuntimeSession(native!, HostKind.Vr);
            try
            {
                files.Refresh(gameplay);
                files.Drain(gameplay,
                    onRead: source => GameplaySourceRead?.Invoke(Array.AsReadOnly(source)));
                SaberInfo left = gameplay.Saber(RuntimeSession.Left);
                SaberInfo right = gameplay.Saber(RuntimeSession.Right);
                hasGameplaySaber = left.Enabled != 0 && left.MeshCount != 0 && right.MeshCount != 0;
                if (!hasGameplaySaber) return;
                trailOrderEntries = new TrailOrderEntry[checked((int)(left.TrailCount + right.TrailCount))];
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
                ref SaberVisual? slot = ref (type == SaberType.SaberA ? ref saberA : ref saberB);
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
                slot = new SaberVisual(model, saber, bottom.position, top.position, colors, light, trail, gameplay!, shaders);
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
            trailOrderEntries = Array.Empty<TrailOrderEntry>();
        }

        private static bool DiscardDestroyedVisual(ref SaberVisual? visual)
        {
            if (visual == null || visual.IsAlive)
                return false;

            visual.Dispose();
            visual = null;
            return true;
        }
    }
}
