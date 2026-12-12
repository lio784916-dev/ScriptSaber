using System;
using System.Collections.Generic;
using UnityEngine;

namespace ScriptSaber.TestHarness.Observation
{
    internal static class TriangleGeometry
    {
        private const float SelfHitToleranceMetres = 0.0001f;

        /// <summary>
        /// The geometric normal of the triangle, oriented the same way as the supplied vertex normal
        /// so the front and back faces are not inverted by Unity's winding convention.
        /// </summary>
        internal static Vector3 FaceNormal(Triangle shape)
        {
            Vector3 normal = Vector3.Cross(shape.B - shape.A, shape.C - shape.A);
            if (normal.sqrMagnitude <= 0f)
                return Vector3.zero;
            return (Vector3.Dot(normal, shape.Normal) < 0f ? -normal : normal).normalized;
        }

        /// <summary>
        /// The midpoint of the triangle's level segment for the target coordinate. Only the two ends
        /// of the segment are kept; degenerate touches are ignored.
        /// </summary>
        internal static bool Segment(Triangle shape, float first, float second, float third, float target,
            out Vector3 point)
        {
            point = default;
            if ((first < target && second < target && third < target)
                || (first > target && second > target && third > target))
                return false;

            var crossings = new List<Vector3>(2);
            AddCrossing(shape.A, shape.B, first, second);
            AddCrossing(shape.B, shape.C, second, third);
            AddCrossing(shape.C, shape.A, third, first);
            if (crossings.Count < 2)
                return false;

            Vector3 start = crossings[0];
            Vector3 end = crossings[crossings.Count - 1];
            if ((start - end).sqrMagnitude <= 0f)
                return false;
            point = (start + end) * 0.5f;
            return true;

            void AddCrossing(Vector3 from, Vector3 to, float fromCoordinate, float toCoordinate)
            {
                if (fromCoordinate == toCoordinate)
                    return;
                float amount = (target - fromCoordinate) / (toCoordinate - fromCoordinate);
                if (!(amount >= 0f) || !(amount <= 1f))
                    return;
                crossings.Add(Vector3.LerpUnclamped(from, to, amount));
            }
        }

        internal static bool Intersect(Vector3 origin, Vector3 direction, Triangle triangle,
            out float distance, out float u, out float v)
        {
            distance = u = v = 0f;
            Vector3 edge1 = triangle.B - triangle.A;
            Vector3 edge2 = triangle.C - triangle.A;
            Vector3 cross = Vector3.Cross(direction, edge2);
            float determinant = Vector3.Dot(edge1, cross);
            if (Math.Abs(determinant) < 1e-12f)
                return false;

            float inverse = 1f / determinant;
            Vector3 offset = origin - triangle.A;
            u = Vector3.Dot(offset, cross) * inverse;
            if (u < 0f || u > 1f)
                return false;
            Vector3 other = Vector3.Cross(offset, edge1);
            v = Vector3.Dot(direction, other) * inverse;
            if (v < 0f || u + v > 1f)
                return false;
            distance = Vector3.Dot(edge2, other) * inverse;
            return distance > SelfHitToleranceMetres;
        }
    }

    internal readonly struct Triangle
    {
        internal Triangle(Vector3 a, Vector3 b, Vector3 c, Vector3 normal)
        {
            A = a;
            B = b;
            C = c;
            Normal = normal;
        }

        internal Vector3 A { get; }
        internal Vector3 B { get; }
        internal Vector3 C { get; }
        internal Vector3 Normal { get; }
    }
}
