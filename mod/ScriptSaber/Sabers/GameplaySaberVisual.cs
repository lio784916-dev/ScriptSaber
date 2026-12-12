using System;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.Sabers
{
    internal sealed class GameplaySaberVisual : SaberVisual
    {
        private static readonly FieldInfo TrailColorField = AccessTools.DeclaredField(typeof(SaberTrail), "_color");

        private readonly ColorManager colorManager;
        private readonly TubeBloomPrePassLight? saberLight;
        private readonly SaberTrail? saberTrail;
        private Color schemeColor;
        private Color? lightColor;
        private Color? trailColor;
        private StockTrailAppearance? stockTrail;

        internal GameplaySaberVisual(SaberModelController model, Saber saber, Vector3 bottom, Vector3 top,
            ColorManager colors, TubeBloomPrePassLight? light, SaberTrail? trail, RuntimeSession runtime, SaberShaders shaders)
            : this(model, saber, bottom, top, colors, light, trail, runtime, shaders, StandardRenderers(model))
        {
        }

        private GameplaySaberVisual(SaberModelController model, Saber saber, Vector3 bottom, Vector3 top,
            ColorManager colors, TubeBloomPrePassLight? light, SaberTrail? trail, RuntimeSession runtime, SaberShaders shaders,
            MeshRenderer[] standardRenderers)
            : base(model.transform, BladePose(model.transform, bottom, top), standardRenderers,
                standardRenderers[0].gameObject.layer, colors.ColorForSaberType(saber.saberType), runtime,
                ContentKind.Active, saber.saberType == SaberType.SaberA ? RuntimeSession.Left : RuntimeSession.Right, shaders)
        {
            Model = model;
            Saber = saber;
            colorManager = colors;
            saberLight = light;
            saberTrail = trail;
            schemeColor = PlayerColor;
            lightColor = light != null ? (Color?)light.color : null;
            trailColor = ReadTrailColor(trail);
        }

        internal SaberModelController Model { get; }
        internal Saber Saber { get; }
        internal override bool IsAlive => Model != null && base.IsAlive;

        private static MeshRenderer[] StandardRenderers(SaberModelController model)
        {
            var renderers = model.GetComponentsInChildren<MeshRenderer>(true)
                .Where(renderer => !renderer.forceRenderingOff && renderer.GetComponent<MeshFilter>()?.sharedMesh != null
                    && !IsReplacementRenderer(renderer)).ToArray();
            if (renderers.Length == 0)
                throw new InvalidOperationException("The game's saber has no mesh renderers.");
            return renderers;
        }

        private static Pose BladePose(Transform model, Vector3 bottom, Vector3 top)
        {
            Vector3 origin = model.InverseTransformPoint(bottom);
            Vector3 direction = model.InverseTransformPoint(top) - origin;
            if (direction.sqrMagnitude <= 0.0001f)
                throw new InvalidOperationException("The game's saber has no usable blade axis.");
            return new Pose(origin, Quaternion.FromToRotation(Vector3.forward, direction));
        }

        internal void OnModelColorInitialized(Color color)
        {
            schemeColor = color;
            lightColor = saberLight != null ? (Color?)saberLight.color : null;
            trailColor = ReadTrailColor(saberTrail);
            ApplyGameplayColor(color);
        }

        internal void OnExternalColorSet(Color color)
        {
            schemeColor = colorManager.ColorForSaberType(Saber.saberType);
            lightColor = saberLight != null ? (Color?)saberLight.color : null;
            trailColor = ReadTrailColor(saberTrail);
            ApplyGameplayColor(new Color(color.r, color.g, color.b, 1f));
        }

        internal void OnColorManagerChanged(ColorManager changed)
        {
            if (ReferenceEquals(changed, colorManager))
                SyncPlayerColor();
        }

        internal void SyncPlayerColor()
        {
            Color currentScheme = colorManager.ColorForSaberType(Saber.saberType);
            Color? currentLight = saberLight != null ? (Color?)saberLight.color : null;
            Color? currentTrail = ReadTrailColor(saberTrail);
            if (currentLight.HasValue && lightColor.HasValue && currentLight.Value != lightColor.Value)
            {
                lightColor = currentLight;
                trailColor = currentTrail;
                schemeColor = currentScheme;
                ApplyGameplayColor(new Color(currentLight.Value.r, currentLight.Value.g, currentLight.Value.b, 1f));
                return;
            }
            if (currentTrail.HasValue && trailColor.HasValue && currentTrail.Value != trailColor.Value)
            {
                trailColor = currentTrail;
                lightColor = currentLight;
                schemeColor = currentScheme;
                ApplyGameplayColor(new Color(currentTrail.Value.r, currentTrail.Value.g, currentTrail.Value.b, 1f));
                return;
            }
            if (currentScheme != schemeColor)
            {
                schemeColor = currentScheme;
                lightColor = currentLight;
                trailColor = currentTrail;
                ApplyGameplayColor(currentScheme);
            }
        }

        private static Color? ReadTrailColor(SaberTrail? trail)
        {
            if (trail == null || TrailColorField == null)
                return null;
            Color value = (Color)TrailColorField.GetValue(trail);
            return new Color(value.r, value.g, value.b, 1f);
        }

        private void ApplyGameplayColor(Color color)
        {
            if (PlayerColor == color) return;
            ApplyPlayerColor(color);
            stockTrail?.SyncColor(color);
        }

        internal void Update(FrameSample frame, float trailTime)
        {
            if (!Shown) return;
            SyncPlayerColor();
            Update(frame, trailTime, Saber.saberBladeBottomPosForVisualEffects, Saber.saberBladeTopPosForVisualEffects);
        }

        internal override void Show()
        {
            if (Shown) return;
            SyncPlayerColor();
            stockTrail = StockTrailAppearance.Apply(saberTrail, Saber.movementDataForVisualEffects, StockTrail);
            stockTrail?.SyncColor(PlayerColor);
            base.Show();
        }

        internal override void Hide()
        {
            base.Hide();
            stockTrail?.Dispose();
            stockTrail = null;
        }
    }
}
