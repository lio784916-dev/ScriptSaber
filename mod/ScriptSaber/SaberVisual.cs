using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber
{
    internal sealed class SaberVisual : IDisposable
    {
        internal const string BladeObjectName = "ScriptSaber blade";
        internal const string HandleObjectName = "ScriptSaber handle";
        private const string ModelObjectName = "ScriptSaber model";
        private static readonly FieldInfo? TrailColorField = AccessTools.DeclaredField(typeof(SaberTrail), "_color");

        private readonly MeshRenderer[] standardRenderers;
        private readonly List<SaberPartVisual> parts = new List<SaberPartVisual>();
        private readonly List<SaberTrailVisual> trails = new List<SaberTrailVisual>();
        private readonly TrailInfo? chosenStockTrail;
        private readonly SaberInfo info;
        private readonly ColorManager colorManager;
        private readonly TubeBloomPrePassLight? saberLight;
        private readonly SaberTrail? saberTrail;
        private Color playerColor;
        private Color schemeColor;
        private Color? lightColor;
        private Color? trailColor;
        private readonly GameObject root;
        private readonly Color[] frameColors;
        private readonly Color[] appliedColors;
        private EvaluatedPaint[] paints = Array.Empty<EvaluatedPaint>();
        private StockTrailAppearance? stockTrail;
        private bool shown;

        internal SaberVisual(SaberModelController model, Saber saber, Vector3 bottom, Vector3 top,
            ColorManager colorManager, TubeBloomPrePassLight? saberLight, SaberTrail? saberTrail,
            RuntimeSession runtime, SaberShaders shaders)
        {
            Model = model;
            Saber = saber;
            Runtime = runtime;
            this.colorManager = colorManager;
            this.saberLight = saberLight;
            this.saberTrail = saberTrail;
            schemeColor = colorManager.ColorForSaberType(saber.saberType);
            lightColor = saberLight != null ? (Color?)saberLight.color : null;
            trailColor = ReadTrailColor(saberTrail);
            playerColor = schemeColor;
            HandIndex = saber.saberType == SaberType.SaberA ? RuntimeSession.Left : RuntimeSession.Right;
            info = runtime.Saber(HandIndex);
            frameColors = new Color[info.MeshCount];
            appliedColors = new Color[info.MeshCount];

            standardRenderers = model.GetComponentsInChildren<MeshRenderer>(true)
                .Where(renderer => !renderer.forceRenderingOff && renderer.GetComponent<MeshFilter>()?.sharedMesh != null
                    && !IsReplacementRenderer(renderer)).ToArray();
            if (standardRenderers.Length == 0)
                throw new InvalidOperationException("The game's saber has no mesh renderers.");

            Vector3 origin = model.transform.InverseTransformPoint(bottom);
            Vector3 direction = model.transform.InverseTransformPoint(top) - origin;
            if (direction.sqrMagnitude <= 0.0001f)
                throw new InvalidOperationException("The game's saber has no usable blade axis.");

            int layer = standardRenderers[0].gameObject.layer;
            root = new GameObject(ModelObjectName) { layer = layer };
            root.SetActive(false);
            root.transform.SetParent(model.transform, false);
            root.transform.localPosition = origin;
            root.transform.localRotation = Quaternion.FromToRotation(Vector3.forward, direction);
            try
            {
                for (uint index = 0; index < info.MeshCount; index++)
                {
                    var mesh = runtime.Mesh(HandIndex, index);
                    var settings = runtime.Material(HandIndex, index);
                    string name = runtime.Name(HandIndex, 0, index);
                    bool primaryBlade = mesh.Info.Part == MeshKind.Blade && Renderer == null;
                    bool primaryGrip = mesh.Info.Part == MeshKind.Grip && HandleRenderer == null;
                    string objectName = primaryBlade ? BladeObjectName : primaryGrip ? HandleObjectName : $"ScriptSaber mesh {name}";
                    Color color = SaberShaders.ResolveColor(settings.ColorSource, settings.Color, playerColor);
                    var part = SaberPartVisual.Create(root, objectName, name, mesh, settings, color, shaders);
                    appliedColors[index] = color;
                    parts.Add(part);
                    if (primaryBlade)
                        Renderer = part.Renderer;
                    if (primaryGrip)
                        HandleRenderer = part.Renderer;
                }
                for (uint index = 0; index < info.TrailCount; index++)
                {
                    var trail = runtime.Trail(HandIndex, index);
                    if (trail.Visible == 0)
                        continue;
                    if (trail.Kind == TrailKind.Stock)
                    {
                        chosenStockTrail ??= trail;
                        continue;
                    }
                    trails.Add(new SaberTrailVisual(runtime, HandIndex, index, runtime.Name(HandIndex, 1, index),
                        trail, playerColor, layer, shaders));
                }
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal RuntimeSession Runtime { get; }
        internal SaberModelController Model { get; }
        internal Saber Saber { get; }
        internal uint HandIndex { get; }
        internal Color PlayerColor => playerColor;
        internal MeshRenderer? Renderer { get; }
        internal MeshRenderer? HandleRenderer { get; }
        internal IReadOnlyList<SaberPartVisual> Parts => parts;
        internal IReadOnlyList<SaberTrailVisual> Trails => trails;
        internal bool StandardRenderersHidden => shown
            && standardRenderers.All(renderer => renderer == null || renderer.forceRenderingOff);
        internal bool IsAlive => Model != null && root != null && parts.All(part => part.Renderer != null);
        internal FrameSample? AppliedFrame { get; private set; }

        internal static bool IsReplacementRenderer(MeshRenderer renderer) => renderer.transform.parent?.name == ModelObjectName;

        internal void OnModelColorInitialized(Color color)
        {
            schemeColor = color;
            lightColor = saberLight != null ? (Color?)saberLight.color : null;
            trailColor = ReadTrailColor(saberTrail);
            ApplyPlayerColor(color);
        }

        internal void OnExternalColorSet(Color color)
        {
            schemeColor = colorManager.ColorForSaberType(Saber.saberType);
            lightColor = saberLight != null ? (Color?)saberLight.color : null;
            trailColor = ReadTrailColor(saberTrail);
            ApplyPlayerColor(new Color(color.r, color.g, color.b, 1f));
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
                ApplyPlayerColor(new Color(currentLight.Value.r, currentLight.Value.g, currentLight.Value.b, 1f));
                return;
            }
            if (currentTrail.HasValue && trailColor.HasValue && currentTrail.Value != trailColor.Value)
            {
                trailColor = currentTrail;
                lightColor = currentLight;
                schemeColor = currentScheme;
                ApplyPlayerColor(new Color(currentTrail.Value.r, currentTrail.Value.g, currentTrail.Value.b, 1f));
                return;
            }
            if (currentScheme != schemeColor)
            {
                schemeColor = currentScheme;
                lightColor = currentLight;
                trailColor = currentTrail;
                ApplyPlayerColor(currentScheme);
            }
        }

        private static Color? ReadTrailColor(SaberTrail? trail)
        {
            if (trail == null || TrailColorField == null)
                return null;
            Color value = (Color)TrailColorField.GetValue(trail);
            return new Color(value.r, value.g, value.b, 1f);
        }

        private void ApplyPlayerColor(Color color)
        {
            if (playerColor == color) return;
            playerColor = color;
            foreach (var trail in trails)
                trail.SetPlayerColor(color);
            stockTrail?.SyncColor(color);
            for (int index = 0; index < parts.Count; index++)
            {
                var material = parts[index].Settings;
                if (material.ColorSource != BladeColorSource.PlayerColor) continue;
                if (appliedColors[index] == color) continue;
                SaberShaders.SetBaseColor(parts[index].Material, color);
                appliedColors[index] = color;
            }
        }

        internal void Update(FrameSample frame, float trailTime)
        {
            if (!shown || !root.activeInHierarchy)
                return;

            SyncPlayerColor();
            int count = Runtime.Evaluate(frame, ref paints);
            for (int index = 0; index < parts.Count; index++)
            {
                var material = parts[index].Settings;
                frameColors[index] = SaberShaders.ResolveColor(material.ColorSource, material.Color, playerColor);
            }
            foreach (var trail in trails)
                trail.SetPaint(trail.Definition.Paint);

            for (int index = 0; index < count; index++)
            {
                var update = paints[index];
                if (update.Target == 0)
                    frameColors[update.Index] = SaberShaders.ResolveColor(update.Paint.First.Source, update.Paint.First.Color, playerColor);
                else
                    foreach (var trail in trails)
                        if (trail.Index == update.Index)
                            trail.SetPaint(update.Paint);
            }
            for (int index = 0; index < parts.Count; index++)
            {
                if (frameColors[index] == appliedColors[index]) continue;
                SaberShaders.SetBaseColor(parts[index].Material, frameColors[index]);
                appliedColors[index] = frameColors[index];
            }

            Camera? camera = Camera.main;
            Vector3 bottom = Saber.saberBladeBottomPosForVisualEffects;
            Vector3 top = Saber.saberBladeTopPosForVisualEffects;
            if (!float.IsNaN(trailTime))
                foreach (var trail in trails)
                    trail.Update(bottom, top, trailTime, camera, frame);
            AppliedFrame = frame;
        }

        internal void ClearTrails()
        {
            foreach (var trail in trails) trail.Clear();
        }

        internal void Show()
        {
            if (shown) return;
            SyncPlayerColor();
            stockTrail = StockTrailAppearance.Apply(Model, Saber, chosenStockTrail);
            stockTrail?.SyncColor(playerColor);
            shown = true;
            foreach (var renderer in standardRenderers)
                if (renderer != null) renderer.forceRenderingOff = true;

            root.SetActive(true);
            foreach (var trail in trails) trail.SetVisible(true);
        }

        internal void Hide()
        {
            if (root != null) root.SetActive(false);
            foreach (var trail in trails) trail.SetVisible(false);
            stockTrail?.Dispose();
            stockTrail = null;
            if (!shown) return;

            foreach (var renderer in standardRenderers)
                if (renderer != null) renderer.forceRenderingOff = false;
            shown = false;
        }

        public void Dispose()
        {
            Hide();
            foreach (var part in parts) part.Dispose();
            foreach (var trail in trails) trail.Dispose();
            Object.Destroy(root);
        }
    }

    internal sealed class SaberPartVisual : IDisposable
    {
        private SaberPartVisual(string name, MeshKind kind, MeshRenderer renderer, Material material, Mesh mesh,
            MeshMaterial settings)
        {
            Name = name;
            Kind = kind;
            Renderer = renderer;
            Material = material;
            Mesh = mesh;
            Settings = settings;
        }

        internal string Name { get; }
        internal MeshKind Kind { get; }
        internal MeshRenderer Renderer { get; }
        internal Material Material { get; }
        internal Mesh Mesh { get; }
        internal MeshMaterial Settings { get; }

        internal static SaberPartVisual Create(GameObject root, string objectName, string name, MeshBuffer source,
            MeshMaterial settings, Color color, SaberShaders shaders)
        {
            var mesh = UnityMeshAdapter.Create(source);
            Material? material = null;
            GameObject? part = null;
            try
            {
                material = new Material(shaders.SurfaceShader()) { name = $"{objectName} material" };
                SaberShaders.Configure(material, settings);
                SaberShaders.SetBaseColor(material, color);
                part = new GameObject(objectName) { layer = root.layer };
                part.transform.SetParent(root.transform, false);
                part.AddComponent<MeshFilter>().sharedMesh = mesh;
                var renderer = part.AddComponent<MeshRenderer>();
                renderer.sharedMaterial = material;
                renderer.shadowCastingMode = ShadowCastingMode.Off;
                renderer.receiveShadows = false;
                return new SaberPartVisual(name, source.Info.Part, renderer, material, mesh, settings);
            }
            catch
            {
                Object.Destroy(part);
                Object.Destroy(material);
                Object.Destroy(mesh);
                throw;
            }
        }

        public void Dispose()
        {
            if (Renderer != null) Object.Destroy(Renderer.gameObject);
            Object.Destroy(Mesh);
            Object.Destroy(Material);
        }
    }
}
