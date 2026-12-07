using System;
using System.Collections.Generic;
using System.Linq;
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

        private readonly MeshRenderer[] standardRenderers;
        private readonly List<StockMesh> stockMeshes = new List<StockMesh>();
        private readonly List<SaberPartVisual> parts = new List<SaberPartVisual>();
        private readonly List<SaberTrailVisual> trails = new List<SaberTrailVisual>();
        private readonly TrailInfo? chosenStockTrail;
        private readonly SaberInfo info;
        private readonly Color playerColor;
        private readonly GameObject root;
        private readonly Color[] frameColors;
        private readonly Color[] appliedColors;
        private EvaluatedPaint[] paints = Array.Empty<EvaluatedPaint>();
        private StockTrailAppearance? stockTrail;
        private bool shown;

        internal SaberVisual(SaberModelController model, Saber saber, Vector3 bottom, Vector3 top, Color playerColor,
            RuntimeSession runtime, SaberShaders shaders)
        {
            Model = model;
            Saber = saber;
            Runtime = runtime;
            this.playerColor = playerColor;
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
                if (info.StockBody != 0 && (info.StockLength != 1f || info.StockThickness != 1f))
                    foreach (var renderer in standardRenderers)
                        stockMeshes.Add(new StockMesh(renderer.GetComponent<MeshFilter>(), root.transform,
                            new Vector3(info.StockThickness, info.StockThickness, info.StockLength)));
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
        internal MeshRenderer? Renderer { get; }
        internal MeshRenderer? HandleRenderer { get; }
        internal IReadOnlyList<SaberPartVisual> Parts => parts;
        internal IReadOnlyList<SaberTrailVisual> Trails => trails;
        internal bool StandardRenderersHidden => shown && info.StockBody == 0
            && standardRenderers.All(renderer => renderer == null || renderer.forceRenderingOff);
        internal bool IsAlive => Model != null && root != null && parts.All(part => part.Renderer != null);
        internal FrameSample? AppliedFrame { get; private set; }

        internal static bool IsReplacementRenderer(MeshRenderer renderer) => renderer.transform.parent?.name == ModelObjectName;

        internal void Update(FrameSample frame, float trailTime)
        {
            if (!shown || !root.activeInHierarchy)
                return;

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
            stockTrail = StockTrailAppearance.Apply(Model, Saber, chosenStockTrail);
            shown = true;
            if (info.StockBody == 0)
            {
                foreach (var renderer in standardRenderers)
                    if (renderer != null) renderer.forceRenderingOff = true;
            }
            else
            {
                foreach (var stock in stockMeshes) stock.Apply();
            }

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
                if (info.StockBody == 0 && renderer != null) renderer.forceRenderingOff = false;
            foreach (var stock in stockMeshes) stock.Restore();
            shown = false;
        }

        public void Dispose()
        {
            Hide();
            foreach (var part in parts) part.Dispose();
            foreach (var trail in trails) trail.Dispose();
            foreach (var stock in stockMeshes) stock.Dispose();
            Object.Destroy(root);
        }

        private sealed class StockMesh : IDisposable
        {
            private readonly MeshFilter filter;
            private readonly Mesh original;
            private readonly Mesh adjusted;

            internal StockMesh(MeshFilter filter, Transform basis, Vector3 scale)
            {
                this.filter = filter;
                original = filter.sharedMesh;
                adjusted = Object.Instantiate(original);
                try
                {
                    Vector3[] vertices = adjusted.vertices;
                    Vector3[] normals = adjusted.normals;
                    Matrix4x4 toBlade = basis.worldToLocalMatrix * filter.transform.localToWorldMatrix;
                    Matrix4x4 scaleAroundBlade = toBlade.inverse * Matrix4x4.Scale(scale) * toBlade;
                    Matrix4x4 normalTransform = scaleAroundBlade.inverse.transpose;
                    for (int index = 0; index < vertices.Length; index++)
                        vertices[index] = scaleAroundBlade.MultiplyPoint3x4(vertices[index]);
                    for (int index = 0; index < normals.Length; index++)
                        normals[index] = normalTransform.MultiplyVector(normals[index]).normalized;
                    adjusted.vertices = vertices;
                    adjusted.normals = normals;
                    adjusted.RecalculateBounds();
                }
                catch
                {
                    Object.Destroy(adjusted);
                    throw;
                }
            }

            internal void Apply() { if (filter != null) filter.sharedMesh = adjusted; }
            internal void Restore() { if (filter != null && filter.sharedMesh == adjusted) filter.sharedMesh = original; }
            public void Dispose() => Object.Destroy(adjusted);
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
