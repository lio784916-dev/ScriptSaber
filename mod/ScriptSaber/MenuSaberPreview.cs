using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.XR;
using VRUIControls;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber
{
    internal sealed class MenuSaberPreview : MonoBehaviour
    {
        private const string PreviewName = "ScriptSaber menu saber";
        private static readonly string[] StockParts = { "Glowing", "Normal", "FakeGlow0", "FakeGlow1" };

        private readonly List<MeshRenderer> hiddenRenderers = new List<MeshRenderer>();
        private readonly List<Mesh> meshes = new List<Mesh>();
        private readonly List<Material> materials = new List<Material>();
        private SaberShaders? shaders;
        private Logger? logger;
        private SaberOptions? selection;
        private double[] values = Array.Empty<double>();
        private bool dirty;
        private VRPointer? pointer;
        private VRController? controller;
        private GameObject? root;

        internal void Initialize(SaberShaders saberShaders, Logger log)
        {
            shaders = saberShaders;
            logger = log;
        }

        internal void Select(SaberOptions? options, double[] parameterValues)
        {
            selection = options;
            values = parameterValues;
            dirty = true;
        }

        private void OnEnable()
        {
            dirty = true;
        }

        private void LateUpdate()
        {
            if (shaders == null || selection == null)
            {
                if (controller != null || root != null)
                    Clear();
                return;
            }

            if (pointer == null || !pointer.isActiveAndEnabled)
                pointer = FindObjectOfType<VRPointer>();
            VRController? selected = pointer != null && pointer.isActiveAndEnabled ? pointer.lastSelectedVrController : null;
            if (selected == null || !selected.active || selected.viewAnchorTransform == null)
            {
                if (controller != null || root != null)
                    Clear();
                return;
            }
            if (!dirty && controller == selected)
                return;

            dirty = false;
            Clear();
            controller = selected;
            try
            {
                Build(selection, selected, shaders);
            }
            catch (Exception error)
            {
                Clear();
                controller = selected;
                logger?.Warn($"ScriptSaber could not show {selection.FileName} on the menu pointer. {error.Message}");
            }
        }

        private void Build(SaberOptions options, VRController target, SaberShaders saberShaders)
        {
            Transform anchor = target.viewAnchorTransform;
            MeshRenderer? handle = anchor.Find("Normal")?.GetComponent<MeshRenderer>();
            if (handle == null)
                return;

            SaberDefinitionBuffer definition = options.Definition;
            if (!values.SequenceEqual(options.Values))
            {
                definition = new SaberDefinitionBuffer();
                if (definition.Open(options.Source, values) is SourceDiagnostic invalid)
                    throw new SaberSourceException(invalid);
            }

            IReadOnlyList<NamedMesh> parts = definition.BuildMeshes();
            var frameColors = new uint?[parts.Count];
            if (definition.ReadFrameProgram() is FrameProgram program)
            {
                FrameUpdate[] updates = program.CreateUpdateBuffer();
                int count = program.Evaluate(0f, updates);
                for (int index = 0; index < count; index++)
                {
                    FrameUpdate update = updates[index];
                    if (update.TargetKind == 0)
                        frameColors[checked((int)update.TargetIndex)] = update.Color0;
                }
            }

            root = new GameObject(PreviewName) { layer = handle.gameObject.layer };
            root.SetActive(false);
            root.transform.SetParent(anchor, false);

            Color playerColor = PlayerColor(target.node == XRNode.LeftHand);
            for (int index = 0; index < parts.Count; index++)
            {
                NamedMesh part = parts[index];
                Mesh mesh = UnityMeshAdapter.Create(part.Mesh);
                meshes.Add(mesh);
                uint? frameColor = frameColors[index];
                var saberPart = new SaberPart(part.Name, part.Kind, mesh, part.Material, part.Surface, frameColor.HasValue);
                SaberPartVisual visual = SaberVisual.CreatePart(root, part.Name, saberPart, playerColor, saberShaders);
                materials.Add(visual.Material);
                if (frameColor is uint color)
                {
                    visual.Material.color = SaberVisual.ApplyEmission(
                        SaberShaders.ColorFromSrgb(color), visual.Emission, usePlayerColor: false);
                }
            }

            // The laser and its depth renderer are separate children of MenuHandle.
            foreach (string partName in StockParts)
            {
                MeshRenderer? renderer = anchor.Find(partName)?.GetComponent<MeshRenderer>();
                if (renderer != null && !renderer.forceRenderingOff)
                {
                    renderer.forceRenderingOff = true;
                    hiddenRenderers.Add(renderer);
                }
            }
            root.SetActive(true);
        }

        private static Color PlayerColor(bool leftHand)
        {
            PlayerDataModel? model = FindObjectOfType<PlayerDataModel>();
            ColorScheme? scheme = model != null ? model.playerData?.colorSchemesSettings.GetOverrideColorScheme() : null;
            if (scheme != null)
                return leftHand ? scheme.saberAColor : scheme.saberBColor;
            return leftHand ? new Color32(255, 50, 65, 255) : new Color32(45, 127, 255, 255);
        }

        private void OnDisable()
        {
            Clear();
            pointer = null;
        }

        private void Clear()
        {
            if (root != null)
            {
                root.SetActive(false);
                Destroy(root);
                root = null;
            }

            foreach (MeshRenderer renderer in hiddenRenderers)
            {
                if (renderer != null)
                    renderer.forceRenderingOff = false;
            }
            hiddenRenderers.Clear();

            foreach (Material material in materials)
                Destroy(material);
            materials.Clear();
            foreach (Mesh mesh in meshes)
                Destroy(mesh);
            meshes.Clear();
            controller = null;
        }
    }
}
