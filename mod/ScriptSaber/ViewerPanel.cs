using System;
using System.Collections.Generic;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.Rendering;

namespace ScriptSaber
{
    internal sealed class ViewerPanel : MonoBehaviour, IPointerDownHandler, IPointerUpHandler,
        IPointerExitHandler, IDragHandler, IInitializePotentialDragHandler, IScrollHandler
    {
        private const float GridClearanceMetres = 0.015f;
        internal readonly ViewerSurface Surface = new ViewerSurface();
        private readonly List<Material> materials = new List<Material>();
        private readonly List<(SaberPartVisual visual, MeshBuffer source, UnityMeshAdapter writer)> exhibitParts =
            new List<(SaberPartVisual, MeshBuffer, UnityMeshAdapter)>();
        private readonly List<PreviewRibbon> exhibitTrails = new List<PreviewRibbon>();
        private ViewerSession session = null!;
        private SaberShaders shaders = null!;
        private RectTransform bounds = null!;
        private GameObject drawRoot = null!, exhibit = null!;
        private PreviewGridVisual? exhibitGrid;
        private Mesh mesh = null!;
        private MeshRenderer renderer = null!;
        private CanvasGroup? menuGroup;
        private Vector2 logicalSize;
        private Rect renderedBounds;
        private Rect gridClip;
        private Vector3 gridSight;
        private uint meshGeneration, sceneGeneration;
        private bool layoutReady, viewportSet, pressed, hovered;
        private Vector2 last;
        private (int Frame, Vector2 Point, Vector2 Axis) stick = (-1, Vector2.zero, Vector2.zero);
        private string preedit = "";

        internal bool IsVisible => isActiveAndEnabled && (menuGroup == null || menuGroup.alpha > 0f);
        internal bool CanReceivePointer => IsVisible && layoutReady && session.Runtime != null
            && (menuGroup == null || menuGroup.interactable && menuGroup.blocksRaycasts);
        internal bool HasRuntime => session.Runtime != null;
        internal RuntimeSession Runtime => session.Runtime!;
        internal RectTransform Bounds => bounds;
        internal bool IsSoloTab { get; private set; }
        internal Pane TargetPane { get; private set; }
        internal bool ReadsStick => TargetPane == Pane.Main && !IsSoloTab;

        internal void Initialize(ViewerSession owner, SaberShaders assets, RectTransform viewport, CanvasGroup? group,
            Pane pane, bool isSoloTab)
        {
            session = owner;
            shaders = assets;
            bounds = viewport;
            menuGroup = group;
            TargetPane = pane;
            IsSoloTab = isSoloTab;

            drawRoot = new GameObject("ScriptSaber vector UI") { layer = gameObject.layer };
            drawRoot.transform.SetParent(transform, false);
            mesh = new Mesh { name = "ScriptSaber vector UI", indexFormat = IndexFormat.UInt32 };
            mesh.MarkDynamic();
            drawRoot.AddComponent<MeshFilter>().sharedMesh = mesh;
            renderer = drawRoot.AddComponent<MeshRenderer>();
            renderer.shadowCastingMode = ShadowCastingMode.Off;
            renderer.receiveShadows = false;
            drawRoot.SetActive(false);

            if (pane == Pane.Main)
            {
                exhibit = new GameObject("ScriptSaber world exhibit") { layer = gameObject.layer };
                exhibit.transform.SetParent(transform, false);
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
                float yaw = center.x / settings.radius * Mathf.Rad2Deg;
                Quaternion rotation = root.rotation * Quaternion.Euler(0f, yaw, 0f);
                Vector3 position = root.TransformPoint(settings.TransformPointFromCanvasTo3D(center));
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
                SetExhibit();
                sceneGeneration = step.SceneGeneration;
            }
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

        private void SetExhibit()
        {
            RuntimeSession runtime = Runtime;
            PreviewScene scene = runtime.Preview();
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
            if (scene.Visible == 0 || (scene.MeshCount == 0 && scene.TrailCount == 0))
            {
                exhibit.SetActive(false);
                exhibitGrid?.Hide();
                gridClip = default;
                return;
            }

            Rect rect = bounds.rect;
            float x = rect.xMin + (scene.Left + scene.Right) * 0.5f * rect.width / logicalSize.x;
            float y = rect.yMax - (scene.Top + scene.Bottom) * 0.5f * rect.height / logicalSize.y;
            float displayedHeight = (scene.Bottom - scene.Top) * rect.height / logicalSize.y;
            Vector3 cameraOffset = new Vector3(scene.EyeX, scene.EyeY, scene.EyeZ);
            var rotation = Quaternion.Inverse(Quaternion.LookRotation(-cameraOffset, new Vector3(scene.UpX, scene.UpY, scene.UpZ)));
            float viewDistance = cameraOffset.magnitude;
            float halfFovTangent = Mathf.Tan(scene.Fov * 0.5f);
            float viewportHeight = 2f * viewDistance * halfFovTangent;
            float scale = viewportHeight > 0f ? displayedHeight * scene.Scale / viewportHeight : 1f;
            exhibit.transform.localRotation = rotation;
            exhibit.transform.localScale = Vector3.one * scale;
            Vector3 center = new Vector3(scene.CenterX, scene.CenterY, scene.CenterZ);
            Vector3 panelPoint = Surface.Bend(x, y);
            bool showsGrid = scene.GridMinYTick < scene.GridMaxYTick;
            var clip = Rect.MinMaxRect(scene.Left, scene.Top, scene.Right, scene.Bottom);
            Vector3 towardEye = gridSight;
            if (!showsGrid || gridClip != clip || sceneGeneration == 0)
            {
                Camera? camera = Camera.main;
                Vector3 eye = camera != null ? transform.InverseTransformPoint(camera.transform.position)
                    : panelPoint + Vector3.back;
                towardEye = (eye - panelPoint).normalized;
                gridSight = towardEye;
                gridClip = showsGrid ? clip : default;
            }
            float panelMetres = Mathf.Min(transform.TransformVector(Vector3.right).magnitude,
                transform.TransformVector(Vector3.forward).magnitude);
            float clearance = Mathf.Max(rect.width * 0.035f, GridClearanceMetres / panelMetres);
            float offset = 0f;
            if (showsGrid)
            {
                // The fit camera distance is the stable half depth plus twice its near plane.
                // The same near distance and field of view bound the horizontal sweep.
                float halfDepth = Mathf.Max(0f, viewDistance - 2f * scene.Near) / scene.Scale;
                float aspect = (scene.Right - scene.Left) / (scene.Bottom - scene.Top);
                float halfWidth = 2f * scene.Near * halfFovTangent * aspect / scene.Scale;
                float depthMetres = transform.TransformVector(rotation * Vector3.right * scale).magnitude;
                float gridDepth = center.x + halfDepth + GridClearanceMetres / depthMetres;

                exhibitGrid ??= new PreviewGridVisual(transform, shaders);
                float pixelsPerMetre = (scene.Bottom - scene.Top) * scene.Scale / viewportHeight;
                exhibitGrid.SetGeometry(scene.GridMinYTick, scene.GridMaxYTick, gridDepth, pixelsPerMetre);
                Bounds gridBounds = exhibitGrid.MeshBounds;
                Fit(rotation * (new Vector3(gridDepth - center.x, gridBounds.min.y - center.y, 0f) * scale));
                Fit(rotation * (new Vector3(gridDepth - center.x, gridBounds.max.y - center.y, 0f) * scale));
                // Fit the full saber/trail sweep once per scene framing, independently of the live pose.
                Fit(rotation * (new Vector3(halfDepth, -halfWidth, 0f) * scale));
                Fit(rotation * (new Vector3(halfDepth, halfWidth, 0f) * scale));
            }
            else exhibitGrid?.Hide();

            void Fit(Vector3 projected)
            {
                // Every vertex must be on the viewer side of the cylinder, including at the edges.
                Vector3 point = panelPoint + projected;
                float radius = Surface.Radius;
                if (radius <= 0f)
                {
                    offset = Mathf.Max(offset, (projected.z + clearance) / Mathf.Max(0.3f, -towardEye.z));
                    return;
                }
                point.z += radius;
                float inner = radius - clearance;
                float c = point.x * point.x + point.z * point.z - inner * inner;
                if (c <= 0f) return;
                float b = point.x * towardEye.x + point.z * towardEye.z;
                float a = towardEye.x * towardEye.x + towardEye.z * towardEye.z;
                float d = b * b - a * c;
                if (d >= 0f && b < 0f) offset = Mathf.Max(offset, c / (Mathf.Sqrt(d) - b));
            }

            for (int index = 0; index < scene.MeshCount; index++)
            {
                var source = runtime.Mesh(RuntimeSession.Right, (uint)index, preview: true,
                    reuse: index < exhibitParts.Count ? exhibitParts[index].source : null);
                if (!showsGrid)
                    foreach (MeshVertex vertex in source.Vertices)
                        Fit(rotation * ((new Vector3(vertex.X, vertex.Y, vertex.Z) - center) * scale));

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
            }
            for (int index = 0; index < scene.TrailCount; index++)
            {
                if (index == exhibitTrails.Count)
                    exhibitTrails.Add(new PreviewRibbon(exhibit, index));
                var ribbon = exhibitTrails[index];
                ribbon.Update(runtime, shaders, (uint)index);
                if (!showsGrid)
                    foreach (Vector3 point in ribbon.Points)
                        Fit(rotation * ((point - center) * scale));
            }
            // Bring the closest fitting model forward along the line of sight so the Solo side
            // panel remains centered inside its preview rectangle as seen by the player.
            exhibit.transform.localPosition = panelPoint + towardEye * offset - rotation * (center * scale);
            exhibit.SetActive(true);
            if (showsGrid) exhibitGrid!.Show(exhibit.transform);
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
            internal Vector3[] Points { get; private set; } = Array.Empty<Vector3>();

            internal PreviewRibbon(GameObject exhibit, int index)
            {
                root = new GameObject("ScriptSaber preview trail") { layer = exhibit.layer };
                root.transform.SetParent(exhibit.transform, false);
                mesh = new Mesh { name = root.name, indexFormat = IndexFormat.UInt32 };
                mesh.MarkDynamic();
                root.AddComponent<MeshFilter>().sharedMesh = mesh;
                target = root.AddComponent<MeshRenderer>();
                target.sortingOrder = index;
                target.shadowCastingMode = ShadowCastingMode.Off;
                target.receiveShadows = false;
            }

            internal void Update(RuntimeSession runtime, SaberShaders shaders, uint index)
            {
                var info = runtime.PreviewTrail(index, ref vertices, ref indices);
                target.enabled = indices.Length > 0;
                if (!target.enabled)
                {
                    Points = Array.Empty<Vector3>();
                    return;
                }
                if (material == null || alpha != (info.Blend == TrailBlend.Alpha))
                {
                    if (material != null) Destroy(material);
                    alpha = info.Blend == TrailBlend.Alpha;
                    material = SaberTrailVisual.CreateMaterial(shaders, "Preview", alpha);
                    material.SetColor("_Color", Color.white);
                    target.sharedMaterial = material;
                }
                if (Points.Length != vertices.Length)
                {
                    Points = new Vector3[vertices.Length];
                    colors = new Color[vertices.Length];
                    bloom = new Vector2[vertices.Length];
                    tangents = new Vector4[vertices.Length];
                }
                if (triangles.Length != indices.Length) triangles = new int[indices.Length];
                for (int i = 0; i < indices.Length; i++) triangles[i] = checked((int)indices[i]);
                bool linear = QualitySettings.activeColorSpace == ColorSpace.Linear;
                for (int i = 0; i < vertices.Length; i++)
                {
                    var value = vertices[i];
                    Points[i] = new Vector3(value.X, value.Y, value.Z);
                    Color rgb = SaberShaders.ColorFromSrgb(value.Color);
                    if (linear) rgb = rgb.linear;
                    float intensity = (value.Color >> 24) / 255f;
                    rgb *= intensity * info.Emission;
                    rgb.a = alpha ? intensity : intensity * value.BloomAlpha;
                    colors[i] = rgb;
                    bloom[i] = new Vector2(value.BloomAlpha, 0f);
                }
                mesh.Clear();
                mesh.vertices = Points;
                mesh.colors = colors;
                mesh.uv = bloom;
                mesh.tangents = tangents;
                mesh.triangles = triangles;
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
                uint key = character == '\b' ? 1u : character == '\n' || character == '\r' ? 7u : 0;
                if (key != 0) SendKey(key);
            }
            string input = new string(Array.FindAll(text.ToCharArray(), character => !char.IsControl(character)));
            if (input.Length != 0) Runtime.Push(new InputEvent { Kind = InputKind.Text, Pane = TargetPane }, input);
            if (Input.GetKeyDown(KeyCode.Delete)) SendKey(2);
            bool shift = Input.GetKey(KeyCode.LeftShift) || Input.GetKey(KeyCode.RightShift);
            if (Input.GetKeyDown(KeyCode.LeftArrow)) SendKey(shift ? 19u : 3u);
            if (Input.GetKeyDown(KeyCode.RightArrow)) SendKey(shift ? 20u : 4u);
            if (Input.GetKeyDown(KeyCode.UpArrow)) SendKey(shift ? 21u : 11u);
            if (Input.GetKeyDown(KeyCode.DownArrow)) SendKey(shift ? 22u : 12u);
            if (Input.GetKeyDown(KeyCode.Home)) SendKey(shift ? 23u : 5u);
            if (Input.GetKeyDown(KeyCode.End)) SendKey(shift ? 24u : 6u);
            if (Input.GetKeyDown(KeyCode.Tab)) SendKey(17);
            if (Input.GetKeyDown(KeyCode.Escape)) SendKey(8);
            if (Input.GetKey(KeyCode.LeftControl) || Input.GetKey(KeyCode.RightControl))
            {
                if (Input.GetKeyDown(KeyCode.C)) SendKey(9);
                if (Input.GetKeyDown(KeyCode.V)) SendKey(10);
                if (Input.GetKeyDown(KeyCode.A)) SendKey(13);
                if (Input.GetKeyDown(KeyCode.Z)) SendKey(shift ? 15u : 14u);
                if (Input.GetKeyDown(KeyCode.Y)) SendKey(15);
                if (Input.GetKeyDown(KeyCode.Space)) SendKey(16);
                if (Input.GetKeyDown(KeyCode.X)) SendKey(18);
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
            exhibitGrid?.Hide();
        }

        private void OnDestroy()
        {
            exhibitGrid?.Dispose();
            foreach (var part in exhibitParts) part.visual.Dispose();
            foreach (var ribbon in exhibitTrails) ribbon.Dispose();
            foreach (var material in materials) Destroy(material);
            if (mesh != null) Destroy(mesh);
        }
    }
}
