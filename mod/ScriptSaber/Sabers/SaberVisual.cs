using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using Object = UnityEngine.Object;

namespace ScriptSaber.Sabers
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
        private EvaluatedPaint[] paints = new EvaluatedPaint[AbiConstants.MAX_FRAME_STEPS];
        private Camera? trailCamera;
        internal SaberParticleVisual? Particles { get; set; }
        internal int Layer => root.layer;

        internal static TrailFrame PoseAt(Vector3 bottom, Quaternion rotation, float time) => new TrailFrame
        {
            Time = time,
            BottomX = bottom.x, BottomY = bottom.y, BottomZ = bottom.z,
            RotationX = rotation.x, RotationY = rotation.y, RotationZ = rotation.z, RotationW = rotation.w,
        };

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
            root.transform.localPosition = bladePose.position;
            root.transform.localRotation = bladePose.rotation;
            try
            {
                for (uint index = 0; index < info.MeshCount; index++)
                {
                    var mesh = runtime.Mesh(hand, index, content);
                    if (mesh.Info.IndexCount == 0) continue;
                    var settings = runtime.Material(hand, index, content);
                    string name = runtime.Name(hand, AbiConstants.PAINT_MESH, index, content);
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
                SaberTrailVisual.Scratch? scratch = null;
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
                    trails.Add(new SaberTrailVisual(runtime, content, hand, index, runtime.Name(hand, AbiConstants.PAINT_TRAIL, index, content),
                        trail, playerColor, layer, shaders, scratch ??= new SaberTrailVisual.Scratch()));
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
        internal virtual bool IsAlive
        {
            get
            {
                if (root == null) return false;
                foreach (var part in parts)
                    if (part.Renderer == null) return false;
                return true;
            }
        }

        internal Camera? TrailCamera
        {
            get
            {
                if (trailCamera == null || !trailCamera.isActiveAndEnabled) trailCamera = Camera.main;
                return trailCamera;
            }
        }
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
            {
                Particles?.Clear();
                return;
            }

            Status status = Runtime.Evaluate(frame, ref paints, content, out int count);
            FrameSample? trailFrame = frame;
            if (content == ContentKind.Preview && status == Status.InvalidSource)
            {
                // A draft's frame program can fail at the current speed. Keep its static preview visible.
                count = 0;
                trailFrame = null;
            }
            else RuntimeSession.Check(status, nameof(Runtime.Evaluate));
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

            Camera? camera = TrailCamera;
            if (!float.IsNaN(trailTime))
            {
                // Match the observed blade axis while retaining the model's roll.
                Vector3 axis = top - bottom;
                Quaternion model = root.transform.rotation;
                bool valid = axis.sqrMagnitude > 1e-8f && !float.IsInfinity(axis.sqrMagnitude);
                Quaternion rotation = valid
                    ? Quaternion.FromToRotation(model * Vector3.forward, axis) * model
                    : default;
                foreach (var trail in trails)
                    trail.Update(bottom, rotation, trailTime, camera, trailFrame);
                if (camera != null && valid)
                    Particles?.Update(Runtime, content, HandIndex, PoseAt(bottom, rotation,
                        content == ContentKind.Active ? (float)frame.Time : trailTime),
                        camera, frame.Speed, playerColor);
                else Particles?.Clear();
            }
            else Particles?.Clear();
            AppliedFrame = frame;
        }

        internal void ClearTrails()
        {
            Particles?.Clear();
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
            Particles?.Clear();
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
}
