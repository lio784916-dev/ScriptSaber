using System;
using System.Collections.Generic;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber.Viewer
{
    internal sealed class PreviewGridVisual : IDisposable
    {
        private const float HalfLineWidth = 0.0015f;
        private readonly GameObject root;
        private readonly Mesh mesh;
        private readonly Material lines, marks;
        private (float Min, float Max, int Count) geometry;

        internal PreviewGridVisual(Transform parent, SaberShaders shaders)
        {
            root = new GameObject("ScriptSaber world grid") { layer = parent.gameObject.layer };
            root.SetActive(false);
            root.transform.SetParent(parent, false);
            mesh = new Mesh { name = root.name, indexFormat = IndexFormat.UInt32 };
            root.AddComponent<MeshFilter>().sharedMesh = mesh;
            var renderer = root.AddComponent<MeshRenderer>();
            renderer.shadowCastingMode = ShadowCastingMode.Off;
            renderer.receiveShadows = false;
            lines = CreateMaterial();
            marks = CreateMaterial();
            renderer.sharedMaterials = new[] { lines, marks };

            Material CreateMaterial()
            {
                var material = shaders.CreateSurfaceMaterial();
                material.name = root.name;
                return material;
            }
        }

        internal void Show(PreviewGridLine[] segments, float depth)
        {
            root.transform.localPosition = Vector3.right * depth;
            root.SetActive(true);
            var next = (segments[0].EndY, segments[0].StartY, segments.Length);
            if (geometry == next) return;

            SaberShaders.SetBaseColor(lines, SaberShaders.ColorFromSrgb(segments[2].Color));
            SaberShaders.SetBaseColor(marks, SaberShaders.ColorFromSrgb(segments[0].Color));
            var vertices = new List<Vector3>();
            var lineIndices = new List<int>();
            var markIndices = new List<int>();
            foreach (PreviewGridLine segment in segments)
            {
                bool marked = segment.Mark != 0;
                AddQuad(segment, marked ? markIndices : lineIndices, HalfLineWidth * (marked ? 2f : 1f));
            }

            mesh.Clear();
            mesh.SetVertices(vertices);
            mesh.subMeshCount = 2;
            mesh.SetTriangles(lineIndices, 0, false);
            mesh.SetTriangles(markIndices, 1, false);
            mesh.RecalculateBounds();
            geometry = next;

            void AddQuad(PreviewGridLine segment, List<int> indices, float halfWidth)
            {
                var start = new Vector3(segment.StartX, segment.StartY, segment.StartZ);
                var end = new Vector3(segment.EndX, segment.EndY, segment.EndZ);
                Vector3 side = Vector3.Cross(Vector3.right, end - start).normalized * halfWidth;
                int first = vertices.Count;
                vertices.Add(start - side);
                vertices.Add(end - side);
                vertices.Add(end + side);
                vertices.Add(start + side);
                // Surface culls back faces. Submit both windings for each two-triangle quad.
                indices.AddRange(new[] { first, first + 1, first + 2, first, first + 2, first + 3,
                    first, first + 2, first + 1, first, first + 3, first + 2 });
            }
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
