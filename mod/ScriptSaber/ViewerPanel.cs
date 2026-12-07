using System;
using System.Collections.Generic;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.Rendering;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber
{
    internal sealed class ViewerPanel : MonoBehaviour, IPointerDownHandler, IPointerUpHandler,
        IPointerExitHandler, IDragHandler, IInitializePotentialDragHandler, IScrollHandler
    {
        private sealed class AtlasPage
        {
            internal uint Generation;
            internal Texture2D Texture = null!;
        }

        internal readonly ViewerSurface Surface = new ViewerSurface();
        private readonly List<AtlasPage> pages = new List<AtlasPage>();
        private readonly List<Material> materials = new List<Material>();
        private readonly List<(SaberPartVisual visual, MeshBuffer source, UnityMeshAdapter writer)> exhibitParts =
            new List<(SaberPartVisual, MeshBuffer, UnityMeshAdapter)>();
        private readonly List<PreviewRibbon> exhibitTrails = new List<PreviewRibbon>();
        private PlayerDataModel? player;
        private uint? previewColor;
        private RuntimeSession runtime = null!;
        private ViewerFiles files = null!;
        private SaberShaders shaders = null!;
        private Logger logger = null!;
        private RectTransform bounds = null!;
        private GameObject drawRoot = null!, exhibit = null!;
        private Mesh mesh = null!;
        private MeshRenderer renderer = null!;
        private CanvasGroup? menuGroup;
        private Vector2 logicalSize;
        private uint meshGeneration, atlasGeneration, sceneGeneration;
        private bool soloTab, refresh = true, pressed, hovered;
        private Vector2 last;
        private (int Frame, Vector2 Point, float Axis) stick = (-1, Vector2.zero, 0f);
        private string preedit = "";

        internal bool CanReceivePointer => isActiveAndEnabled && (menuGroup == null || menuGroup.interactable);
        internal RuntimeSession Runtime => runtime;
        internal RectTransform Bounds => bounds;
        internal bool IsSoloTab => soloTab;

        internal void Initialize(RuntimeSession session, ViewerFiles store, SaberShaders assets, Logger log,
            RectTransform viewport, CanvasGroup? group, bool isSoloTab)
        {
            runtime = session;
            files = store;
            shaders = assets;
            logger = log;
            bounds = viewport;
            menuGroup = group;
            soloTab = isSoloTab;
            logicalSize = soloTab ? new Vector2(840f, 480f) : new Vector2(960f, 600f);

            drawRoot = new GameObject("ScriptSaber vector UI") { layer = gameObject.layer };
            drawRoot.transform.SetParent(transform, false);
            mesh = new Mesh { name = "ScriptSaber vector UI", indexFormat = IndexFormat.UInt32 };
            mesh.MarkDynamic();
            drawRoot.AddComponent<MeshFilter>().sharedMesh = mesh;
            renderer = drawRoot.AddComponent<MeshRenderer>();
            renderer.shadowCastingMode = ShadowCastingMode.Off;
            renderer.receiveShadows = false;

            exhibit = new GameObject("ScriptSaber world exhibit") { layer = gameObject.layer };
            exhibit.transform.SetParent(transform, false);
            exhibit.SetActive(false);
        }

        internal void Refresh() => refresh = true;

        private readonly HMUI.CurvedCanvasSettingsHelper curvature = new HMUI.CurvedCanvasSettingsHelper();

        private bool AlignTab(Canvas canvas, HMUI.CurvedCanvasSettings settings)
        {
            var mount = (RectTransform)bounds.parent;
            float fit = Mathf.Min(mount.rect.width / logicalSize.x, mount.rect.height / logicalSize.y);
            if (fit <= 0f || settings == null || settings.radius <= 0f) return false;
            var size = logicalSize * fit;
            Transform root = canvas.rootCanvas.transform;
            float radius = settings.radius * root.lossyScale.x / mount.lossyScale.x;
            if (bounds.sizeDelta != size || !Mathf.Approximately(radius, Surface.Radius))
            {
                bounds.sizeDelta = size;
                Surface.Radius = radius;
                meshGeneration = sceneGeneration = 0;
            }

            // HMUI bends the entire root canvas. The tab's origin is already partway along that arc.
            Vector3 center = root.InverseTransformPoint(mount.TransformPoint(mount.rect.center));
            float yaw = center.x / settings.radius * Mathf.Rad2Deg;
            Quaternion rotation = root.rotation * Quaternion.Euler(0f, yaw, 0f);
            Vector3 position = root.TransformPoint(settings.TransformPointFromCanvasTo3D(center));
            bounds.SetPositionAndRotation(position - rotation * Vector3.forward * (0.1f * root.lossyScale.x), rotation);
            return true;
        }

        private void LateUpdate()
        {
            if (runtime == null) return;
            try
            {
                if (soloTab)
                {
                    var canvas = GetComponentInParent<Canvas>();
                    if (canvas == null || !AlignTab(canvas, curvature.GetCurvedCanvasSettings(canvas))) return;
                }
                if (refresh)
                {
                    if (bounds.rect.width <= 0f || bounds.rect.height <= 0f)
                        return;
                    refresh = false;
                    if (!soloTab)
                    {
                        var settings = curvature.GetCurvedCanvasSettings(GetComponentInParent<Canvas>());
                        Surface.Radius = settings != null ? settings.radius : 175f;
                    }
                    meshGeneration = sceneGeneration = 0;
                    runtime.SetViewport(logicalSize.x, logicalSize.y);
                    files.Refresh(runtime, describeCatalog: true);
                    player = FindObjectOfType<PlayerDataModel>();
                }

                Color color = player != null
                    ? player.playerData?.colorSchemesSettings.GetOverrideColorScheme()?.saberBColor ?? DefaultColor
                    : DefaultColor;
                uint srgb = SaberShaders.Rgba(color);
                if (previewColor != srgb)
                {
                    runtime.SetPreviewPlayerColor(srgb);
                    previewColor = srgb;
                }
                if (stick.Frame == Time.frameCount && CanReceivePointer)
                    Send(InputKind.RotationAxis, stick.Point, stick.Axis);
                StepInfo step = runtime.Step(Time.unscaledDeltaTime);
                if (files.Drain(runtime))
                    step = runtime.Step(0f);
                if (step.TextFocused != 0)
                    ForwardText();
                if (step.AtlasGeneration != atlasGeneration)
                    DrawAtlas(step);
                if (step.MeshGeneration != meshGeneration)
                {
                    SetMesh();
                    meshGeneration = step.MeshGeneration;
                }
                if (step.SceneGeneration != sceneGeneration)
                {
                    SetExhibit(color);
                    sceneGeneration = step.SceneGeneration;
                }
            }
            catch (Exception error)
            {
                logger.Error(error);
                enabled = false;
            }
        }

        private void DrawAtlas(StepInfo step)
        {
            for (uint page = 0; page < step.AtlasPages; page++)
            {
                if (page == pages.Count) pages.Add(new AtlasPage());
                AtlasPage entry = pages[(int)page];
                var data = runtime.Atlas(page, entry.Generation);
                if (data.Pixels == null) continue;
                if (entry.Texture == null)
                    entry.Texture = new Texture2D((int)data.Info.Width, (int)data.Info.Height, TextureFormat.R8, false, true)
                    {
                        name = $"ScriptSaber Noto SDF {page}",
                        filterMode = FilterMode.Bilinear,
                        wrapMode = TextureWrapMode.Clamp,
                    };
                entry.Texture.LoadRawTextureData(data.Pixels);
                entry.Texture.Apply(false, false);
                entry.Generation = data.Info.Generation;
            }
            atlasGeneration = step.AtlasGeneration;
        }

        private void SetMesh()
        {
            var data = runtime.UiMesh();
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
                configured.SetTexture("_Atlas", batch.AtlasPage < pages.Count ? pages[(int)batch.AtlasPage].Texture : null);
                active[index] = configured;
            }
            renderer.sharedMaterials = active;
        }

        private static readonly Color DefaultColor = new Color32(45, 127, 255, 255);

        private void SetExhibit(Color playerColor)
        {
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
            if ((scene.Studio != 0 && scene.Visible == 0) || (scene.MeshCount == 0 && scene.TrailCount == 0))
            {
                exhibit.SetActive(false);
                return;
            }

            Rect rect = bounds.rect;
            float x = rect.xMin + (scene.Left + scene.Right) * 0.5f * rect.width / logicalSize.x;
            float y = rect.yMax - (scene.Top + scene.Bottom) * 0.5f * rect.height / logicalSize.y;
            float displayedHeight = (scene.Bottom - scene.Top) * rect.height / logicalSize.y;
            Vector3 cameraOffset = new Vector3(scene.EyeX, scene.EyeY, scene.EyeZ);
            var rotation = Quaternion.Inverse(Quaternion.LookRotation(-cameraOffset, new Vector3(scene.UpX, scene.UpY, scene.UpZ)));
            float viewportHeight = 2f * new Vector3(scene.EyeX, scene.EyeY, scene.EyeZ).magnitude * Mathf.Tan(scene.Fov * 0.5f);
            float scale = viewportHeight > 0f ? displayedHeight * scene.Scale / viewportHeight : 1f;
            exhibit.transform.localRotation = rotation;
            exhibit.transform.localScale = Vector3.one * scale;
            Vector3 center = new Vector3(scene.CenterX, scene.CenterY, scene.CenterZ);
            Vector3 panelPoint = Surface.Bend(x, y);
            Camera? camera = Camera.main;
            Vector3 eye = camera != null ? transform.InverseTransformPoint(camera.transform.position)
                : panelPoint + Vector3.back;
            Vector3 towardEye = (eye - panelPoint).normalized;
            float clearance = rect.width * 0.035f;
            float offset = 0f;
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
                foreach (MeshVertex vertex in source.Vertices)
                    Fit(rotation * ((new Vector3(vertex.X, vertex.Y, vertex.Z) - center) * scale));

                MeshMaterial material = runtime.PreviewMaterial((uint)index);
                Color color = SaberShaders.ResolveColor(material.ColorSource, material.Color, playerColor);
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
                foreach (Vector3 point in ribbon.Points)
                    Fit(rotation * ((point - center) * scale));
            }
            // Bring the closest fitting model forward along the line of sight so the Solo side
            // panel remains centered inside its preview rectangle as seen by the player.
            exhibit.transform.localPosition = panelPoint + towardEye * offset - rotation * (center * scale);
            exhibit.SetActive(true);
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

        internal void Hover(PointerEventData data, float? horizontalStick = null)
        {
            if (!CanReceivePointer) return;
            Vector2 point = Point(data.pointerCurrentRaycast.worldPosition);
            if (!hovered || point != last)
                Send(InputKind.Move, point);
            hovered = true;
            last = point;
            if (horizontalStick is float axis && !float.IsNaN(axis) && !float.IsInfinity(axis))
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
            if (!pressed && runtime != null) Send(InputKind.Move, new Vector2(-1f, -1f));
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
            runtime.Push(new InputEvent { Kind = kind, X = point.x, Y = point.y, Value = value });

        private void ForwardText()
        {
            string composition = Input.compositionString;
            if (preedit != composition)
            {
                preedit = composition;
                runtime.Push(new InputEvent { Kind = InputKind.Preedit }, composition);
            }
            string text = Input.inputString;
            foreach (char character in text)
            {
                uint key = character == '\b' ? 1u : character == '\n' || character == '\r' ? 7u : 0;
                if (key != 0) runtime.Push(new InputEvent { Kind = InputKind.Key, Code = key });
            }
            string input = new string(Array.FindAll(text.ToCharArray(), character => !char.IsControl(character)));
            if (input.Length != 0) runtime.Push(new InputEvent { Kind = InputKind.Text }, input);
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

        private void SendKey(uint code) => runtime.Push(new InputEvent { Kind = InputKind.Key, Code = code });

        private void OnApplicationFocus(bool focused)
        {
            if (!focused) ReleaseFocus();
        }

        private void ReleaseFocus()
        {
            if (runtime == null) return;
            pressed = hovered = false;
            stick.Frame = -1;
            preedit = "";
            runtime.Push(new InputEvent { Kind = InputKind.FocusLost });
        }

        private void OnDisable()
        {
            ReleaseFocus();
            refresh = true;
            if (drawRoot != null) drawRoot.SetActive(false);
            if (exhibit != null) exhibit.SetActive(false);
        }

        private void OnEnable()
        {
            if (drawRoot != null) drawRoot.SetActive(true);
        }

        internal void Close()
        {
            enabled = false;
            runtime?.Dispose();
            runtime = null!;
        }

        private void OnDestroy()
        {
            foreach (var part in exhibitParts) part.visual.Dispose();
            foreach (var ribbon in exhibitTrails) ribbon.Dispose();
            foreach (var material in materials) Destroy(material);
            foreach (var page in pages) Destroy(page.Texture);
            if (mesh != null) Destroy(mesh);
            Close();
        }
    }
}
