using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using HMUI;
using UnityEngine;
using UnityEngine.EventSystems;
using VRUIControls;

namespace ScriptSaber.Game
{
    internal static class GameMembers
    {
        internal static int VerifiedCount { get; private set; }

        internal static AccessTools.FieldRef<Saber, Transform> BladeBottom { get; private set; } = null!;
        internal static AccessTools.FieldRef<Saber, Transform> BladeTop { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberModelController, TubeBloomPrePassLight> Light { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberModelController, SaberTrail> Trail { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberModelController, ColorManager> Colors { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrail, SaberTrailRenderer> RendererPrefab { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrail, float> Duration { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrail, int> Frequency { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrail, int> Granularity { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrail, float> WhiteDuration { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrail, Color> BaseColor { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrail, SaberTrailRenderer> TrailRenderer { get; private set; } = null!;
        internal static AccessTools.FieldRef<SaberTrailRenderer, Color[]> VertexColors { get; private set; } = null!;
        internal static AccessTools.FieldRef<ComboController, BeatmapObjectManager> BeatmapObjects { get; private set; } = null!;
        internal static AccessTools.FieldRef<ComboController, int> Combo { get; private set; } = null!;
        internal static AccessTools.FieldRef<FlowCoordinator, BaseInputModule> InputModule { get; private set; } = null!;

        internal static MethodInfo BeforeActivation { get; private set; } = null!;
        internal static MethodInfo ManualUpdate { get; private set; } = null!;
        internal static MethodInfo ComboStart { get; private set; } = null!;
        internal static MethodInfo SeekTo { get; private set; } = null!;
        internal static MethodInfo UpdateVertices { get; private set; } = null!;
        internal static MethodInfo ProcessPointer { get; private set; } = null!;
        internal static MethodInfo PresentFlow { get; private set; } = null!;
        internal static MethodInfo DismissFlow { get; private set; } = null!;
        internal static MethodInfo GameClock { get; private set; } = null!;

        internal static MethodInfo? SiraSetColor() => AccessTools.Method("SiraUtil.Extras.SaberExtensions:SetColor",
            new[] { typeof(SaberModelController), typeof(Color) });

        internal static void Resolve(List<string> missing)
        {
            VerifiedCount = 0;
            BladeBottom = Field<Saber, Transform>("_saberBladeBottomTransform");
            BladeTop = Field<Saber, Transform>("_saberBladeTopTransform");
            Light = Field<SaberModelController, TubeBloomPrePassLight>("_saberLight");
            Trail = Field<SaberModelController, SaberTrail>("_saberTrail");
            Colors = Field<SaberModelController, ColorManager>("_colorManager");
            RendererPrefab = Field<SaberTrail, SaberTrailRenderer>("_trailRendererPrefab");
            Duration = Field<SaberTrail, float>("_trailDuration");
            Frequency = Field<SaberTrail, int>("_samplingFrequency");
            Granularity = Field<SaberTrail, int>("_granularity");
            WhiteDuration = Field<SaberTrail, float>("_whiteSectionMaxDuration");
            BaseColor = Field<SaberTrail, Color>("_color");
            TrailRenderer = Field<SaberTrail, SaberTrailRenderer>("_trailRenderer");
            VertexColors = Field<SaberTrailRenderer, Color[]>("_colors");
            BeatmapObjects = Field<ComboController, BeatmapObjectManager>("_beatmapObjectManager");
            Combo = Field<ComboController, int>("_combo");
            InputModule = Field<FlowCoordinator, BaseInputModule>("_baseInputModule");

            BeforeActivation = Method(typeof(LevelScenesTransitionSetupDataSO),
                "BeforeScenesWillBeActivatedAsync", missing);
            ManualUpdate = Method(typeof(Saber), nameof(Saber.ManualUpdate), missing);
            ComboStart = Method(typeof(ComboController), "Start", missing);
            SeekTo = Method(typeof(AudioTimeSyncController), "SeekTo", missing, typeof(float));
            UpdateVertices = Method(typeof(SaberTrailRenderer), "UpdateVertices", missing,
                typeof(TrailElementCollection), typeof(Color));
            ProcessPointer = Method(typeof(VRPointer), nameof(VRPointer.Process), missing, typeof(PointerEventData));
            PresentFlow = Method(typeof(FlowCoordinator), "PresentFlowCoordinator", missing,
                typeof(FlowCoordinator), typeof(Action), typeof(ViewController.AnimationDirection), typeof(bool), typeof(bool));
            DismissFlow = Method(typeof(FlowCoordinator), "DismissFlowCoordinator", missing,
                typeof(FlowCoordinator), typeof(ViewController.AnimationDirection), typeof(Action), typeof(bool));
            GameClock = AccessTools.PropertyGetter(typeof(TimeHelper), nameof(TimeHelper.time));
            if (GameClock == null)
                missing.Add("TimeHelper.time");
            else
            {
                VerifiedCount++;
                if (UpdateVertices != null && !CallsGameClock())
                    missing.Add("SaberTrailRenderer.UpdateVertices (TimeHelper.time)");
            }

            AccessTools.FieldRef<T, V> Field<T, V>(string name) where T : class
            {
                var field = AccessTools.DeclaredField(typeof(T), name);
                if (field != null && !field.IsStatic && field.FieldType == typeof(V))
                {
                    VerifiedCount++;
                    return AccessTools.FieldRefAccess<T, V>(field);
                }
                missing.Add($"{typeof(T).Name}.{name}");
                return null!;
            }
        }

        private static bool CallsGameClock()
        {
            try
            {
                return PatchProcessor.GetOriginalInstructions(UpdateVertices).Any(i => i.Calls(GameClock));
            }
            catch (Exception)
            {
                // Unreadable IL cannot guarantee that the clock replacement will work.
                return false;
            }
        }

        internal static MethodInfo Method(Type type, string name, List<string> missing, params Type[] parameters)
        {
            var method = AccessTools.DeclaredMethod(type, name, parameters);
            if (method == null || method.IsStatic)
            {
                missing.Add($"{type.Name}.{name}");
                return null!;
            }
            VerifiedCount++;
            return method;
        }
    }
}
