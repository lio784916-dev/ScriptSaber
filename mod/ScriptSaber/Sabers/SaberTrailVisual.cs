using System;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber.Sabers
{
    internal sealed class SaberTrailVisual : IDisposable
    {
        private const string ObjectName = "ScriptSaber trail";

        private readonly RuntimeSession runtime;
        private readonly ContentKind content;
        private readonly uint hand;
        private uint playerColor;
        private const int Capacity = (int)AbiConstants.MAX_TRAIL_SECTIONS;
        private static readonly int ColorId = Shader.PropertyToID("_TintLinear");
        private static readonly int SectionsId = Shader.PropertyToID("_Sections");

        // One hand evaluates its trails serially. Only the finished section data is per trail.
        internal sealed class Scratch
        {
            internal readonly float[] Ages = new float[Capacity];
            internal readonly TrailColorSample[] Samples = new TrailColorSample[Capacity];
        }

        private readonly Scratch scratch;
        private readonly TrailSection[] sections = new TrailSection[Capacity];
        private readonly Texture2D shortStrip;
        private readonly Texture2D fullStrip;
        private Texture2D texture;
        private PaintInfo paint;
        private int sectionCount;
        private readonly GameObject root;
        private readonly Mesh mesh;
        private readonly MeshRenderer renderer;
        private readonly Material material;

        internal SaberTrailVisual(RuntimeSession runtime, ContentKind content, uint hand, uint index, string name, TrailInfo trail,
            Color playerColor, int layer, SaberShaders shaders, Scratch scratch)
        {
            this.runtime = runtime;
            this.scratch = scratch;
            this.content = content;
            this.hand = hand;
            this.playerColor = SaberShaders.Rgba(playerColor);
            Definition = trail;
            Name = name;
            Index = index;
            paint = trail.Paint;

            try
            {
                material = shaders.CreateTrailMaterial(name, trail.Blend == TrailBlend.Alpha);
                mesh = new Mesh();
                mesh.name = $"ScriptSaber trail {name}";
                root = new GameObject($"{ObjectName} {name}");
                root.layer = layer;
                root.SetActive(false);
                void ConfigureStrip(Texture2D strip)
                {
                    strip.name = mesh.name;
                    strip.filterMode = FilterMode.Point;
                    strip.wrapMode = TextureWrapMode.Clamp;
                }
                // Apply uploads the entire texture. Keep the common case within 16 KiB.
                shortStrip = new Texture2D(4, 256, TextureFormat.RGBAFloat, false, true);
                ConfigureStrip(shortStrip);
                fullStrip = new Texture2D(4, Capacity, TextureFormat.RGBAFloat, false, true);
                ConfigureStrip(fullStrip);
                texture = shortStrip;
                material.SetTexture(SectionsId, texture);
                // Each interval has its own four IDs so the shader can collapse just a broken join.
                mesh.vertices = new Vector3[(Capacity - 1) * 4];
                var indices = new ushort[(Capacity - 1) * 6];
                for (int i = 0; i < Capacity - 1; i++)
                {
                    int offset = i * 6;
                    indices[offset] = (ushort)(i * 4);
                    indices[offset + 1] = indices[offset + 4] = (ushort)(i * 4 + 1);
                    indices[offset + 2] = indices[offset + 3] = (ushort)(i * 4 + 2);
                    indices[offset + 5] = (ushort)(i * 4 + 3);
                }
                mesh.SetIndices(indices, MeshTopology.Triangles, 0, false);
                var filter = root.AddComponent<MeshFilter>();
                filter.sharedMesh = mesh;
                renderer = root.AddComponent<MeshRenderer>();
                renderer.enabled = false;
                renderer.sharedMaterial = material;
                renderer.shadowCastingMode = ShadowCastingMode.Off;
                renderer.receiveShadows = false;
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal TrailInfo Definition { get; }
        internal string Name { get; }
        internal uint Index { get; }
        internal Mesh Mesh => mesh;
        internal MeshRenderer Renderer => renderer;
        internal Material Material => material;
        internal int SampleCount => sectionCount;
        internal int GradientStopCount => paint.StopCount > 1 ? (int)paint.StopCount : 0;
        internal float GradientStopPosition(int index) => paint.Stop(index).Age;
        internal float SampleTime(int index) => sections[index].Time;
        internal float SampleAge(int index) => sections[index].Age;
        internal float Now { get; private set; }

        internal void SetSortingOrder(int order)
        {
            if (renderer != null)
                renderer.sortingOrder = order;
        }

        internal float DistanceSquaredTo(Vector3 point)
        {
            if (renderer == null || mesh == null || sectionCount < 2)
                return float.PositiveInfinity;
            return (mesh.bounds.center - point).sqrMagnitude;
        }

        internal void SetPaint(PaintInfo value) => paint = value;

        internal void SetPlayerColor(Color color) => playerColor = SaberShaders.Rgba(color);

        internal void SetVisible(bool visible)
        {
            if (root != null) root.SetActive(visible);
        }

        internal void Clear()
        {
            sectionCount = 0;
            renderer.enabled = false;
        }

        internal unsafe void Update(Vector3 bottom, Quaternion rotation, float time, Camera? camera, FrameSample? sample)
        {
            var pose = new TrailFrame
            {
                Time = time,
                BottomX = bottom.x,
                BottomY = bottom.y,
                BottomZ = bottom.z,
                RotationX = rotation.x,
                RotationY = rotation.y,
                RotationZ = rotation.z,
                RotationW = rotation.w,
            };
            TrailProjection projection = default;
            if (camera != null)
            {
                Matrix4x4 matrix = camera.projectionMatrix * camera.worldToCameraMatrix;
                for (int row = 0; row < 4; row++)
                    for (int column = 0; column < 4; column++)
                        projection.Matrix[row * 4 + column] = matrix[row, column];
                projection.Width = camera.pixelWidth;
                projection.Height = camera.pixelHeight;
            }

            sectionCount = runtime.Geometry(content, hand, Index, pose, &projection, sections);
            Now = time;
            var ages = scratch.Ages;
            var samples = scratch.Samples;
            bool solid = GradientStopCount == 0;
            int colorCount = solid ? 1 : sectionCount;
            if (solid)
                ages[0] = 0f;
            else
                for (int index = 0; index < sectionCount; index++)
                    ages[index] = sections[index].Age;
            if (colorCount > 0)
                runtime.TrailColors(Index, sample, playerColor, ages, samples, colorCount, content);

            Vector4 tint = solid ? SaberShaders.LinearRgb(SaberShaders.ColorFromSrgb(samples[0].Color)) : Vector4.one;
            tint.w = Definition.Emission;
            material.SetVector(ColorId, tint);
            if (sectionCount < 2)
            {
                renderer.enabled = false;
                return;
            }
            UploadSections(solid);
        }

        private void UploadSections(bool solid)
        {
            var target = sectionCount <= shortStrip.height ? shortStrip : fullStrip;
            if (texture != target)
            {
                texture = target;
                material.SetTexture(SectionsId, texture);
            }
            var pixels = texture.GetRawTextureData<Color>();
            float halfWidth = Definition.Kind == TrailKind.Line ? Definition.Width * 0.5f : 0f;
            Bounds bounds = default;
            for (int i = 0; i < sectionCount; i++)
            {
                ref readonly var section = ref sections[i];
                var first = new Vector3(section.FirstX, section.FirstY, section.FirstZ);
                var second = new Vector3(section.SecondX, section.SecondY, section.SecondZ);
                if (i == 0) bounds = new Bounds(first, Vector3.zero);
                else bounds.Encapsulate(first);
                bounds.Encapsulate(second);

                var sampled = scratch.Samples[solid ? 0 : i];
                Color tint = solid ? Color.white : (Color)SaberShaders.LinearRgb(SaberShaders.ColorFromSrgb(sampled.Color));
                tint.a = section.Intensity;
                pixels[i * 4] = new Color(first.x, first.y, first.z, section.JoinsPrevious);
                pixels[i * 4 + 1] = new Color(second.x, second.y, second.z, sampled.BloomAlpha);
                pixels[i * 4 + 2] = new Color(section.DirectionX, section.DirectionY, section.DirectionZ, halfWidth);
                pixels[i * 4 + 3] = tint;
            }
            texture.Apply(false, false);
            if (halfWidth > 0f) bounds.Expand(Definition.Width);
            mesh.SetSubMesh(0, new SubMeshDescriptor(0, (sectionCount - 1) * 6)
            {
                bounds = bounds, vertexCount = (sectionCount - 1) * 4,
            }, MeshUpdateFlags.DontRecalculateBounds | MeshUpdateFlags.DontValidateIndices);
            mesh.bounds = bounds;
            renderer.enabled = true;
        }

        public void Dispose()
        {
            Object.Destroy(root);
            Object.Destroy(mesh);
            Object.Destroy(shortStrip);
            Object.Destroy(fullStrip);
            Object.Destroy(material);
        }
    }
}
