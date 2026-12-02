using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.Rendering;

namespace ScriptSaber.Unity
{
    internal static class UnityMeshAdapter
    {
        internal static Mesh Create(MeshBuffer source)
        {
            var sourceVertices = source.Vertices;
            var sourceIndices = source.Indices;
            MeshVertex[] vertices = sourceVertices.Array!;
            uint[] indices = sourceIndices.Array!;
            var positions = new Vector3[sourceVertices.Count];
            var normals = new Vector3[sourceVertices.Count];
            var colors = new Color32[sourceVertices.Count];
            var white = new Color32(255, 255, 255, 255);
            var uvs = new Vector2[sourceVertices.Count];
            var triangles = new int[sourceIndices.Count];

            for (int index = 0; index < positions.Length; index++)
            {
                MeshVertex vertex = vertices[sourceVertices.Offset + index];
                positions[index] = new Vector3(vertex.X, vertex.Y, vertex.Z);
                colors[index] = white;
                normals[index] = new Vector3(vertex.NormalX, vertex.NormalY, vertex.NormalZ);
                uvs[index] = new Vector2(vertex.U, vertex.V);
            }
            for (int index = 0; index < triangles.Length; index++)
                triangles[index] = checked((int)indices[sourceIndices.Offset + index]);

            var mesh = new Mesh { name = "ScriptSaber mesh" };
            try
            {
                if (positions.Length > ushort.MaxValue)
                    mesh.indexFormat = IndexFormat.UInt32;
                mesh.vertices = positions;
                mesh.normals = normals;
                mesh.uv = uvs;
                // The shaded and fallback materials multiply by vertex color.
                mesh.colors32 = colors;
                mesh.triangles = triangles;
                return mesh;
            }
            catch
            {
                if (Application.isPlaying)
                    Object.Destroy(mesh);
                else
                    Object.DestroyImmediate(mesh);
                throw;
            }
        }
    }
}
