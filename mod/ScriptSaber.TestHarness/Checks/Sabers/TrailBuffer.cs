using System;
using System.Collections.Generic;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Sabers
{
    // Read the renderer's actual draw range and texture, independently of the runtime's CPU output.
    internal sealed class TrailBuffer
    {
        internal TrailBuffer(MeshRenderer? renderer)
        {
            if (renderer == null || !renderer.enabled) return;
            var mesh = renderer.GetComponent<MeshFilter>().sharedMesh;
            var texture = renderer.sharedMaterial.GetTexture("_Sections") as Texture2D;
            if (texture == null || texture.format != TextureFormat.RGBAFloat || texture.width != 4
                || mesh == null || mesh.vertexCount != (AbiConstants.MAX_TRAIL_SECTIONS - 1) * 4)
                throw new InvalidOperationException("Missing fixed trail buffers.");
            var indices = mesh.GetIndices(0);
            int count = indices.Length / 6 + 1;
            if (indices.Length % 6 != 0 || count < 2 || count > texture.height)
                throw new InvalidOperationException("Invalid trail draw range.");
            var rows = texture.GetPixels(0, 0, 4, count);
            Vertices = new Vector3[count * 2];
            Tangents = new Vector4[count * 2];
            Colors = new Color[count * 2];
            Uvs = new Vector2[count * 2];
            var triangles = new List<int>(indices.Length);
            for (int i = 0; i < count; i++)
            {
                var first = rows[i * 4];
                var second = rows[i * 4 + 1];
                var direction = rows[i * 4 + 2];
                Vertices[i * 2] = new Vector3(first.r, first.g, first.b);
                Vertices[i * 2 + 1] = new Vector3(second.r, second.g, second.b);
                Tangents[i * 2] = new Vector4(direction.r, direction.g, direction.b, -direction.a);
                Tangents[i * 2 + 1] = direction;
                Colors[i * 2] = Colors[i * 2 + 1] = rows[i * 4 + 3];
                Uvs[i * 2] = Uvs[i * 2 + 1] = new Vector2(second.a, 0f);
                if (first.a != 0f && (first.a != 1f || i == 0))
                    throw new InvalidOperationException("Invalid trail join.");
                if (i == 0) continue;
                for (int j = 0; j < 6; j++)
                {
                    int local = indices[(i - 1) * 6 + j] - (i - 1) * 4;
                    if (local != Triangle[j]) throw new InvalidOperationException("Invalid fixed quad.");
                    if (first.a != 0f) triangles.Add((i - 1) * 2 + local);
                }
            }
            Triangles = triangles.ToArray();
        }

        private static readonly int[] Triangle = { 0, 1, 2, 2, 1, 3 };
        internal Vector3[] Vertices { get; } = Array.Empty<Vector3>();
        internal Vector4[] Tangents { get; } = Array.Empty<Vector4>();
        internal Color[] Colors { get; } = Array.Empty<Color>();
        internal Vector2[] Uvs { get; } = Array.Empty<Vector2>();
        internal int[] Triangles { get; } = Array.Empty<int>();
    }
}
