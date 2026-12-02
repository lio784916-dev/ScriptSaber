using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security;
using HarmonyLib;
using IPA;
using IPA.Utilities;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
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
        private const int MaximumSourceBytes = 65_536;
        private static Plugin? activePlugin;

        internal static event Action<ReadOnlyCollection<byte>>? GameplaySourceRead;

        private readonly Logger logger;
        private readonly Harmony harmony = new Harmony("ScriptSaber");
        private readonly SaberShaders shaders = new SaberShaders();
        private FieldInfo? bladeBottom;
        private FieldInfo? bladeTop;
        private int? gameplaySceneHandle;
        private bool standardLevelIsSolo;
        private List<SaberPart>? builtSaber;
        private List<TrailDefinition>? builtTrails;
        private FrameProgram? frameProgram;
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
                bladeBottom = AccessTools.DeclaredField(typeof(Saber), "_saberBladeBottomTransform")
                    ?? throw new MissingFieldException(nameof(Saber), "_saberBladeBottomTransform");
                bladeTop = AccessTools.DeclaredField(typeof(Saber), "_saberBladeTopTransform")
                    ?? throw new MissingFieldException(nameof(Saber), "_saberBladeTopTransform");
                var init = AccessTools.DeclaredMethod(typeof(SaberModelController), nameof(SaberModelController.Init),
                    new[] { typeof(Transform), typeof(Saber), typeof(Color) })
                    ?? throw new MissingMethodException(nameof(SaberModelController), nameof(SaberModelController.Init));
                var setup = AccessTools.DeclaredMethod(typeof(LevelScenesTransitionSetupDataSO),
                    nameof(LevelScenesTransitionSetupDataSO.BeforeScenesWillBeActivatedAsync), Type.EmptyTypes)
                    ?? throw new MissingMethodException(nameof(LevelScenesTransitionSetupDataSO),
                        nameof(LevelScenesTransitionSetupDataSO.BeforeScenesWillBeActivatedAsync));
                var update = AccessTools.DeclaredMethod(typeof(Saber), nameof(Saber.ManualUpdate), Type.EmptyTypes)
                    ?? throw new MissingMethodException(nameof(Saber), nameof(Saber.ManualUpdate));

                harmony.Patch(setup, postfix: new HarmonyMethod(typeof(Plugin), nameof(RecordLevelMode)));
                harmony.Patch(init, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterModelInitialized)));
                harmony.Patch(update, postfix: new HarmonyMethod(typeof(Plugin), nameof(AfterSaberUpdated)));
                activePlugin = this;
                SceneManager.sceneUnloaded += OnSceneUnloaded;
                logger.Info("ScriptSaber ready to build saber meshes with the Rust core in standard solo play.");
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
            activePlugin = null;
            SceneManager.sceneUnloaded -= OnSceneUnloaded;
            ClearSaber();
            shaders.Dispose();
            gameplaySceneHandle = null;
            standardLevelIsSolo = false;
            harmony.UnpatchSelf();
        }

        private static void RecordLevelMode(LevelScenesTransitionSetupDataSO __instance)
        {
            if (activePlugin is Plugin plugin)
                plugin.standardLevelIsSolo = __instance is StandardLevelScenesTransitionSetupDataSO standard
                    && string.Equals(standard.gameMode, SoloGameMode, StringComparison.Ordinal);
        }

        private static void AfterModelInitialized(SaberModelController __instance, Saber __1, ColorManager ____colorManager)
        {
            activePlugin?.PrepareVisual(__instance, __1, ____colorManager);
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
                if (plugin.frameProgram is FrameProgram program)
                {
                    float speed = __instance.bladeSpeed;
                    if (FrameProgram.ValidSpeed(speed))
                        visual.UpdateFrameColors(program, speed);
                }
                visual.UpdateTrails();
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
            var entries = new List<(SaberTrailVisual Trail, int Hand, int Definition, float Distance)>(
                (saberA?.Trails.Count ?? 0) + (saberB?.Trails.Count ?? 0));
            AddTrails(saberA);
            AddTrails(saberB);
            if (entries.Count == 0)
                return;

            entries.Sort((first, second) =>
            {
                int comparison = second.Distance.CompareTo(first.Distance);
                if (comparison != 0)
                    return comparison;
                comparison = first.Hand.CompareTo(second.Hand);
                return comparison != 0 ? comparison : first.Definition.CompareTo(second.Definition);
            });
            for (int index = 0; index < entries.Count; index++)
                entries[index].Trail.SetSortingOrder(index);

            void AddTrails(SaberVisual? visual)
            {
                if (visual == null)
                    return;
                for (int index = 0; index < visual.Trails.Count; index++)
                {
                    SaberTrailVisual trail = visual.Trails[index];
                    entries.Add((trail, visual.HandIndex, index, trail.DistanceSquaredTo(eye)));
                }
            }
        }

        private void PrepareVisual(SaberModelController model, Saber saber, ColorManager colors)
        {
            var standardGameplay = SceneManager.GetSceneByName(StandardGameplayScene);
            if (!standardGameplay.IsValid() || !standardGameplay.isLoaded)
                return;

            try
            {
                if (gameplaySceneHandle != standardGameplay.handle)
                {
                    ClearSaber();
                    gameplaySceneHandle = standardGameplay.handle;
                    builtSaber = standardLevelIsSolo ? LoadSaber(out frameProgram, out builtTrails) : null;
                }

                if (builtSaber == null)
                    return;
                if (builtSaber.Any(part => part.Mesh == null))
                {
                    ClearSaber();
                    return;
                }

                bool lostSaberA = DiscardDestroyedVisual(ref saberA);
                bool lostSaberB = DiscardDestroyedVisual(ref saberB);
                if (lostSaberA || lostSaberB)
                {
                    saberA?.Hide();
                    saberB?.Hide();
                }

                // SaberModelContainer initializes the rendered model before Saber.ManualUpdate caches blade positions.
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
                }

                bool usePlayerColor = builtSaber.Any(part => part.Material.ColorSource == BladeColorSource.PlayerColor)
                    || (builtTrails != null && builtTrails.Any(trail =>
                        trail.Kind != TrailKind.Stock
                        && trail.Material.ColorSource == BladeColorSource.PlayerColor));
                Color playerColor = usePlayerColor ? colors.ColorForSaberType(type) : default;
                slot = new SaberVisual(model, saber, bottom.position, top.position, playerColor, builtSaber,
                    builtTrails != null ? (IReadOnlyList<TrailDefinition>)builtTrails : Array.Empty<TrailDefinition>(),
                    frameProgram, shaders);
                if (saberA == null || saberB == null)
                    return;

                saberA.Show();
                saberB.Show();
                logger.Info($"ScriptSaber applied {builtSaber.Count} Rust meshes and {builtTrails?.Count ?? 0} trails to both sabers: "
                    + string.Join(", ", builtSaber.Select(part => $"{part.Name} ({part.Mesh.vertexCount} vertices)")) + ".");
            }
            catch (Exception error)
            {
                ClearSaber();
                logger.Error("ScriptSaber kept the standard saber models.");
                logger.Error(error);
            }
        }

        private List<SaberPart>? LoadSaber(out FrameProgram? loadedProgram, out List<TrailDefinition>? loadedTrails)
        {
            const string relativePath = "UserData/ScriptSaber/active.scriptsaber";
            loadedProgram = null;
            loadedTrails = null;
            byte[] source;
            try
            {
                string path = Path.Combine(UnityGame.UserDataPath, "ScriptSaber", "active.scriptsaber");
                using var reader = new BinaryReader(File.OpenRead(path));
                long length = reader.BaseStream.Length;
                if (length > MaximumSourceBytes)
                    throw new InvalidDataException($"The saber file exceeds the {MaximumSourceBytes}-byte limit.");
                source = reader.ReadBytes((int)length);
                if (source.Length != length)
                    throw new EndOfStreamException("The saber file changed while it was being read.");
            }
            catch (Exception error) when (error is FileNotFoundException || error is DirectoryNotFoundException)
            {
                logger.Info($"ScriptSaber kept the standard saber models. No active script was found at {relativePath}.");
                return null;
            }
            catch (Exception error) when (error is IOException || error is InvalidDataException
                || error is UnauthorizedAccessException || error is SecurityException)
            {
                logger.Warn($"ScriptSaber kept the standard saber models. Could not load {relativePath}. {error.Message}");
                return null;
            }

            GameplaySourceRead?.Invoke(Array.AsReadOnly(source));
            var definition = new SaberDefinitionBuffer();
            if (definition.Open(source) is SourceDiagnostic diagnostic)
            {
                logger.Warn($"ScriptSaber kept the standard saber models. {relativePath}:{diagnostic.Line}:{diagnostic.Column} "
                    + $"(byte {diagnostic.ByteOffset}) {diagnostic.Message}");
                return null;
            }

            IReadOnlyList<NamedMesh> meshes = definition.BuildMeshes();
            IReadOnlyList<TrailDefinition> trails = definition.ReadTrails();
            FrameProgram? program = definition.ReadFrameProgram();
            var frameTargets = new bool[meshes.Count];
            if (program != null)
            {
                // Every evaluation writes the same mesh indices, including at zero speed.
                FrameUpdate[] updates = program.CreateUpdateBuffer();
                int updateCount = program.Evaluate(0f, updates);
                for (int index = 0; index < updateCount; index++)
                {
                    uint kind = updates[index].TargetKind;
                    uint target = updates[index].TargetIndex;
                    if (kind == 0)
                    {
                        if (target >= meshes.Count)
                            throw new InvalidOperationException("A frame update targets an unknown mesh.");
                        frameTargets[target] = true;
                    }
                    else if (kind == 1)
                    {
                        if (target >= trails.Count || trails[(int)target].Kind == TrailKind.Stock)
                            throw new InvalidOperationException("A frame update targets an unknown trail.");
                    }
                    else
                    {
                        throw new InvalidOperationException("A frame update has an unknown target kind.");
                    }
                }
            }
            var parts = new List<SaberPart>(meshes.Count);
            try
            {
                for (int index = 0; index < meshes.Count; index++)
                {
                    NamedMesh mesh = meshes[index];
                    parts.Add(new SaberPart(mesh.Name, mesh.Kind, CreateMesh(mesh.Mesh), mesh.Material, mesh.Surface, frameTargets[index]));
                }
                loadedProgram = program;
                loadedTrails = new List<TrailDefinition>(trails);
                return parts;
            }
            catch
            {
                DestroyMeshes(parts);
                throw;
            }
        }

        private static Mesh CreateMesh(MeshBuffer output)
        {
            var mesh = UnityMeshAdapter.Create(output);
            try
            {
                // Internal-Colored and the fallback sprite shader multiply by the vertex color.
                mesh.colors32 = Enumerable.Repeat(new Color32(255, 255, 255, 255), mesh.vertexCount).ToArray();
                return mesh;
            }
            catch
            {
                Object.Destroy(mesh);
                throw;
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
            frameProgram = null;
            builtTrails = null;
            saberA?.Dispose();
            saberB?.Dispose();
            saberA = null;
            saberB = null;
            if (builtSaber != null)
                DestroyMeshes(builtSaber);
            builtSaber = null;
        }

        private static void DestroyMeshes(List<SaberPart> parts)
        {
            foreach (var part in parts)
                Object.Destroy(part.Mesh);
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
