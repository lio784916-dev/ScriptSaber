using System;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber
{
    internal sealed class PreviewGridVisual : IDisposable
    {
        private const float StepMetres = 0.1f;
        private const int TopTick = 10;
        private const float HalfLineWidth = 0.0015f;
        private readonly GameObject root;
        private readonly Mesh mesh;
        private readonly Material lines, marks;
        private (int Min, int Max, float Depth, bool ShowMinorLines) geometry;

        internal Bounds MeshBounds => mesh.bounds;

        internal PreviewGridVisual(Transform parent, SaberShaders shaders)
        {
            root = new GameObject("ScriptSaber world grid") { layer = parent.gameObject.layer };
            root.SetActive(false);
            root.transform.SetParent(parent, false);
            mesh = new Mesh { name = root.name };
            root.AddComponent<MeshFilter>().sharedMesh = mesh;
            var renderer = root.AddComponent<MeshRenderer>();
            renderer.shadowCastingMode = ShadowCastingMode.Off;
            renderer.receiveShadows = false;
            lines = CreateMaterial(new Color32(0x52, 0x59, 0x62, 255));
            marks = CreateMaterial(new Color32(0x9b, 0xa4, 0xb0, 255));
            renderer.sharedMaterials = new[] { lines, marks };

            Material CreateMaterial(Color32 color)
            {
                // The solid surface writes depth so the curved UI behind it cannot cover the lines.
                var material = new Material(shaders.SurfaceShader()) { name = root.name };
                material.SetFloat("_GammaOutput", QualitySettings.activeColorSpace == ColorSpace.Gamma ? 1f : 0f);
                SaberShaders.SetBaseColor(material, color);
                return material;
            }
        }

        internal void SetGeometry(int minYTick, int maxYTick, float depth, float pixelsPerMetre)
        {
            // As in the projected grid, retain the reference lines when the minor lines would merge.
            bool showMinorLines = StepMetres * pixelsPerMetre >= 2f;
            var next = (minYTick, maxYTick, depth, showMinorLines);
            if (geometry == next) return;

            float minY = minYTick * StepMetres, maxY = maxYTick * StepMetres;
            float top = TopTick * StepMetres, halfMarkWidth = 2f * HalfLineWidth;
            var vertices = new List<Vector3>();
            var lineIndices = new List<int>();
            var markIndices = new List<int>();
            if (showMinorLines)
            {
                for (int tick = minYTick; tick <= maxYTick; tick++)
                {
                    float y = tick * StepMetres;
                    AddQuad(lineIndices, y - HalfLineWidth, y + HalfLineWidth, halfMarkWidth, top - halfMarkWidth);
                }
                for (int tick = 1; tick < TopTick; tick++)
                {
                    float z = tick * StepMetres;
                    AddQuad(lineIndices, minY, maxY, z - HalfLineWidth, z + HalfLineWidth);
                }
            }
            AddQuad(markIndices, minY, maxY, -halfMarkWidth, halfMarkWidth);
            AddQuad(markIndices, minY, maxY, top - halfMarkWidth, top + halfMarkWidth);

            mesh.Clear();
            mesh.SetVertices(vertices);
            mesh.subMeshCount = 2;
            mesh.SetTriangles(lineIndices, 0, false);
            mesh.SetTriangles(markIndices, 1, false);
            mesh.RecalculateBounds();
            geometry = next;

            void AddQuad(List<int> indices, float left, float right, float bottom, float upper)
            {
                int first = vertices.Count;
                vertices.Add(new Vector3(depth, left, bottom));
                vertices.Add(new Vector3(depth, right, bottom));
                vertices.Add(new Vector3(depth, right, upper));
                vertices.Add(new Vector3(depth, left, upper));
                // Surface culls back faces. Submit both windings for each two-triangle quad.
                indices.AddRange(new[] { first, first + 1, first + 2, first, first + 2, first + 3,
                    first, first + 2, first + 1, first, first + 3, first + 2 });
            }
        }

        internal void Show(Transform exhibit)
        {
            root.transform.localPosition = exhibit.localPosition;
            root.transform.localRotation = exhibit.localRotation;
            root.transform.localScale = exhibit.localScale;
            root.SetActive(exhibit.gameObject.activeSelf);
        }

        internal void Hide()
        {
            if (root != null) root.SetActive(false);
        }

        public void Dispose()
        {
            Hide();
            Object.Destroy(root);
            Object.Destroy(mesh);
            Object.Destroy(lines);
            Object.Destroy(marks);
        }
    }
}
