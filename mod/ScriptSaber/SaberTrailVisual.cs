using System;
using System.Collections.Generic;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber
{
    internal sealed class SaberTrailVisual : IDisposable
    {
        private const string ObjectName = "ScriptSaber trail";

        private readonly RuntimeSession runtime;
        private readonly ContentKind content;
        private readonly uint hand;
        private uint playerColor;
        private readonly bool alphaBlend;
        private float[] ages = new float[96];
        private TrailColorSample[] samples = new TrailColorSample[96];
        private TrailSection[] sections = new TrailSection[96];
        private PaintInfo paint;
        private int sectionCount;
        private readonly List<Vector3> positions = new List<Vector3>();
        private readonly List<Vector4> tangents = new List<Vector4>();
        private readonly List<Color> colors = new List<Color>();
        private readonly List<Vector2> uvs = new List<Vector2>();
        private readonly List<int> triangles = new List<int>();
        private readonly GameObject root;
        private readonly Mesh mesh;
        private readonly MeshRenderer renderer;
        private readonly Material material;

        internal SaberTrailVisual(RuntimeSession runtime, ContentKind content, uint hand, uint index, string name, TrailInfo trail,
            Color playerColor, int layer, SaberShaders shaders)
        {
            this.runtime = runtime;
            this.content = content;
            this.hand = hand;
            this.playerColor = SaberShaders.Rgba(playerColor);
            Definition = trail;
            Name = name;
            Index = index;
            paint = trail.Paint;
            alphaBlend = trail.Blend == TrailBlend.Alpha;

            material = CreateMaterial(shaders, name, alphaBlend);

            mesh = new Mesh { name = $"ScriptSaber trail {name}" };
            mesh.MarkDynamic();
            root = new GameObject($"{ObjectName} {name}") { layer = layer };
            root.SetActive(false);
            try
            {
                var filter = root.AddComponent<MeshFilter>();
                filter.sharedMesh = mesh;
                renderer = root.AddComponent<MeshRenderer>();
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

        internal static Material CreateMaterial(SaberShaders shaders, string name, bool alphaBlend)
        {
            var material = new Material(shaders.TrailShader()) { name = $"{name} trail material" };
            // Additive writes RGBA in one pass; alpha overlays RGB and adds Bloom alpha in the second pass.
            material.SetFloat("_DstBlend", (float)(alphaBlend ? BlendMode.OneMinusSrcAlpha : BlendMode.One));
            material.SetFloat("_ColorMask", (float)(alphaBlend
                ? ColorWriteMask.Red | ColorWriteMask.Green | ColorWriteMask.Blue
                : ColorWriteMask.All));
            material.SetFloat("_BloomMask", alphaBlend ? (float)ColorWriteMask.Alpha : 0f);
            material.renderQueue = (int)RenderQueue.Transparent;
            return material;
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
            if (renderer == null || mesh == null || mesh.vertexCount == 0)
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
            mesh.Clear();
        }

        internal unsafe void Update(Vector3 bottom, Vector3 tip, float time, Camera? camera, FrameSample? sample)
        {
            var pose = new TrailFrame
            {
                Time = time,
                BottomX = bottom.x,
                BottomY = bottom.y,
                BottomZ = bottom.z,
                TipX = tip.x,
                TipY = tip.y,
                TipZ = tip.z,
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

            sectionCount = runtime.Geometry(content, hand, Index, pose, &projection, ref sections);
            Now = time;
            if (ages.Length < sections.Length)
            {
                Array.Resize(ref ages, sections.Length);
                Array.Resize(ref samples, sections.Length);
            }
            bool solid = GradientStopCount == 0;
            int colorCount = solid ? 1 : sectionCount;
            if (solid)
                ages[0] = 0f;
            else
                for (int index = 0; index < sectionCount; index++)
                    ages[index] = sections[index].Age;
            if (colorCount > 0)
                runtime.TrailColors(Index, sample, playerColor, ages, samples, colorCount, content);

            Color color = solid ? SaberShaders.ColorFromSrgb(samples[0].Color) : Color.white;
            float emission = Definition.Emission;
            if (emission != 1f)
                color = QualitySettings.activeColorSpace == ColorSpace.Linear
                    ? (color.linear * emission).gamma : color * emission;
            color.a = alphaBlend || !solid ? 1f : samples[0].BloomAlpha;
            material.SetColor("_Color", color);
            Rebuild();
        }

        private void Rebuild()
        {
            positions.Clear();
            tangents.Clear();
            colors.Clear();
            uvs.Clear();
            triangles.Clear();
            mesh.Clear();
            if (sectionCount == 0)
                return;

            for (int index = 0; index < sectionCount; index++)
            {
                AddSection(sections[index]);
                AddSampleColor(index);
                AddSampleColor(index);
            }

            IndexFormat indexFormat = positions.Count > 65535 ? IndexFormat.UInt32 : IndexFormat.UInt16;
            if (mesh.indexFormat != indexFormat)
                mesh.indexFormat = indexFormat;
            mesh.SetVertices(positions);
            mesh.SetTangents(tangents);
            mesh.SetColors(colors);
            if (alphaBlend)
                mesh.SetUVs(0, uvs);
            mesh.SetTriangles(triangles, 0, true);
            if (Definition.Kind == TrailKind.Line)
            {
                // The vertices sit on the center line; the shader moves them up to half the width away.
                Bounds bounds = mesh.bounds;
                bounds.Expand(Definition.Width);
                mesh.bounds = bounds;
            }
        }

        private void AddSection(TrailSection section)
        {
            int next = positions.Count;
            float halfWidth = Definition.Kind == TrailKind.Line ? Definition.Width * 0.5f : 0f;
            positions.Add(new Vector3(section.FirstX, section.FirstY, section.FirstZ));
            positions.Add(new Vector3(section.SecondX, section.SecondY, section.SecondZ));
            tangents.Add(new Vector4(section.DirectionX, section.DirectionY, section.DirectionZ, -halfWidth));
            tangents.Add(new Vector4(section.DirectionX, section.DirectionY, section.DirectionZ, halfWidth));
            if (section.JoinsPrevious != 0)
            {
                triangles.Add(next - 2);
                triangles.Add(next - 1);
                triangles.Add(next);
                triangles.Add(next);
                triangles.Add(next - 1);
                triangles.Add(next + 1);
            }
        }

        private void AddSampleColor(int index)
        {
            float intensity = sections[index].Intensity;
            if (GradientStopCount == 0)
            {
                colors.Add(new Color(intensity, intensity, intensity, intensity));
                if (alphaBlend)
                    uvs.Add(new Vector2(samples[0].BloomAlpha, 0f));
                return;
            }
            TrailColorSample sampled = samples[index];
            Color value = SaberShaders.ColorFromSrgb(sampled.Color);
            if (QualitySettings.activeColorSpace == ColorSpace.Linear) value = value.linear;
            value.r *= intensity;
            value.g *= intensity;
            value.b *= intensity;
            if (alphaBlend)
            {
                value.a = intensity;
                uvs.Add(new Vector2(sampled.BloomAlpha, 0f));
            }
            else
            {
                value.a = sampled.BloomAlpha * intensity;
            }
            colors.Add(value);
        }

        public void Dispose()
        {
            Object.Destroy(root);
            Object.Destroy(mesh);
            Object.Destroy(material);
        }
    }
}
