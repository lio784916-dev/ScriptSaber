using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class BladeProfileExpectation
    {
        private const float ScaleTolerance = 0.001f;
        private readonly Vector2 baseMinMetres;

        internal BladeProfileExpectation(JToken request)
        {
            if (!(request is JObject profile) || !(profile["baseMinMm"] is JArray minimum)
                || minimum.Count != 2 || minimum.Any(value => !IsNumber(value)))
                throw new InvalidDataException("The expected blade profile must supply baseMinMm with X and Y in millimeters.");

            BaseMinMm = minimum.Select(value => (float)value).ToArray();
            if (BaseMinMm.Any(value => !MeshObservation.Finite(value)))
                throw new InvalidDataException("The expected blade profile base minimum must contain finite coordinates.");
            baseMinMetres = new Vector2(BaseMinMm[0], BaseMinMm[1]) / 1000f;

            JToken? scale = profile["endScale"];
            if (!IsNumber(scale) || !((double)scale! > 0d && (double)scale! <= 1d) || (float)scale! <= 0f)
                throw new InvalidDataException("The expected blade profile endScale must be a number in (0, 1].");
            EndScale = (float)scale!;
        }

        public float[] BaseMinMm { get; }
        public float EndScale { get; }

        internal bool MatchesBounds(Vector3 min, Vector3 max, Vector3 dimensions)
        {
            Vector2 baseMax = baseMinMetres + new Vector2(dimensions.x, dimensions.y);
            Vector2 minXY = Vector2.Min(baseMinMetres, baseMinMetres * EndScale);
            Vector2 maxXY = Vector2.Max(baseMax, baseMax * EndScale);
            return MeshObservation.Near(min, new Vector3(minXY.x, minXY.y, 0f))
                && MeshObservation.Near(max, new Vector3(maxXY.x, maxXY.y, dimensions.z));
        }

        internal BladeProfileMeasurement Measure(Vector3[] vertices, int[] indices, Vector3 dimensions)
        {
            float planeTolerance = Math.Min(MeshObservation.BoundsToleranceMetres, dimensions.z * 0.25f);
            var minimum = new Vector3(float.PositiveInfinity, float.PositiveInfinity, float.PositiveInfinity);
            var maximum = new Vector3(float.NegativeInfinity, float.NegativeInfinity, float.NegativeInfinity);
            var baseMin = new Vector2(float.PositiveInfinity, float.PositiveInfinity);
            var baseMax = new Vector2(float.NegativeInfinity, float.NegativeInfinity);
            Vector2 tipMin = baseMin;
            Vector2 tipMax = baseMax;
            foreach (int index in indices)
            {
                Vector3 vertex = vertices[index];
                minimum = Vector3.Min(minimum, vertex);
                maximum = Vector3.Max(maximum, vertex);
                var point = new Vector2(vertex.x, vertex.y);
                if (OnPlane(vertex.z, 0f, planeTolerance))
                {
                    baseMin = Vector2.Min(baseMin, point);
                    baseMax = Vector2.Max(baseMax, point);
                }
                if (OnPlane(vertex.z, dimensions.z, planeTolerance))
                {
                    tipMin = Vector2.Min(tipMin, point);
                    tipMax = Vector2.Max(tipMax, point);
                }
            }

            var measurement = new BladeProfileMeasurement(baseMin, baseMax, tipMin, tipMax);
            Vector2 baseSize = baseMax - baseMin;
            Vector2 tipSize = tipMax - tipMin;
            if (!(baseSize.x > 0f && baseSize.y > 0f && tipSize.x > 0f && tipSize.y > 0f))
                return measurement;

            Vector2 scale = new Vector2(tipSize.x / baseSize.x, tipSize.y / baseSize.y);
            measurement.MeasuredEndScale = MeshObservation.Finite(scale.x) && MeshObservation.Finite(scale.y)
                ? new[] { scale.x, scale.y } : null;
            measurement.ContourMatches = CompareClosedContours(vertices, indices, minimum.z, maximum.z);
            var expectedBaseSize = new Vector2(dimensions.x, dimensions.y);
            Vector2 expectedBaseMax = baseMinMetres + expectedBaseSize;
            measurement.Matches = MatchesBounds(minimum, maximum, dimensions)
                && Near(baseMin, baseMinMetres) && Near(baseMax, expectedBaseMax) && Near(baseSize, expectedBaseSize)
                && Near(tipMin, baseMinMetres * EndScale) && Near(tipMax, expectedBaseMax * EndScale)
                && scale.x > 0f && scale.y > 0f && Math.Abs(scale.x - EndScale) <= ScaleTolerance
                && Math.Abs(scale.y - EndScale) <= ScaleTolerance
                && measurement.ContourMatches == true;
            return measurement;
        }

        private bool? CompareClosedContours(Vector3[] vertices, int[] indices, float rootZ, float tipZ)
        {
            if (indices.Length < 24 || indices.Length % 3 != 0)
                return null;

            // Unity has separate vertices at hard edges. Weld their positions before checking triangle adjacency.
            var positions = new Dictionary<Vector3, int>();
            var welded = new int[vertices.Length];
            for (int index = 0; index < vertices.Length; index++)
            {
                if (!positions.TryGetValue(vertices[index], out int unique))
                {
                    unique = index;
                    positions.Add(vertices[index], unique);
                }
                welded[index] = unique;
            }

            var edges = new Dictionary<(int, int), int>();
            var baseBoundary = new HashSet<(int, int)>();
            var tipBoundary = new HashSet<(int, int)>();
            for (int index = 0; index < indices.Length; index += 3)
            {
                int a = indices[index];
                int b = indices[index + 1];
                int c = indices[index + 2];
                Vector3 va = vertices[a];
                Vector3 vb = vertices[b];
                Vector3 vc = vertices[c];
                Vector3 area = Vector3.Cross(vb - va, vc - va);
                var cap = va.z == rootZ && vb.z == rootZ && vc.z == rootZ ? baseBoundary
                    : va.z == tipZ && vb.z == tipZ && vc.z == tipZ ? tipBoundary : null;
                if (!MeshObservation.Finite(area) || area.Equals(Vector3.zero)
                    || !AddEdge(welded[a], welded[b], cap) || !AddEdge(welded[b], welded[c], cap)
                    || !AddEdge(welded[c], welded[a], cap))
                    return null;
            }
            if (baseBoundary.Count < 3 || tipBoundary.Count < 3 || edges.Values.Any(directions => directions != 3))
                return null;
            if (baseBoundary.Count != tipBoundary.Count)
                return false;

            // The core computes tip XY with one f32 multiplication of each base coordinate.
            var unmatchedTip = new HashSet<(Vector2, Vector2)>(
                tipBoundary.Select(edge => (XY(vertices[edge.Item1]), XY(vertices[edge.Item2]))));
            foreach ((int a, int b) in baseBoundary)
            {
                Vector2 expectedA = XY(vertices[a]) * EndScale;
                Vector2 expectedB = XY(vertices[b]) * EndScale;
                if (!unmatchedTip.Remove((expectedA, expectedB)) && !unmatchedTip.Remove((expectedB, expectedA)))
                    return false;
            }
            return unmatchedTip.Count == 0;

            bool AddEdge(int from, int to, HashSet<(int, int)>? cap)
            {
                var edge = (Math.Min(from, to), Math.Max(from, to));
                int direction = from < to ? 1 : 2;
                edges.TryGetValue(edge, out int directions);
                if ((directions & direction) != 0)
                    return false;
                edges[edge] = directions | direction;
                // Cap diagonals occur twice. Only the edges shared with the sides remain.
                if (cap != null && !cap.Add(edge))
                    cap.Remove(edge);
                return true;
            }
        }

        private static Vector2 XY(Vector3 vertex) => new Vector2(vertex.x, vertex.y);

        private static bool IsNumber(JToken? token) => token?.Type == JTokenType.Integer || token?.Type == JTokenType.Float;

        private static bool OnPlane(float z, float plane, float tolerance) => Math.Abs(z - plane) <= tolerance;

        private static bool Near(Vector2 actual, Vector2 expected) =>
            Math.Abs(actual.x - expected.x) <= MeshObservation.BoundsToleranceMetres
            && Math.Abs(actual.y - expected.y) <= MeshObservation.BoundsToleranceMetres;
    }

    internal sealed class BladeProfileMeasurement
    {
        internal BladeProfileMeasurement(Vector2 baseMin, Vector2 baseMax, Vector2 tipMin, Vector2 tipMax)
        {
            BaseBoundsMinMm = Millimeters(baseMin);
            BaseBoundsMaxMm = Millimeters(baseMax);
            TipBoundsMinMm = Millimeters(tipMin);
            TipBoundsMaxMm = Millimeters(tipMax);
        }

        internal float[]? BaseBoundsMinMm { get; }
        internal float[]? BaseBoundsMaxMm { get; }
        internal float[]? TipBoundsMinMm { get; }
        internal float[]? TipBoundsMaxMm { get; }
        internal float[]? MeasuredEndScale { get; set; }
        internal bool? ContourMatches { get; set; }
        internal bool Matches { get; set; }

        private static float[]? Millimeters(Vector2 point)
        {
            Vector2 scaled = point * 1000f;
            return MeshObservation.Finite(scaled.x) && MeshObservation.Finite(scaled.y) ? new[] { scaled.x, scaled.y } : null;
        }
    }
}
