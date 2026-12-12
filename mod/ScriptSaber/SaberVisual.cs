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
    internal class SaberVisual : IDisposable
    {
        internal const string BladeObjectName = "ScriptSaber blade";
        internal const string HandleObjectName = "ScriptSaber handle";
        private const string ModelObjectName = "ScriptSaber model";
        private readonly Renderer[] standardRenderers;
        private readonly List<SaberPartVisual> parts = new List<SaberPartVisual>();
        private readonly List<SaberTrailVisual> trails = new List<SaberTrailVisual>();
        private readonly ContentKind content;
        private Color playerColor;
        private readonly GameObject root;
        private readonly Color[] frameColors;
        private readonly Color[] appliedColors;
        private EvaluatedPaint[] paints = Array.Empty<EvaluatedPaint>();

        internal SaberVisual(Transform parent, Pose bladePose, Renderer[] standardRenderers, int layer,
            Color playerColor, RuntimeSession runtime, ContentKind content, uint hand, SaberShaders shaders)
        {
            Runtime = runtime;
            this.content = content;
            this.playerColor = playerColor;
            this.standardRenderers = standardRenderers;
            HandIndex = hand;
            SaberInfo info = runtime.Saber(hand, content);
            frameColors = new Color[info.MeshCount];
            appliedColors = new Color[info.MeshCount];

            root = new GameObject(ModelObjectName) { layer = layer };
            root.SetActive(false);
            root.transform.SetParent(parent, false);
            root.transform.SetLocalPositionAndRotation(bladePose.position, bladePose.rotation);
            try
            {
                for (uint index = 0; index < info.MeshCount; index++)
                {
                    var mesh = runtime.Mesh(hand, index, content);
                    var settings = runtime.Material(hand, index, content);
                    string name = runtime.Name(hand, 0, index, content);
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
                    var trail = runtime.Trail(hand, index, content);
                    if (trail.Visible == 0)
                        continue;
                    if (trail.Kind == TrailKind.Stock)
                    {
                        StockTrail ??= trail;
                        continue;
                    }
                    trails.Add(new SaberTrailVisual(runtime, content, hand, index, runtime.Name(hand, 1, index, content),
                        trail, playerColor, layer, shaders));
                }
            }
            catch
            {
                DestroyVisuals();
                throw;
            }
        }

        internal RuntimeSession Runtime { get; }
        internal uint HandIndex { get; }
        internal Color PlayerColor => playerColor;
        internal TrailInfo? StockTrail { get; }
        protected bool Shown { get; private set; }
        internal MeshRenderer? Renderer { get; }
        internal MeshRenderer? HandleRenderer { get; }
        internal IReadOnlyList<SaberPartVisual> Parts => parts;
        internal IReadOnlyList<SaberTrailVisual> Trails => trails;
        internal bool StandardRenderersHidden => Shown
            && standardRenderers.All(renderer => renderer == null || renderer.forceRenderingOff);
        internal virtual bool IsAlive => root != null && parts.All(part => part.Renderer != null);
        internal FrameSample? AppliedFrame { get; private set; }

        internal static bool IsReplacementRenderer(MeshRenderer renderer) => renderer.transform.parent?.name == ModelObjectName;

        internal void SetWorldPose(Transform anchor) =>
            root.transform.SetPositionAndRotation(anchor.position, anchor.rotation);

        internal void ApplyPlayerColor(Color color)
        {
            if (playerColor == color) return;
            playerColor = color;
            foreach (var trail in trails)
                trail.SetPlayerColor(color);
            for (int index = 0; index < parts.Count; index++)
            {
                var material = parts[index].Settings;
                if (material.ColorSource != BladeColorSource.PlayerColor) continue;
                if (appliedColors[index] == color) continue;
                SaberShaders.SetBaseColor(parts[index].Material, color);
                appliedColors[index] = color;
            }
        }

        internal void Update(FrameSample frame, float trailTime, Vector3 bottom, Vector3 top)
        {
            if (!Shown || !root.activeInHierarchy)
                return;

            Status status = Runtime.Evaluate(frame, ref paints, content, out int count);
            FrameSample? trailFrame = frame;
            if (content == ContentKind.Preview && status == Status.InvalidSource)
            {
                // A draft's frame program can fail at the current speed. Keep its static preview visible.
                count = 0;
                trailFrame = null;
            }
            else RuntimeSession.Check(status);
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
                if (update.Target == AbiConstants.PAINT_MESH)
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
            if (!float.IsNaN(trailTime))
                foreach (var trail in trails)
                    trail.Update(bottom, top, trailTime, camera, trailFrame);
            AppliedFrame = frame;
        }

        internal void ClearTrails()
        {
            foreach (var trail in trails) trail.Clear();
        }

        internal virtual void Show()
        {
            if (Shown) return;
            Shown = true;
            foreach (var renderer in standardRenderers)
                if (renderer != null) renderer.forceRenderingOff = true;

            root.SetActive(true);
            foreach (var trail in trails) trail.SetVisible(true);
        }

        internal virtual void Hide()
        {
            if (root != null) root.SetActive(false);
            foreach (var trail in trails) trail.SetVisible(false);
            if (!Shown) return;

            foreach (var renderer in standardRenderers)
                if (renderer != null) renderer.forceRenderingOff = false;
            Shown = false;
        }

        public void Dispose()
        {
            Hide();
            DestroyVisuals();
        }

        private void DestroyVisuals()
        {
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
                material = shaders.CreateSurfaceMaterial();
                material.name = $"{objectName} material";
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
