namespace ScriptSaber.Geometry
{
    internal static class BladeMesh
    {
        // A rectangular prism points along +Z. Separate vertices on each face give it flat normals.
        internal static ((float X, float Y, float Z)[] Vertices, int[] Indices) Create(float width, float depth, float length)
        {
            float halfWidth = width / 2f;
            float halfDepth = depth / 2f;

            var a = (-halfWidth, -halfDepth, 0f);
            var b = (halfWidth, -halfDepth, 0f);
            var c = (halfWidth, halfDepth, 0f);
            var d = (-halfWidth, halfDepth, 0f);
            var e = (-halfWidth, -halfDepth, length);
            var f = (halfWidth, -halfDepth, length);
            var g = (halfWidth, halfDepth, length);
            var h = (-halfWidth, halfDepth, length);

            var vertices = new[] { a, d, c, b, e, f, g, h, a, e, h, d, b, c, g, f, a, b, f, e, d, h, g, c };
            var indices = new int[36];
            for (int face = 0; face < 6; face++)
            {
                int vertex = face * 4;
                int triangle = face * 6;
                indices[triangle] = vertex;
                indices[triangle + 1] = vertex + 1;
                indices[triangle + 2] = vertex + 2;
                indices[triangle + 3] = vertex;
                indices[triangle + 4] = vertex + 2;
                indices[triangle + 5] = vertex + 3;
            }

            return (vertices, indices);
        }
    }
}
