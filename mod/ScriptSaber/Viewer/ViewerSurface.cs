using System.Collections.Generic;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;

namespace ScriptSaber.Viewer
{
    // Coordinates are local to the panel. HMUI bends the horizontal axis around (0, 0, -radius).
    internal sealed class ViewerSurface
    {
        private readonly List<Vector3> positions = new List<Vector3>();
        private readonly List<Color32> colors = new List<Color32>();
        private readonly List<Vector2> uv = new List<Vector2>();
        private readonly List<Vector2> logical = new List<Vector2>();
        private readonly List<Vector4> sdf = new List<Vector4>();
        private readonly List<Vector4> borderColors = new List<Vector4>();
        private readonly List<Vector2> meta = new List<Vector2>();
        private readonly List<int> indices = new List<int>();
        private readonly List<int> offsets = new List<int>();

        internal float Radius { get; set; }

        internal Vector3 Bend(float x, float y)
        {
            if (Radius <= 0f) return new Vector3(x, y, 0f);
            float angle = x / Radius;
            return new Vector3(Radius * Mathf.Sin(angle), y, Radius * (Mathf.Cos(angle) - 1f));
        }

        internal Vector2 Unbend(Vector3 point) => new Vector2(
            Radius > 0f ? Radius * Mathf.Atan2(point.x, point.z + Radius) : point.x, point.y);

        internal bool Intersect(Transform panel, Ray ray, out float distance, out Vector3 normal)
        {
            normal = -panel.forward;
            if (Radius <= 0f) return new Plane(normal, panel.position).Raycast(ray, out distance);

            // Keep the direction unnormalised in local space: the ray parameter is world distance.
            Vector3 origin = panel.InverseTransformPoint(ray.origin);
            Vector3 direction = panel.InverseTransformVector(ray.direction);
            origin.z += Radius;
            float a = direction.x * direction.x + direction.z * direction.z;
            float b = origin.x * direction.x + origin.z * direction.z;
            float c = origin.x * origin.x + origin.z * origin.z - Radius * Radius;
            float discriminant = b * b - a * c;
            distance = 0f;
            if (a <= 0f || discriminant < 0f) return false;
            // The visible side is the exit from the cylinder, facing its axis.
            distance = (Mathf.Sqrt(discriminant) - b) / a;
            if (distance <= 0f) return false;
            Vector3 radial = origin + distance * direction;
            radial.y = 0f;
            normal = -panel.worldToLocalMatrix.transpose.MultiplyVector(radial).normalized;
            return true;
        }

        internal void Populate(Mesh mesh, Rect rect, Vector2 size,
            (UiBatch[] Batches, UiVertex[] Vertices, uint[] Indices) data)
        {
            positions.Clear();
            colors.Clear();
            uv.Clear();
            logical.Clear();
            sdf.Clear();
            borderColors.Clear();
            meta.Clear();
            indices.Clear();
            offsets.Clear();
            foreach (UiBatch batch in data.Batches)
            {
                offsets.Add(indices.Count);
                for (uint i = batch.IndexOffset; i < batch.IndexOffset + batch.IndexCount; i += 6)
                {
                    UiVertex a = data.Vertices[data.Indices[i]];
                    UiVertex b = data.Vertices[data.Indices[i + 1]];
                    UiVertex c = data.Vertices[data.Indices[i + 2]];
                    UiVertex d = data.Vertices[data.Indices[i + 5]];
                    if (a.Kind == AbiConstants.UI_SOLID)
                    {
                        // A section line may run along the second edge instead of the first.
                        if (Mathf.Abs(d.X - a.X) > Mathf.Abs(b.X - a.X)) (a, b, c, d) = (b, c, d, a);
                        ExpandSolid(ref a, ref b, ref c, ref d);
                    }
                    float width = Mathf.Abs(b.X - a.X) * rect.width / size.x;
                    int segments = Radius > 0f ? Mathf.Max(1, Mathf.CeilToInt(width / 4f)) : 1;
                    Color32 color = SaberShaders.ColorFromSrgb(a.Color);
                    Vector4 borderColor = SaberShaders.ColorFromSrgb(a.BorderColor);
                    for (int j = 0; j <= segments; j++)
                    {
                        float t = (float)j / segments;
                        int n = positions.Count;
                        AddVertex(a, b, t, rect, size, color, borderColor);
                        AddVertex(d, c, t, rect, size, color, borderColor);
                        if (j == 0) continue;
                        indices.Add(n - 2); indices.Add(n); indices.Add(n + 1);
                        indices.Add(n - 2); indices.Add(n + 1); indices.Add(n - 1);
                    }
                }
            }
            offsets.Add(indices.Count);
            mesh.Clear();
            mesh.SetVertices(positions);
            mesh.SetColors(colors);
            mesh.SetUVs(0, uv);
            mesh.SetUVs(1, logical);
            mesh.SetUVs(2, sdf);
            mesh.SetUVs(3, borderColors);
            mesh.SetUVs(4, meta);
            mesh.subMeshCount = data.Batches.Length;
            for (int i = 0; i < data.Batches.Length; i++)
                mesh.SetIndices(indices, offsets[i], offsets[i + 1] - offsets[i], MeshTopology.Triangles, i, false);
            mesh.RecalculateBounds();
        }

        // Give the fragment shader room to cover pixels straddling a solid edge. For
        // solids the two unused glyph parameters carry the negative half extents.
        private static void ExpandSolid(ref UiVertex a, ref UiVertex b, ref UiVertex c, ref UiVertex d)
        {
            const float padding = 2f;
            var u = new Vector2(b.X - a.X, b.Y - a.Y);
            var v = new Vector2(d.X - a.X, d.Y - a.Y);
            var half = new Vector2(u.magnitude, v.magnitude) * 0.5f;
            u = u.normalized * padding;
            v = v.normalized * padding;
            Expand(ref a, -1f, -1f);
            Expand(ref b,  1f, -1f);
            Expand(ref c,  1f,  1f);
            Expand(ref d, -1f,  1f);

            void Expand(ref UiVertex p, float x, float y)
            {
                p.X += x * u.x + y * v.x;
                p.Y += x * u.y + y * v.y;
                p.U = x * (half.x + padding);
                p.V = y * (half.y + padding);
                p.SdfRange = -half.x;
                p.SdfEdge = -half.y;
            }
        }

        private void AddVertex(UiVertex a, UiVertex b, float t, Rect rect, Vector2 size, Color32 color, Vector4 borderColor)
        {
            float x = Mathf.Lerp(a.X, b.X, t);
            float y = Mathf.Lerp(a.Y, b.Y, t);
            positions.Add(Bend(rect.xMin + x * rect.width / size.x, rect.yMax - y * rect.height / size.y));
            logical.Add(new Vector2(x, y));
            colors.Add(color);
            uv.Add(new Vector2(Mathf.Lerp(a.U, b.U, t), Mathf.Lerp(a.V, b.V, t)));
            sdf.Add(new Vector4(a.SdfRange, a.SdfEdge, a.CornerRadius, a.BorderWidth));
            borderColors.Add(borderColor);
            meta.Add(new Vector2(a.Kind, 0f));
        }
    }
}
