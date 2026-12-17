using System;
using System.Collections.Generic;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using ScriptSaber.Sabers;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.Rendering;

namespace ScriptSaber.Viewer
{
    internal sealed class ViewerPanel : MonoBehaviour, IPointerDownHandler, IPointerUpHandler,
        IPointerExitHandler, IDragHandler, IInitializePotentialDragHandler, IScrollHandler
    {
        private const float GridClearanceMetres = 0.015f;
        private static readonly Quaternion UprightModel =
            Quaternion.Inverse(Quaternion.LookRotation(Vector3.right, Vector3.forward));
        internal readonly ViewerSurface Surface = new ViewerSurface();
        private readonly List<Material> materials = new List<Material>();
        private readonly List<(SaberPartVisual visual, MeshBuffer source, UnityMeshAdapter writer)> exhibitParts =
            new List<(SaberPartVisual, MeshBuffer, UnityMeshAdapter)>();
        private SaberParticleVisual? exhibitParticles;
        private readonly List<PreviewRibbon> exhibitTrails = new List<PreviewRibbon>();
        private ViewerSession session = null!;
        private SaberShaders shaders = null!;
        private RectTransform bounds = null!;
        private GameObject drawRoot = null!, exhibit = null!;
        private PreviewGridVisual? exhibitGrid;
        private PreviewMaterialVisual? materialPreview;
        private PreviewGridLine[] gridLines = Array.Empty<PreviewGridLine>();
        private Mesh mesh = null!;
        private MeshRenderer renderer = null!;
        private CanvasGroup? menuGroup;
        private Vector2 logicalSize;
        private Rect renderedBounds;
        private PreviewScene modelScene;
        private uint meshGeneration, sceneGeneration;
        private bool layoutReady, viewportSet, pressed, hovered;
        private Vector2 last;
        private (int Frame, Vector2 Point, Vector2 Axis) stick = (-1, Vector2.zero, Vector2.zero);
        private string preedit = "";

        internal bool IsVisible => isActiveAndEnabled && (menuGroup == null || menuGroup.alpha > 0f);
        internal bool CanReceivePointer => IsVisible && layoutReady && session.Runtime != null
            && (menuGroup == null || menuGroup.interactable && menuGroup.blocksRaycasts);
        internal RuntimeSession Runtime => session.Runtime!;
        internal RectTransform Bounds => bounds;
        internal bool IsSoloTab { get; private set; }
        internal Pane TargetPane { get; private set; }
        internal bool ReadsStick => TargetPane == Pane.Main;

        internal void Initialize(ViewerSession owner, SaberShaders assets, RectTransform viewport, CanvasGroup? group,
            Pane pane, bool isSoloTab)
        {
            session = owner;
            shaders = assets;
            bounds = viewport;
            menuGroup = group;
            TargetPane = pane;
            IsSoloTab = isSoloTab;
        }

        // Unity does not call OnDestroy for a panel that was never active.
        private void CreateVisuals()
        {
            drawRoot = new GameObject("ScriptSaber vector UI");
            drawRoot.transform.SetParent(transform, false);
            drawRoot.layer = gameObject.layer;
            mesh = new Mesh();
            mesh.name = "ScriptSaber vector UI";
            mesh.indexFormat = IndexFormat.UInt32;
            mesh.MarkDynamic();
            drawRoot.AddComponent<MeshFilter>().sharedMesh = mesh;
            renderer = drawRoot.AddComponent<MeshRenderer>();
            renderer.shadowCastingMode = ShadowCastingMode.Off;
            renderer.receiveShadows = false;
            drawRoot.SetActive(false);

            if (TargetPane == Pane.Main)
            {
                exhibit = new GameObject("ScriptSaber world exhibit");
                exhibit.layer = gameObject.layer;
                UnityEngine.SceneManagement.SceneManager.MoveGameObjectToScene(exhibit, gameObject.scene);
                exhibit.SetActive(false);
            }
        }

        private readonly HMUI.CurvedCanvasSettingsHelper curvature = new HMUI.CurvedCanvasSettingsHelper();

        private bool AlignToCurve(RectTransform mount, HMUI.CurvedCanvasSettings? settings, Vector2 size, float forwardOffset)
        {
            if (size.x <= 0f || size.y <= 0f) return false;
            if (settings != null && settings.radius > 0f)
            {
                Transform root = settings.transform;
                float radius = settings.radius * root.lossyScale.x / mount.lossyScale.x;
                bounds.sizeDelta = size;
                SetRadius(radius);

                // HMUI bends the entire root canvas; each screen or tab sits partway along that arc.
                Vector3 center = root.InverseTransformPoint(mount.TransformPoint(mount.rect.center));
                float angle = center.x / settings.radius;
                Quaternion rotation = root.rotation * Quaternion.Euler(0f, angle * Mathf.Rad2Deg, 0f);
                Vector3 position = root.TransformPoint(new Vector3(
                    Mathf.Sin(angle) * settings.radius, center.y, Mathf.Cos(angle) * settings.radius - settings.radius));
                bounds.SetPositionAndRotation(position - rotation * Vector3.forward * (forwardOffset * root.lossyScale.x), rotation);
                return true;
            }
            if (IsSoloTab) return false;
            bounds.sizeDelta = size;
            bounds.localPosition = Vector3.zero;
            bounds.localRotation = Quaternion.identity;
            SetRadius(175f);
            return true;
        }

        internal bool PrepareLayout()
        {
            layoutReady = false;
            if (!IsVisible) return false;
            if (drawRoot == null) CreateVisuals();
            Canvas canvas = GetComponentInParent<Canvas>();
            if (canvas == null) return false;
            var mount = (RectTransform)bounds.parent;
            if (mount == null) return false;
            var settings = curvature.GetCurvedCanvasSettings(canvas);
            Vector2 nextLogicalSize = IsSoloTab ? new Vector2(840f, 480f)
                : TargetPane == Pane.Main ? new Vector2(960f, 600f)
                : new Vector2(Mathf.Max(1f, Mathf.Round(mount.rect.width * 8f)), 600f);
            if (logicalSize != nextLogicalSize)
            {
                logicalSize = nextLogicalSize;
                viewportSet = false;
            }
            Vector2 size;
            float forwardOffset;
            if (IsSoloTab)
            {
                float fit = Mathf.Min(mount.rect.width / logicalSize.x, mount.rect.height / logicalSize.y);
                if (fit <= 0f) return false;
                size = logicalSize * fit;
                forwardOffset = 0.1f;
            }
            else
            {
                size = mount.rect.size;
                forwardOffset = 0f;
            }
            if (!AlignToCurve(mount, settings, size, forwardOffset)) return false;
            Rect rect = bounds.rect;
            if (rect.width <= 0f || rect.height <= 0f) return false;
            if (rect != renderedBounds)
            {
                renderedBounds = rect;
                meshGeneration = sceneGeneration = 0;
            }
            return layoutReady = true;
        }

        private void SetRadius(float radius)
        {
            if (Mathf.Approximately(Surface.Radius, radius)) return;
            Surface.Radius = radius;
            meshGeneration = sceneGeneration = 0;
        }

        internal void PrepareFrame(RuntimeSession runtime, bool textFocused)
        {
            if (!viewportSet)
            {
                runtime.SetViewport(TargetPane, logicalSize.x, logicalSize.y);
                viewportSet = true;
            }
            if (ReadsStick && stick.Frame == Time.frameCount && CanReceivePointer)
            {
                Send(InputKind.RotationAxis, stick.Point, stick.Axis.x);
                Send(InputKind.ZoomAxis, stick.Point, stick.Axis.y);
            }
            if (TargetPane == Pane.Right && textFocused && CanReceivePointer)
                ForwardText();
        }

        internal void Draw(StepInfo step)
        {
            if (!layoutReady) return;
            uint generation = step.MeshGeneration(TargetPane);
            if (step.UiChanged(TargetPane) || meshGeneration != generation)
            {
                SetMesh();
                meshGeneration = generation;
            }
            drawRoot.SetActive(true);
            if (TargetPane == Pane.Main && ((step.Flags & StepFlags.Scene) != 0 || sceneGeneration != step.SceneGeneration))
            {
                SetPreview();
                sceneGeneration = step.SceneGeneration;
            }
            if (TargetPane == Pane.Main && exhibit.activeSelf) PositionExhibit(step.PreviewHandheld == 0);
        }

        private void SetMesh()
        {
            var data = Runtime.UiMesh(TargetPane);
            Surface.Populate(mesh, bounds.rect, logicalSize, data);
            var active = new Material[data.Batches.Length];
            for (int index = 0; index < data.Batches.Length; index++)
            {
                UiBatch batch = data.Batches[index];
                if (index == materials.Count)
                {
                    var material = new Material(shaders.UiShader()) { name = "ScriptSaber UI batch", renderQueue = 3200 + index };
                    material.SetFloat("_LinearOutput", QualitySettings.activeColorSpace == ColorSpace.Linear ? 1f : 0f);
                    materials.Add(material);
                }

                Material configured = materials[index];
                configured.SetVector("_ClipRect", new Vector4(batch.Left, batch.Top, batch.Right, batch.Bottom));
                configured.SetTexture("_Atlas", session.AtlasTexture(batch.AtlasPage));
                active[index] = configured;
            }
            renderer.sharedMaterials = active;
        }

        private void SetPreview()
        {
            RuntimeSession runtime = Runtime;
            PreviewScene scene = runtime.Preview();
            bool visible = scene.Visible != 0 && (scene.MeshCount != 0 || scene.TrailCount != 0);
            bool model = visible && scene.ModelScale > 0f;
            exhibit.SetActive(model);
            if (visible && !model)
            {
                materialPreview ??= new PreviewMaterialVisual(drawRoot.transform, shaders);
                materialPreview.Draw(runtime, scene, Surface, bounds.rect, logicalSize);
            }
            else materialPreview?.Hide();
            if (!model) return;

            modelScene = scene;
            if (scene.GridCount != 0)
            {
                exhibitGrid ??= new PreviewGridVisual(exhibit.transform, shaders);
                runtime.PreviewGrid(scene.GridCount, ref gridLines);
                exhibitGrid.Show(gridLines);
            }
            else exhibitGrid?.Hide();

            while (exhibitParts.Count > scene.MeshCount)
            {
                int lastPart = exhibitParts.Count - 1;
                exhibitParts[lastPart].visual.Dispose();
                exhibitParts.RemoveAt(lastPart);
            }
            while (exhibitTrails.Count > scene.TrailCount)
            {
                int lastTrail = exhibitTrails.Count - 1;
                exhibitTrails[lastTrail].Dispose();
                exhibitTrails.RemoveAt(lastTrail);
            }
            for (int index = 0; index < scene.MeshCount; index++)
            {
                var source = runtime.PreviewMesh((uint)index,
                    reuse: index < exhibitParts.Count ? exhibitParts[index].source : null);
                MeshMaterial material = runtime.PreviewMaterial((uint)index);
                Color color = SaberShaders.ColorFromSrgb(material.Color);
                if (index == exhibitParts.Count)
                {
                    string name = $"Preview part {index}";
                    var visual = SaberPartVisual.Create(exhibit, name, name, source, material, color, shaders);
                    visual.Mesh.MarkDynamic();
                    exhibitParts.Add((visual, source, new UnityMeshAdapter()));
                }
                else
                {
                    var (visual, _, writer) = exhibitParts[index];
                    writer.Populate(visual.Mesh, source);
                    SaberShaders.Configure(visual.Material, material);
                    SaberShaders.SetBaseColor(visual.Material, color);
                    exhibitParts[index] = (visual, source, writer);
                }
                var inverse = runtime.PreviewMeshInverse((uint)index);
                var matrix = Matrix4x4.identity;
                matrix.SetRow(0, new Vector4(inverse.M00, inverse.M01, inverse.M02, inverse.M03));
                matrix.SetRow(1, new Vector4(inverse.M10, inverse.M11, inverse.M12, inverse.M13));
                matrix.SetRow(2, new Vector4(inverse.M20, inverse.M21, inverse.M22, inverse.M23));
                exhibitParts[index].visual.Material.SetMatrix("_InversePlacement", matrix);
            }
            for (int index = 0; index < scene.TrailCount; index++)
            {
                if (index == exhibitTrails.Count)
                    exhibitTrails.Add(new PreviewRibbon(exhibit, index));
                var ribbon = exhibitTrails[index];
                ribbon.Update(runtime, shaders, (uint)index);
            }
        }

        private void PositionExhibit(bool drawParticles)
        {
            var scene = modelScene;
            Rect rect = bounds.rect;
            var (x, y, width, height) = ExhibitFit.Frame(scene, rect.xMin, rect.yMax,
                rect.width / logicalSize.x, rect.height / logicalSize.y);
            float angle = Surface.Radius > 0f ? x / Surface.Radius : 0f;
            Quaternion tangent = bounds.rotation * Quaternion.Euler(0f, angle * Mathf.Rad2Deg, 0f);
            float sx = bounds.lossyScale.x;
            float scale = ExhibitFit.Scale(width * sx, height * bounds.lossyScale.y,
                scene.FitHalfSizeYM, scene.FitHalfSizeZM, scene.ModelScale);
            float curve = ExhibitFit.Inset(Surface.Radius * sx, scene.FitHalfSizeYM * scale,
                Mathf.Max(x - rect.xMin, rect.xMax - x) * sx);
            float depth = scene.FitHalfSizeXM * scale;
            if (scene.GridCount != 0)
            {
                depth += GridClearanceMetres;
                exhibitGrid!.SetDepth(scene.FitCenterXM + depth / scale);
            }
            Vector3 anchor = bounds.TransformPoint(Surface.Bend(x, y)) - tangent * Vector3.forward * (depth + curve + 0.003f);
            Quaternion rotation = tangent * UprightModel;
            Vector3 center = new Vector3(scene.FitCenterXM, scene.FitCenterYM, scene.FitCenterZM);
            exhibit.transform.localScale = Vector3.one * scale;
            exhibit.transform.SetPositionAndRotation(anchor - rotation * (center * scale), rotation);
            var camera = Camera.main;
            if (drawParticles && camera != null)
            {
                exhibitParticles ??= new SaberParticleVisual(shaders, exhibit.layer, exhibit.transform);
                exhibitParticles.Exhibit(Runtime, camera);
            }
            else exhibitParticles?.Clear();
            if (exhibitTrails.Count == 0) return;
            var eye = camera != null ? camera.transform.position : anchor - tangent * Vector3.forward;
            foreach (var ribbon in exhibitTrails) ribbon.MeasureDistance(eye);
            // Keep definition indices stable when the camera moves or two centers tie.
            for (int i = 0; i < exhibitTrails.Count; i++)
            {
                int rank = 0;
                for (int j = 0; j < exhibitTrails.Count; j++)
                {
                    int order = exhibitTrails[j].Distance.CompareTo(exhibitTrails[i].Distance);
                    if (order > 0 || (order == 0 && j < i)) rank++;
                }
                exhibitTrails[i].SetOrder(rank);
            }
        }

        private sealed class PreviewRibbon : IDisposable
        {
            private readonly GameObject root;
            private readonly Mesh mesh;
            private readonly MeshRenderer target;
            private Material? material;
            private bool alpha;
            private PreviewTrailVertex[] vertices = Array.Empty<PreviewTrailVertex>();
            private uint[] indices = Array.Empty<uint>();
            private Color[] colors = Array.Empty<Color>();
            private Vector2[] bloom = Array.Empty<Vector2>();
            private Vector4[] tangents = Array.Empty<Vector4>();
            private int[] triangles = Array.Empty<int>();
            private Vector3[] positions = Array.Empty<Vector3>();

            internal float Distance { get; private set; }
            internal void MeasureDistance(Vector3 eye) =>
                Distance = (root.transform.TransformPoint(mesh.bounds.center) - eye).sqrMagnitude;
            internal void SetOrder(int rank) => target.sortingOrder = rank;

            internal PreviewRibbon(GameObject exhibit, int index)
            {
                try
                {
                    root = new GameObject("ScriptSaber preview trail");
                    root.layer = exhibit.layer;
                    root.transform.SetParent(exhibit.transform, false);
                    mesh = new Mesh();
                    mesh.name = root.name;
                    mesh.indexFormat = IndexFormat.UInt32;
                    mesh.MarkDynamic();
                    root.AddComponent<MeshFilter>().sharedMesh = mesh;
                    target = root.AddComponent<MeshRenderer>();
                    target.sortingOrder = index;
                    target.shadowCastingMode = ShadowCastingMode.Off;
                    target.receiveShadows = false;
                }
                catch
                {
                    Dispose();
                    throw;
                }
            }

            internal void Update(RuntimeSession runtime, SaberShaders shaders, uint index)
            {
                var info = runtime.PreviewTrail(index, ref vertices, ref indices);
                target.enabled = indices.Length > 0;
                if (!target.enabled) return;
                if (material == null || alpha != (info.Blend == TrailBlend.Alpha))
                {
                    if (material != null) Destroy(material);
                    alpha = info.Blend == TrailBlend.Alpha;
                    material = shaders.CreateTrailMaterial("Preview", alpha);
                    material.EnableKeyword("EXHIBIT_RIBBON");
                    material.renderQueue = 4000; // UI batches do not write depth.
                    target.sharedMaterial = material;
                }
                if (positions.Length != vertices.Length)
                {
                    positions = new Vector3[vertices.Length];
                    colors = new Color[vertices.Length];
                    bloom = new Vector2[vertices.Length];
                    tangents = new Vector4[vertices.Length];
                }
                if (triangles.Length != indices.Length) triangles = new int[indices.Length];
                for (int i = 0; i < indices.Length; i++) triangles[i] = checked((int)indices[i]);
                material.SetVector("_TintLinear", new Vector4(1f, 1f, 1f, info.Emission));
                for (int i = 0; i < vertices.Length; i++)
                {
                    var value = vertices[i];
                    positions[i] = new Vector3(value.X, value.Y, value.Z);
                    Color rgb = SaberShaders.LinearRgb(SaberShaders.ColorFromSrgb(value.Color));
                    tangents[i] = new Vector4(value.DirectionX, value.DirectionY, value.DirectionZ, value.SignedHalfWidthM);
                    rgb.a = value.Intensity;
                    colors[i] = rgb;
                    bloom[i] = new Vector2(value.BloomAlpha, 0f);
                }
                mesh.Clear();
                mesh.vertices = positions;
                mesh.colors = colors;
                mesh.uv = bloom;
                mesh.tangents = tangents;
                mesh.triangles = triangles;
                if (vertices.Length != 0 && vertices[0].SignedHalfWidthM != 0f)
                {
                    var bounds = mesh.bounds;
                    bounds.Expand(2f * Mathf.Abs(vertices[0].SignedHalfWidthM));
                    mesh.bounds = bounds;
                }
            }

            public void Dispose()
            {
                Destroy(root);
                Destroy(mesh);
                if (material != null) Destroy(material);
            }
        }

        internal Vector2 Point(Vector3 worldPoint)
        {
            Vector2 local = Surface.Unbend(bounds.InverseTransformPoint(worldPoint));
            Rect rect = bounds.rect;
            return new Vector2((local.x - rect.xMin) / rect.width, (rect.yMax - local.y) / rect.height);
        }

        internal void Hover(PointerEventData data, Vector2? thumbstick = null)
        {
            if (!CanReceivePointer) return;
            Vector2 point = Point(data.pointerCurrentRaycast.worldPosition);
            if (!hovered || point != last)
                Send(InputKind.Move, point);
            hovered = true;
            last = point;
            if (ReadsStick && thumbstick is Vector2 axis && !float.IsNaN(axis.x) && !float.IsInfinity(axis.x)
                && !float.IsNaN(axis.y) && !float.IsInfinity(axis.y))
                stick = (Time.frameCount, point, axis);
        }

        public void OnPointerDown(PointerEventData data)
        {
            if (!CanReceivePointer || data.button != PointerEventData.InputButton.Left) return;
            pressed = true;
            Hover(data);
            Send(InputKind.Press, last);
        }

        public void OnPointerUp(PointerEventData data)
        {
            if (!pressed) return;
            pressed = false;
            if (CanReceivePointer && data.pointerCurrentRaycast.gameObject == gameObject)
            {
                Hover(data);
                Send(InputKind.Release, last);
            }
            else
            {
                Send(InputKind.Release, new Vector2(-1f, -1f));
            }
        }

        public void OnPointerExit(PointerEventData data)
        {
            hovered = false;
            stick.Frame = -1;
            if (!pressed) Send(InputKind.Move, new Vector2(-1f, -1f));
        }

        public void OnInitializePotentialDrag(PointerEventData data) => data.useDragThreshold = false;
        public void OnDrag(PointerEventData data)
        {
            if (data.pointerCurrentRaycast.gameObject == gameObject) Hover(data);
        }

        public void OnScroll(PointerEventData data)
        {
            float vertical = data.scrollDelta.y;
            if (!CanReceivePointer || vertical == 0f) return;
            Hover(data);
            Send(InputKind.Scroll, last, -vertical * 40f);
        }

        private void Send(InputKind kind, Vector2 point, float value = 0f) =>
            session?.Runtime?.Push(new InputEvent { Kind = kind, X = point.x, Y = point.y, Value = value, Pane = TargetPane });

        private void ForwardText()
        {
            string composition = Input.compositionString;
            if (preedit != composition)
            {
                preedit = composition;
                Runtime.Push(new InputEvent { Kind = InputKind.Preedit, Pane = TargetPane }, composition);
            }
            string text = Input.inputString;
            foreach (char character in text)
            {
                uint key = character == '\b' ? AbiConstants.KEY_BACKSPACE : character == '\n' || character == '\r' ? AbiConstants.KEY_ENTER : 0;
                if (key != 0) SendKey(key);
            }
            string input = new string(Array.FindAll(text.ToCharArray(), character => !char.IsControl(character)));
            if (input.Length != 0) Runtime.Push(new InputEvent { Kind = InputKind.Text, Pane = TargetPane }, input);
            if (Input.GetKeyDown(KeyCode.Delete)) SendKey(AbiConstants.KEY_DELETE);
            bool shift = Input.GetKey(KeyCode.LeftShift) || Input.GetKey(KeyCode.RightShift);
            if (Input.GetKeyDown(KeyCode.LeftArrow)) SendKey(shift ? AbiConstants.KEY_SELECT_LEFT : AbiConstants.KEY_LEFT);
            if (Input.GetKeyDown(KeyCode.RightArrow)) SendKey(shift ? AbiConstants.KEY_SELECT_RIGHT : AbiConstants.KEY_RIGHT);
            if (Input.GetKeyDown(KeyCode.UpArrow)) SendKey(shift ? AbiConstants.KEY_SELECT_UP : AbiConstants.KEY_UP);
            if (Input.GetKeyDown(KeyCode.DownArrow)) SendKey(shift ? AbiConstants.KEY_SELECT_DOWN : AbiConstants.KEY_DOWN);
            if (Input.GetKeyDown(KeyCode.Home)) SendKey(shift ? AbiConstants.KEY_SELECT_HOME : AbiConstants.KEY_HOME);
            if (Input.GetKeyDown(KeyCode.End)) SendKey(shift ? AbiConstants.KEY_SELECT_END : AbiConstants.KEY_END);
            if (Input.GetKeyDown(KeyCode.Tab)) SendKey(AbiConstants.KEY_TAB);
            if (Input.GetKeyDown(KeyCode.Escape)) SendKey(AbiConstants.KEY_ESCAPE);
            if (Input.GetKey(KeyCode.LeftControl) || Input.GetKey(KeyCode.RightControl))
            {
                if (Input.GetKeyDown(KeyCode.C)) SendKey(AbiConstants.KEY_COPY);
                if (Input.GetKeyDown(KeyCode.V)) SendKey(AbiConstants.KEY_PASTE);
                if (Input.GetKeyDown(KeyCode.A)) SendKey(AbiConstants.KEY_SELECT_ALL);
                if (Input.GetKeyDown(KeyCode.Z)) SendKey(shift ? AbiConstants.KEY_REDO : AbiConstants.KEY_UNDO);
                if (Input.GetKeyDown(KeyCode.Y)) SendKey(AbiConstants.KEY_REDO);
                if (Input.GetKeyDown(KeyCode.Space)) SendKey(AbiConstants.KEY_COMPLETE);
                if (Input.GetKeyDown(KeyCode.X)) SendKey(AbiConstants.KEY_CUT);
            }
        }

        private void SendKey(uint code) => Runtime.Push(new InputEvent { Kind = InputKind.Key, Code = code, Pane = TargetPane });

        private void OnApplicationFocus(bool focused)
        {
            if (!focused) ReleaseFocus();
        }

        private void ReleaseFocus()
        {
            pressed = hovered = false;
            stick.Frame = -1;
            preedit = "";
            Send(InputKind.FocusLost, Vector2.zero);
        }

        private void OnDisable()
        {
            ReleaseFocus();
            ResetSession();
        }

        internal void ResetSession()
        {
            pressed = hovered = layoutReady = viewportSet = false;
            stick.Frame = -1;
            preedit = "";
            meshGeneration = sceneGeneration = 0;
            if (drawRoot != null) drawRoot.SetActive(false);
            if (exhibit != null) exhibit.SetActive(false);
            materialPreview?.Hide();
        }

        private void OnDestroy()
        {
            exhibitGrid?.Dispose();
            materialPreview?.Dispose();
            foreach (var part in exhibitParts) part.visual.Dispose();
            exhibitParticles?.Dispose();
            foreach (var ribbon in exhibitTrails) ribbon.Dispose();
            foreach (var material in materials) Destroy(material);
            if (mesh != null) Destroy(mesh);
            if (exhibit != null) Destroy(exhibit);
        }
    }
}
