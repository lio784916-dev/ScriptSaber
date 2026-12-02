using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using ScriptSaber.Interop;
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
        private static readonly FieldInfo? SaberTrailField = typeof(SaberModelController)
            .GetField("_saberTrail", BindingFlags.Instance | BindingFlags.NonPublic);

        private readonly MeshRenderer[] standardRenderers;
        private readonly List<SaberPartVisual> parts;
        private readonly List<SaberTrailVisual> trails = new List<SaberTrailVisual>();
        private readonly bool keepStockTrail;
        private readonly FrameUpdate[]? frameColors;
        private readonly uint?[]? lastFrameColors;
        private readonly uint?[]? lastTrailColors;
        private readonly int[]? trailTargets;
        private GameObject? root;
        private Behaviour? stockTrail;
        private bool stockTrailWasEnabled;
        private bool replaced;

        internal SaberVisual(SaberModelController model, Saber saber, Vector3 bottom, Vector3 top, Color playerColor,
            IReadOnlyList<SaberPart> meshes, IReadOnlyList<TrailDefinition> trailDefinitions,
            FrameProgram? frameProgram, SaberShaders shaders)
        {
            Model = model;
            Saber = saber;
            HandIndex = saber.saberType == SaberType.SaberA ? 0 : 1;
            parts = new List<SaberPartVisual>(meshes.Count);
            if (frameProgram != null)
            {
                frameColors = frameProgram.CreateUpdateBuffer();
                lastFrameColors = new uint?[meshes.Count];
                lastTrailColors = new uint?[trailDefinitions.Count(trail => trail.Kind != TrailKind.Stock)];
                trailTargets = new int[trailDefinitions.Count];
                int trailIndex = 0;
                for (int index = 0; index < trailDefinitions.Count; index++)
                {
                    trailTargets[index] = trailDefinitions[index].Kind == TrailKind.Stock ? -1 : trailIndex++;
                }
            }
            standardRenderers = model.GetComponentsInChildren<MeshRenderer>(true)
                .Where(renderer => !renderer.forceRenderingOff && !IsReplacementRenderer(renderer))
                .ToArray();
            if (standardRenderers.Length == 0)
                throw new InvalidOperationException("The standard saber has no mesh renderers to replace.");

            Vector3 origin = model.transform.InverseTransformPoint(bottom);
            Vector3 direction = model.transform.InverseTransformPoint(top) - origin;
            if (!(direction.sqrMagnitude > 0.0001f))
                throw new InvalidOperationException("The standard saber has no usable blade axis.");

            int layer = standardRenderers[0].gameObject.layer;
            keepStockTrail = trailDefinitions.Any(trail => trail.Kind == TrailKind.Stock);
            try
            {
                root = new GameObject(ModelObjectName) { layer = layer };
                root.SetActive(false);
                root.transform.SetParent(model.transform, false);
                root.transform.localPosition = origin;
                root.transform.localRotation = Quaternion.FromToRotation(Vector3.forward, direction);

                foreach (var mesh in meshes)
                {
                    bool primaryBlade = mesh.Kind == MeshKind.Blade && Renderer == null;
                    bool primaryGrip = mesh.Kind == MeshKind.Grip && HandleRenderer == null;
                    string objectName = primaryBlade ? BladeObjectName : primaryGrip ? HandleObjectName
                        : $"ScriptSaber mesh {mesh.Name}";
                    SaberPartVisual part = CreatePart(root, objectName, mesh, playerColor, shaders);
                    parts.Add(part);
                    if (primaryBlade)
                        Renderer = part.Renderer;
                    if (primaryGrip)
                        HandleRenderer = part.Renderer;
                }
                if (Renderer == null)
                    throw new InvalidOperationException("The script did not produce a blade mesh.");
                foreach (var trail in trailDefinitions.Where(trail => trail.Kind != TrailKind.Stock))
                    trails.Add(new SaberTrailVisual(trail, playerColor, layer, shaders));
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal SaberModelController Model { get; }
        internal Saber Saber { get; }
        internal int HandIndex { get; }
        internal MeshRenderer Renderer { get; }
        internal MeshRenderer? HandleRenderer { get; }
        // Part order matches the native mesh indices.
        internal IReadOnlyList<SaberPartVisual> Parts => parts;
        internal IReadOnlyList<SaberTrailVisual> Trails => trails;
        internal bool StandardRenderersHidden => replaced
            && standardRenderers.Any(renderer => renderer != null)
            && standardRenderers.All(renderer => renderer == null || renderer.forceRenderingOff);
        internal bool IsAlive
        {
            get
            {
                if (Model == null || root == null)
                    return false;

                foreach (var part in parts)
                {
                    if (part.Renderer == null || part.Material == null)
                        return false;
                }
                return true;
            }
        }

        internal static bool IsReplacementRenderer(MeshRenderer renderer)
        {
            Transform parent = renderer.transform.parent;
            return parent != null && parent.name == ModelObjectName;
        }

        private static SaberPartVisual CreatePart(GameObject root, string name, SaberPart part, Color playerColor,
            SaberShaders shaders)
        {
            BladeMaterial settings = part.Material;
            bool usePlayerColor = settings.ColorSource == BladeColorSource.PlayerColor;
            bool useDefaultAppearance = !part.Surface.HasValue && usePlayerColor && settings.Emission == 1f && !part.UsesFrameColor;
            Shader shader = part.Surface.HasValue ? shaders.SurfaceShader()
                : Shader.Find(useDefaultAppearance ? "Unlit/Color" : "Hidden/Internal-Colored");
            if (useDefaultAppearance && (!shader || !shader.isSupported))
                shader = Shader.Find("Sprites/Default");
            if (!shader || !shader.isSupported)
                throw new InvalidOperationException($"No supported shader for {name} is loaded.");

            Color color = usePlayerColor ? playerColor : (Color)new Color32(settings.Red, settings.Green, settings.Blue, 255);
            var material = new Material(shader);
            GameObject? partObject = null;
            try
            {
                material.color = ApplyEmission(color, settings.Emission, usePlayerColor);
                material.name = $"{name} material";
                if (part.Surface is MeshSurface surface)
                    SaberShaders.Configure(material, surface);
                else if (!useDefaultAppearance)
                {
                    material.SetInt("_SrcBlend", (int)BlendMode.One);
                    material.SetInt("_DstBlend", (int)BlendMode.Zero);
                    material.SetInt("_ZWrite", 1);
                    material.SetInt("_Cull", (int)CullMode.Back);
                    material.SetOverrideTag("RenderType", "Opaque");
                    material.renderQueue = (int)RenderQueue.Geometry;
                }

                partObject = new GameObject(name);
                partObject.transform.SetParent(root.transform, false);
                partObject.layer = root.layer;
                partObject.AddComponent<MeshFilter>().sharedMesh = part.Mesh;
                var renderer = partObject.AddComponent<MeshRenderer>();
                renderer.sharedMaterial = material;
                renderer.shadowCastingMode = ShadowCastingMode.Off;
                renderer.receiveShadows = false;
                return new SaberPartVisual(part.Name, part.Kind, renderer, material, settings.Emission, part.UsesFrameColor);
            }
            catch
            {
                Object.Destroy(partObject);
                Object.Destroy(material);
                throw;
            }
        }

        internal void UpdateFrameColors(FrameProgram program, float speed)
        {
            if (!replaced || root == null || !root.activeInHierarchy || frameColors == null || lastFrameColors == null)
                return;

            int updateCount = program.Evaluate(speed, frameColors);
            for (int index = 0; index < updateCount; index++)
            {
                FrameUpdate update = frameColors[index];
                if (update.ColorKind == 0 && update.Color0 > 0x00FFFFFF)
                    throw new InvalidOperationException("Native EvaluateFrame returned an invalid color.");

                if (update.TargetKind == 0)
                {
                    if (update.TargetIndex >= parts.Count || update.ColorKind != 0)
                        throw new InvalidOperationException("Native EvaluateFrame targeted an unknown mesh.");
                    int meshIndex = (int)update.TargetIndex;
                    SaberPartVisual part = parts[meshIndex];
                    if (!part.UsesFrameColor)
                        throw new InvalidOperationException("Native EvaluateFrame targeted an unexpected mesh.");
                    if (lastFrameColors[meshIndex] == update.Color0)
                        continue;

                    Color color = SaberShaders.ColorFromSrgb(update.Color0);
                    part.Material.color = ApplyEmission(color, part.Emission, usePlayerColor: false);
                    lastFrameColors[meshIndex] = update.Color0;
                }
                else if (update.TargetKind == 1)
                {
                    if (trailTargets == null || lastTrailColors == null
                        || update.TargetIndex >= trailTargets.Length)
                        throw new InvalidOperationException("Native EvaluateFrame targeted an unknown trail.");
                    int trailIndex = trailTargets[update.TargetIndex];
                    if (trailIndex < 0 || trailIndex >= trails.Count)
                        throw new InvalidOperationException("Native EvaluateFrame targeted an unexpected trail.");
                    if (update.ColorKind == 0)
                    {
                        if (lastTrailColors[trailIndex] == update.Color0)
                            continue;
                        trails[trailIndex].SetFrameColor(update.Color0);
                        lastTrailColors[trailIndex] = update.Color0;
                    }
                    else if (update.ColorKind == 1 && update.StopCount >= 2 && update.StopCount <= 4)
                    {
                        trails[trailIndex].SetFrameGradient(GradientStops(update));
                        lastTrailColors[trailIndex] = null;
                    }
                    else
                    {
                        throw new InvalidOperationException("Native EvaluateFrame returned an invalid trail gradient.");
                    }
                }
                else
                {
                    throw new InvalidOperationException("Native EvaluateFrame returned an unknown target kind.");
                }
            }
        }

        internal static Color ApplyEmission(Color color, float emission, bool usePlayerColor)        {
            if (emission != 1f)
            {
                // Unity converts this shader's sRGB color property to linear when uploading it in Linear mode.
                color = QualitySettings.activeColorSpace == ColorSpace.Linear
                    ? (color.linear * emission).gamma
                    : color * emission;
            }
            // Beat Saber uses the framebuffer alpha for bloom. Each part is drawn opaquely.
            color.a = usePlayerColor ? Mathf.Clamp01(emission) : 0f;
            return color;
        }

        private static NativeMethods.TrailGradientStop[] GradientStops(FrameUpdate update)
        {
            var stops = new NativeMethods.TrailGradientStop[update.StopCount];
            uint[] colors = { update.Color0, update.Color1, update.Color2, update.Color3 };
            float[] positions = { update.Position0, update.Position1, update.Position2, update.Position3 };
            for (int index = 0; index < stops.Length; index++)
            {
                if (colors[index] > 0x01000000
                    || (colors[index] > 0x00FFFFFF && colors[index] != 0x01000000)
                    || !(positions[index] >= 0f && positions[index] <= 1f))
                    throw new InvalidOperationException("Native EvaluateFrame returned an invalid trail gradient.");
                stops[index] = new NativeMethods.TrailGradientStop
                {
                    Position = positions[index],
                    ColorSrgb = colors[index],
                };
            }
            return stops;
        }

        internal void UpdateTrails()
        {
            if (!replaced || root == null || !root.activeInHierarchy || trails.Count == 0)
                return;

            Camera? camera = Camera.main;
            Vector3 bottom = Saber.saberBladeBottomPosForVisualEffects;
            Vector3 top = Saber.saberBladeTopPosForVisualEffects;
            float time = Time.time;
            foreach (var trail in trails)
                trail.Update(bottom, top, time, camera);
        }

        internal void Show()
        {
            replaced = true;
            foreach (var renderer in standardRenderers)
            {
                if (renderer)
                    renderer.forceRenderingOff = true;
            }

            root!.SetActive(true);
            foreach (var trail in trails)
                trail.SetVisible(true);
            if (!keepStockTrail)
            {
                if (stockTrail == null)
                {
                    stockTrail = SaberTrailField?.GetValue(Model) as Behaviour
                        ?? Model.GetComponentsInChildren<MonoBehaviour>(true).FirstOrDefault(
                            behaviour => behaviour != null && behaviour.GetType().Name == "SaberTrail");
                    if (stockTrail != null)
                        stockTrailWasEnabled = stockTrail.enabled;
                }
                if (stockTrail != null)
                    stockTrail.enabled = false;
            }
        }

        internal void Hide()
        {
            foreach (var trail in trails)
                trail.SetVisible(false);
            if (stockTrail != null)
            {
                stockTrail.enabled = stockTrailWasEnabled;
                stockTrail = null;
            }

            if (root)
                root!.SetActive(false);

            if (!replaced)
                return;

            foreach (var renderer in standardRenderers)
            {
                if (renderer)
                    renderer.forceRenderingOff = false;
            }

            replaced = false;
        }

        public void Dispose()
        {
            Hide();
            Object.Destroy(root);
            foreach (var part in parts)
                Object.Destroy(part.Material);
            foreach (var trail in trails)
                trail.Dispose();
            trails.Clear();
            root = null;
            parts.Clear();
        }
    }

    internal readonly struct SaberPart
    {
        internal SaberPart(string name, MeshKind kind, Mesh mesh, BladeMaterial material, MeshSurface? surface, bool usesFrameColor)
        {
            Name = name;
            Kind = kind;
            Mesh = mesh;
            Material = material;
            Surface = surface;
            UsesFrameColor = usesFrameColor;
        }

        internal string Name { get; }
        internal MeshKind Kind { get; }
        internal Mesh Mesh { get; }
        internal BladeMaterial Material { get; }
        internal MeshSurface? Surface { get; }
        internal bool UsesFrameColor { get; }
    }

    internal readonly struct SaberPartVisual
    {
        internal SaberPartVisual(string name, MeshKind kind, MeshRenderer renderer, Material material, float emission, bool usesFrameColor)
        {
            Name = name;
            Kind = kind;
            Renderer = renderer;
            Material = material;
            Emission = emission;
            UsesFrameColor = usesFrameColor;
        }

        internal string Name { get; }
        internal MeshKind Kind { get; }
        internal MeshRenderer Renderer { get; }
        internal Material Material { get; }
        internal float Emission { get; }
        internal bool UsesFrameColor { get; }
    }
}
