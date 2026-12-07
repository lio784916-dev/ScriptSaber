using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.Rendering;

namespace ScriptSaber.Unity
{
    internal sealed class UnityMeshAdapter
    {
        internal static Mesh Create(MeshBuffer source)
        {
            var mesh = new Mesh { name = "ScriptSaber mesh" };
            try
            {
                new UnityMeshAdapter().Populate(mesh, source);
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

        private Vector3[] positions = System.Array.Empty<Vector3>(), normals = System.Array.Empty<Vector3>();
        private Vector2[] uvs = System.Array.Empty<Vector2>();
        private Color32[] colors = System.Array.Empty<Color32>();
        private int[] triangles = System.Array.Empty<int>();

        internal void Populate(Mesh mesh, MeshBuffer source)
        {
            var sourceVertices = source.Vertices;
            var sourceIndices = source.Indices;
            MeshVertex[] vertices = sourceVertices.Array!;
            uint[] indices = sourceIndices.Array!;
            if (positions.Length != sourceVertices.Count) positions = new Vector3[sourceVertices.Count];
            if (normals.Length != sourceVertices.Count) normals = new Vector3[sourceVertices.Count];
            if (colors.Length != sourceVertices.Count) colors = new Color32[sourceVertices.Count];
            var white = new Color32(255, 255, 255, 255);
            if (uvs.Length != sourceVertices.Count) uvs = new Vector2[sourceVertices.Count];
            if (triangles.Length != sourceIndices.Count) triangles = new int[sourceIndices.Count];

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

            mesh.Clear();
            if (positions.Length > ushort.MaxValue && mesh.indexFormat != IndexFormat.UInt32)
                mesh.indexFormat = IndexFormat.UInt32;
            mesh.vertices = positions;
            mesh.normals = normals;
            mesh.uv = uvs;
            // The shaded and fallback materials multiply by vertex color.
            mesh.colors32 = colors;
            mesh.triangles = triangles;
        }
    }
}
