using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    /// <summary>
    /// One gameplay saber: the parts the product mod built, the trails, and the game's own blade.
    /// </summary>
    internal sealed class SaberObservation
    {
        internal static (bool StandardBody, int? StandardTrailRendererId) ObserveStandard(Saber saber, Camera camera)
        {
            var controlled = new MotionCapture.ControlledSaber(saber, UnityEngine.Object.FindObjectsOfType<SaberModelContainer>());
            var model = controlled.StockModel;
            var original = model == null ? null : GetStockTrail(model);
            var observation = Inspect(saber, model, camera, null, false, false);
            bool untouched = SaberFeature.GetGameplayBlade(saber) == null && observation.ReplacementRendererCount == 0;
            return (untouched && observation.StandardRenderersShown, untouched && GetAdjustedStockTrail(original) == null
                ? GetStockTrailRendererId(original) : null);
        }

        internal static ColorScheme MakeColorScheme(string id, Color left, Color right) =>
            new ColorScheme(id, id, true, id, true, true, left, right, false,
                Color.red, Color.blue, Color.white, false, Color.red, Color.blue, Color.white, Color.red);

        internal static bool ColorMatches(Color actual, Color expected) =>
            Mathf.Abs(actual.r - expected.r) <= 1f / 255f + 1e-4f
            && Mathf.Abs(actual.g - expected.g) <= 1f / 255f + 1e-4f
            && Mathf.Abs(actual.b - expected.b) <= 1f / 255f + 1e-4f;

        internal static bool RgbaMatches(float[]? actual, Color expected) =>
            actual != null && actual.Length >= 3
            && ColorMatches(new Color(actual[0], actual[1], actual[2], 1f), expected);

        private static bool BaseColorMatches(SaberVisual visual, Color expectedSrgb)
        {
            SaberPartVisual? playerPart = visual.Parts.FirstOrDefault(
                part => part.Settings.ColorSource == BladeColorSource.PlayerColor);
            if (playerPart == null)
                return false;
            Vector4 actual = playerPart.Material.GetVector("_BaseColorLinear");
            Color expectedLinear = expectedSrgb.linear;
            return Mathf.Abs(actual.x - expectedLinear.r) <= 0.002f
                && Mathf.Abs(actual.y - expectedLinear.g) <= 0.002f
                && Mathf.Abs(actual.z - expectedLinear.b) <= 0.002f;
        }

        internal static IEnumerable VerifyDynamicSaberColors(SaberManager sabers, Action<bool, object> report)
        {
            var left = SaberFeature.GetGameplayBlade(sabers.leftSaber);
            var right = SaberFeature.GetGameplayBlade(sabers.rightSaber);
            if (left == null || right == null)
            {
                report(false, new { error = "Missing gameplay SaberVisual." });
                yield break;
            }
            var colorManagerField = AccessTools.DeclaredField(typeof(SaberModelController), "_colorManager");
            var trailField = AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");
            var trailColorField = AccessTools.DeclaredField(typeof(SaberTrail), "_color");
            var colors = colorManagerField?.GetValue(left.Model) as ColorManager;
            var leftTrail = trailField?.GetValue(left.Model) as SaberTrail;
            var rightTrail = trailField?.GetValue(right.Model) as SaberTrail;
            if (colors == null || leftTrail == null || rightTrail == null || trailColorField == null)
            {
                report(false, new { error = "Missing ColorManager or SaberTrail." });
                yield break;
            }

            Color schemeLeft = new Color32(0x20, 0xE0, 0xFF, 0xFF);
            Color schemeRight = new Color32(0xFF, 0xB0, 0x20, 0xFF);
            colors.SetColorScheme(MakeColorScheme("HarnessDynamicScheme", schemeLeft, schemeRight));
            bool setSchemeOk = ColorMatches(left.PlayerColor, schemeLeft)
                && ColorMatches(right.PlayerColor, schemeRight)
                && BaseColorMatches(left, schemeLeft)
                && BaseColorMatches(right, schemeRight);

            Color initLeft = new Color32(0xE0, 0x50, 0xFF, 0xFF);
            Color initRight = new Color32(0x40, 0xE8, 0x90, 0xFF);
            colors.SetColorScheme(MakeColorScheme("HarnessDynamicInit", initLeft, initRight));
            left.Model.InitColor(SaberType.SaberA);
            right.Model.InitColor(SaberType.SaberB);
            bool initColorOk = ColorMatches(left.PlayerColor, initLeft)
                && ColorMatches(right.PlayerColor, initRight)
                && BaseColorMatches(left, initLeft)
                && BaseColorMatches(right, initRight);

            Color externalLeft = new Color32(0x30, 0xFF, 0x80, 0xFF);
            Color externalRight = new Color32(0xFF, 0x40, 0xC0, 0xFF);
            Color leftAlpha = (Color)trailColorField.GetValue(leftTrail);
            Color rightAlpha = (Color)trailColorField.GetValue(rightTrail);
            trailColorField.SetValue(leftTrail, new Color(externalLeft.r, externalLeft.g, externalLeft.b, leftAlpha.a));
            trailColorField.SetValue(rightTrail, new Color(externalRight.r, externalRight.g, externalRight.b, rightAlpha.a));
            yield return null;
            yield return null;
            bool trailSyncOk = ColorMatches(left.PlayerColor, externalLeft)
                && ColorMatches(right.PlayerColor, externalRight)
                && BaseColorMatches(left, externalLeft)
                && BaseColorMatches(right, externalRight);

            report(setSchemeOk && initColorOk && trailSyncOk, new
            {
                setSchemeOk,
                initColorOk,
                trailSyncOk,
                finalLeft = SaberShaders.FormatRgb(left.PlayerColor),
                finalRight = SaberShaders.FormatRgb(right.PlayerColor),
            });
        }
        private static readonly System.Reflection.FieldInfo? ColorManagerField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_colorManager");
        private static readonly System.Reflection.FieldInfo? SaberTrailField =
            AccessTools.DeclaredField(typeof(SaberModelController), "_saberTrail");

        public bool StandardRenderersShown { get; private set; }
        public bool StandardRenderersHidden { get; private set; }
        public int ReplacementRendererCount { get; private set; }
        public PartObservation[] Parts { get; private set; } = Array.Empty<PartObservation>();
        public TrailObservation[]? Trails { get; private set; }
        public int? StockTrailRendererId { get; private set; }
        public StockTrailObservation? StockTrailAdjustment { get; private set; }
        public float[]? PlayerColorRgba { get; private set; }
        public float[]? GameBladeBaseWorld { get; private set; }
        public float[]? GameBladeTipWorld { get; private set; }
        public float[]? GameBladeBaseViewport { get; private set; }
        public float[]? GameBladeTipViewport { get; private set; }
        public bool GameBladeInViewport { get; private set; }
        public bool GameBladeTracksMovement { get; private set; }
        public string GameBladePoseInput { get; private set; } = "";
        public float? GameBladeSpeedMetresPerSecond { get; private set; }
        public float? GameBladeMovementTimeSeconds { get; private set; }

        internal uint Hand { get; private set; }
        internal FrameContext? AppliedEventFrame { get; private set; }
        public object? EventFrame => AppliedEventFrame.HasValue ? DescribeEvents(AppliedEventFrame.Value) : null;

        internal static object DescribeEvents(FrameContext context) => new
        {
            latest = context.Latest.ToString(),
            combo = context.Combo,
            noteCut = EventState(context.NoteCut),
            wrongDirection = EventState(context.WrongDirection),
            wrongHand = EventState(context.WrongHand),
            bombCut = EventState(context.BombCut),
            fullCombo = EventState(context.FullCombo),
        };

        private static object EventState(FrameEventState state) =>
            new { count = state.Count, elapsed = state.Count == 0 ? (double?)null : state.Elapsed };

        internal static SaberObservation Inspect(Saber saber, SaberModelController? stockModel, Camera camera,
            SaberExpectation? expected, bool gameUpdatedAtTargetPose, bool controllerPoseInput)
        {
            var observation = new SaberObservation();
            observation.Hand = saber.saberType == SaberType.SaberA ? RuntimeSession.Left : RuntimeSession.Right;
            observation.GameBladePoseInput = controllerPoseInput ? "controller" : "saber";
            var visual = SaberFeature.GetGameplayBlade(saber);
            observation.InspectGameBlade(saber, camera, gameUpdatedAtTargetPose);
            SaberModelController? model = visual?.Model ?? stockModel;
            Color? playerColor = null;
            if (model != null && ColorManagerField?.GetValue(model) is ColorManager colors)
            {
                playerColor = colors.ColorForSaberType(saber.saberType);
                observation.PlayerColorRgba = PartObservation.Rgba(playerColor);
            }
            if (model != null)
            {
                // The game instantiates SaberTrailRenderer outside the saber model hierarchy in SaberTrail.Awake.
                MeshRenderer[] renderers = model.GetComponentsInChildren<MeshRenderer>(true);
                observation.ReplacementRendererCount = renderers.Count(SaberVisual.IsReplacementRenderer);
                observation.StandardRenderersShown = renderers.Any(renderer => !SaberVisual.IsReplacementRenderer(renderer)
                    && renderer.GetComponent<MeshFilter>()?.sharedMesh != null
                    && PartObservation.Shown(renderer, camera));
                Behaviour? original = GetStockTrail(model);
                Behaviour? adjusted = GetAdjustedStockTrail(original);
                observation.StockTrailRendererId = GetStockTrailRendererId(adjusted ?? original);
                if (original != null && adjusted != null)
                    observation.StockTrailAdjustment = new StockTrailObservation(original, adjusted);
            }

            if (visual == null)
                return observation;

            observation.StandardRenderersHidden = visual.StandardRenderersHidden;
            if (visual.AppliedFrame is FrameSample frame)
                observation.AppliedEventFrame = visual.Runtime.SongContext(frame);
            observation.Trails = visual.Trails.Select(trail =>
                new TrailObservation(trail, saber, visual.Runtime.PoseCount(visual.HandIndex, trail.Index))).ToArray();
            MaterialExpectation?[] materials = expected != null
                ? expected.MaterialsAt(observation.GameBladeSpeedMetresPerSecond, observation.Hand)
                : Array.Empty<MaterialExpectation?>();
            var expectedParts = saber.saberType == SaberType.SaberA ? expected?.LeftParts : expected?.Parts;
            observation.Parts = visual.Parts.Select((part, index) => new PartObservation(part,
                expectedParts != null && index < expectedParts.Count ? expectedParts[index] : null,
                index < materials.Length ? materials[index] : null, playerColor, saber, camera)).ToArray();
            return observation;
        }

        internal int[] AppendTriangles(List<StripeProbe.Triangle> triangles)
        {
            var first = new int[Parts.Length];
            for (int index = 0; index < Parts.Length; index++)
                first[index] = Parts[index].AppendTriangles(triangles);
            return first;
        }

        internal void AttachStripes(CameraSnapshot camera, int width, int height, IReadOnlyList<StripeProbe.Triangle> occluders,
            int[] firstTriangles)
        {
            for (int index = 0; index < Parts.Length; index++)
                Parts[index].AttachStripes(camera, width, height, occluders, firstTriangles[index]);
        }

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height)
        {
            foreach (PartObservation part in Parts)
                part.MeasureDisplayPixels(pixels, width, height);
        }

        internal static Behaviour? GetStockTrail(SaberModelController model)
        {
            return SaberTrailField?.GetValue(model) as Behaviour
                ?? model.GetComponentsInChildren<MonoBehaviour>(true).FirstOrDefault(
                    behaviour => behaviour != null && behaviour.GetType().Name == "SaberTrail");
        }

        internal static SaberTrail? GetAdjustedStockTrail(Behaviour? original) =>
            original?.GetComponentsInChildren<SaberTrail>().FirstOrDefault(trail =>
                trail != original && trail.gameObject.name == "ScriptSaber adjusted stock trail"
                    && trail.isActiveAndEnabled);

        internal static int? GetStockTrailRendererId(Behaviour? trail)
        {
            if (trail == null || !trail.isActiveAndEnabled)
                return null;

            var trailRenderer = AccessTools.Field(trail.GetType(), "_trailRenderer")?.GetValue(trail) as Component;
            if (trailRenderer == null)
                return null;

            var meshRenderer = AccessTools.Field(trailRenderer.GetType(), "_meshRenderer")?.GetValue(trailRenderer)
                as MeshRenderer;
            return meshRenderer != null && meshRenderer.enabled && meshRenderer.gameObject.activeInHierarchy
                && !meshRenderer.forceRenderingOff && meshRenderer.sharedMaterial != null
                ? meshRenderer.GetInstanceID() : (int?)null;
        }

        private void InspectGameBlade(Saber saber, Camera camera, bool gameUpdatedAtTargetPose)
        {
            Vector3 bladeBase = saber.saberBladeBottomPosForVisualEffects;
            Vector3 bladeTip = saber.saberBladeTopPosForVisualEffects;
            Vector3 viewportBase = camera.WorldToViewportPoint(bladeBase);
            Vector3 viewportTip = camera.WorldToViewportPoint(bladeTip);
            var movement = saber.movementDataForVisualEffects.lastAddedData;
            if (PartObservation.Finite(bladeBase) && PartObservation.Finite(bladeTip) && PartObservation.Finite(viewportBase)
                && PartObservation.Finite(viewportTip))
            {
                GameBladeBaseWorld = PartObservation.Components(bladeBase);
                GameBladeTipWorld = PartObservation.Components(bladeTip);
                GameBladeBaseViewport = PartObservation.Components(viewportBase);
                GameBladeTipViewport = PartObservation.Components(viewportTip);
                GameBladeInViewport = PartObservation.Inside(viewportBase, camera)
                    && PartObservation.Inside(viewportTip, camera)
                    && (bladeTip - bladeBase).sqrMagnitude > 0.01f;
                GameBladeTracksMovement = gameUpdatedAtTargetPose && PartObservation.Finite(movement.time)
                    && Near(bladeBase, movement.bottomPos) && Near(bladeTip, movement.topPos);
            }
            if (PartObservation.Finite(movement.time))
                GameBladeMovementTimeSeconds = movement.time;
            float speed = saber.bladeSpeed;
            if (PartObservation.Finite(speed))
                GameBladeSpeedMetresPerSecond = speed;
        }

        private static bool Near(Vector3 actual, Vector3 expected) =>
            Math.Abs(actual.x - expected.x) <= PartObservation.GeometryTolerance
            && Math.Abs(actual.y - expected.y) <= PartObservation.GeometryTolerance
            && Math.Abs(actual.z - expected.z) <= PartObservation.GeometryTolerance;
    }
}
