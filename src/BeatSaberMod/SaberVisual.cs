using System;
using System.Collections.Generic;
using System.Linq;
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

        private readonly MeshRenderer[] standardRenderers;
        private readonly List<SaberPartVisual> parts;
        private readonly FrameColor[]? frameColors;
        private readonly uint?[]? lastFrameColors;
        private GameObject? root;
        private bool replaced;

        internal SaberVisual(SaberModelController model, Saber saber, Vector3 bottom, Vector3 top, Color playerColor,
            IReadOnlyList<SaberPart> meshes, FrameProgram? frameProgram, SaberSurfaceShader surfaceShader)
        {
            Model = model;
            Saber = saber;
            parts = new List<SaberPartVisual>(meshes.Count);
            if (frameProgram != null)
            {
                frameColors = frameProgram.CreateUpdateBuffer();
                lastFrameColors = new uint?[meshes.Count];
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

            try
            {
                root = new GameObject(ModelObjectName) { layer = standardRenderers[0].gameObject.layer };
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
                    SaberPartVisual part = CreatePart(root, objectName, mesh, playerColor, surfaceShader);
                    parts.Add(part);
                    if (primaryBlade)
                        Renderer = part.Renderer;
                    if (primaryGrip)
                        HandleRenderer = part.Renderer;
                }
                if (Renderer == null)
                    throw new InvalidOperationException("The script did not produce a blade mesh.");
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal SaberModelController Model { get; }
        internal Saber Saber { get; }
        internal MeshRenderer Renderer { get; }
        internal MeshRenderer? HandleRenderer { get; }
        // Part order matches the native mesh indices.
        internal IReadOnlyList<SaberPartVisual> Parts => parts;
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
            SaberSurfaceShader surfaceShader)
        {
            BladeMaterial settings = part.Material;
            bool usePlayerColor = settings.ColorSource == BladeColorSource.PlayerColor;
            bool useDefaultAppearance = !part.Surface.HasValue && usePlayerColor && settings.Emission == 1f && !part.UsesFrameColor;
            Shader shader = part.Surface.HasValue ? surfaceShader.Load()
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
                    SaberSurfaceShader.Configure(material, surface);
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
                FrameColor update = frameColors[index];
                uint colorSrgb = update.ColorSrgb;
                if (update.MeshIndex >= parts.Count || colorSrgb > 0x00FFFFFF)
                    throw new InvalidOperationException("Native EvaluateFrame returned an invalid mesh color.");

                int meshIndex = (int)update.MeshIndex;
                SaberPartVisual part = parts[meshIndex];
                if (!part.UsesFrameColor)
                    throw new InvalidOperationException("Native EvaluateFrame targeted an unexpected mesh.");
                if (lastFrameColors[meshIndex] == colorSrgb)
                    continue;

                Color color = SaberSurfaceShader.ColorFromSrgb(colorSrgb);
                part.Material.color = ApplyEmission(color, part.Emission, usePlayerColor: false);
                lastFrameColors[meshIndex] = colorSrgb;
            }
        }

        private static Color ApplyEmission(Color color, float emission, bool usePlayerColor)
        {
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

        internal void Show()
        {
            replaced = true;
            foreach (var renderer in standardRenderers)
            {
                if (renderer)
                    renderer.forceRenderingOff = true;
            }

            root!.SetActive(true);
        }

        internal void Hide()
        {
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
