using System;
using System.Collections.Generic;
using System.Linq;
using Newtonsoft.Json;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Game;
using ScriptSaber.TestHarness.Observation;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Trails
{
    internal sealed class TrailObservation
    {
        internal TrailObservation(SaberTrailVisual trail, Saber saber, int rawSampleCount)
        {
            Name = trail.Name;
            Kind = trail.Definition.Kind.ToString().ToLowerInvariant();
            Blend = trail.Definition.Blend.ToString().ToLowerInvariant();
            RendererInstanceId = trail.Renderer != null ? trail.Renderer.GetInstanceID() : 0;
            MeshInstanceId = trail.Mesh != null ? trail.Mesh.GetInstanceID() : 0;
            SortingOrder = trail.Renderer != null ? trail.Renderer.sortingOrder : 0;
            ShaderName = trail.Material != null && trail.Material.shader != null
                ? trail.Material.shader.name : string.Empty;
            PassCount = trail.Material != null ? trail.Material.passCount : 0;
            BloomPassEnabled = trail.Material != null && trail.Material.GetFloat("_BloomMask") != 0f;
            SampleCount = trail.SampleCount;
            RawSampleCount = rawSampleCount;
            RendererShown = trail.Renderer != null && trail.Renderer.enabled
                && trail.Renderer.gameObject.activeInHierarchy && trail.Renderer.sharedMaterial != null
                && trail.Mesh != null && trail.Mesh.vertexCount > 0;
            Color stored = trail.Material != null ? trail.Material.color : Color.clear;
            ColorRgba = new[] { stored.r, stored.g, stored.b, stored.a };
            Now = trail.Now;
            if (trail.GradientStopCount > 0)
            {
                SampleAges = new float[trail.SampleCount];
                GradientStopPositions = new float[trail.GradientStopCount];
                for (int index = 0; index < GradientStopPositions.Length; index++)
                    GradientStopPositions[index] = trail.GradientStopPosition(index);
            }
            SampleTimes = new float[trail.SampleCount];
            for (int index = 0; index < SampleTimes.Length; index++)
            {
                SampleTimes[index] = trail.SampleTime(index);
                if (SampleAges != null)
                    SampleAges[index] = trail.SampleAge(index);
            }
            Color[] meshColors = trail.Mesh != null ? trail.Mesh.colors : Array.Empty<Color>();
            VertexColors = meshColors.Select(color => new[] { color.r, color.g, color.b, color.a }).ToArray();

            Vector3[] vertices = trail.Mesh != null ? trail.Mesh.vertices : Array.Empty<Vector3>();
            BoundsCenter = trail.Mesh != null
                ? new[] { trail.Mesh.bounds.center.x, trail.Mesh.bounds.center.y, trail.Mesh.bounds.center.z }
                : new float[3];
            Vector2[] uvs = trail.Mesh != null ? trail.Mesh.uv : Array.Empty<Vector2>();
            VertexUvs = uvs.Select(uv => new[] { uv.x, uv.y }).ToArray();
            int[] triangles = trail.Mesh != null ? trail.Mesh.triangles : Array.Empty<int>();
            IndexCount = triangles.Length;
            if (trail.Definition.Kind == Interop.TrailKind.Plane && trail.Renderer != null)
            {
                PlaneIndices = triangles;
                PlaneVertices = vertices.Select(trail.Renderer.transform.TransformPoint).ToArray();
            }
            Vector4[] tangents = trail.Mesh != null ? trail.Mesh.tangents : Array.Empty<Vector4>();
            bool line = trail.Definition.Kind == Interop.TrailKind.Line;
            int sectionCount = vertices.Length / 2;
            float totalWidth = 0f;
            float minWidth = float.PositiveInfinity;
            float maxWidth = 0f;
            float length = 0f;
            bool finite = UnityValues.Finite(Now) && vertices.Length == SampleCount * 2
                && tangents.Length == vertices.Length
                && IndexCount % 6 == 0 && IndexCount <= Math.Max(0, SampleCount - 1) * 6;
            for (int index = 0; index < SampleTimes.Length; index++)
                finite &= UnityValues.Finite(SampleTimes[index]) && SampleTimes[index] <= Now
                    && (index == 0 || SampleTimes[index] >= SampleTimes[index - 1]);
            for (int index = 0; index < vertices.Length; index++)
                finite &= UnityValues.Finite(vertices[index]);
            for (int index = 0; index < sectionCount && finite; index++)
            {
                Vector4 first = tangents[index * 2];
                Vector4 second = tangents[index * 2 + 1];
                float width;
                if (line)
                {
                    // Trail.shader expands each line section from its center by the signed half width in tangent.w.
                    var direction = new Vector3(first.x, first.y, first.z);
                    finite &= vertices[index * 2] == vertices[index * 2 + 1] && first.w < 0f && second.w == -first.w
                        && direction == new Vector3(second.x, second.y, second.z)
                        && Math.Abs(direction.magnitude - 1f) <= 1e-4f;
                    width = (second.w - first.w) * 1000f;
                }
                else
                {
                    finite &= first == Vector4.zero && second == Vector4.zero;
                    width = Vector3.Distance(vertices[index * 2], vertices[index * 2 + 1]) * 1000f;
                }
                finite &= UnityValues.Finite(width);
                totalWidth += width;
                minWidth = Math.Min(minWidth, width);
                maxWidth = Math.Max(maxWidth, width);
            }
            int previous = -1;
            for (int index = 0; index + 5 < triangles.Length; index += 6)
            {
                int first = triangles[index];
                if (first <= previous || (first & 1) != 0 || first > vertices.Length - 4
                    || triangles[index + 1] != first + 1 || triangles[index + 2] != first + 2
                    || triangles[index + 3] != first + 2 || triangles[index + 4] != first + 1
                    || triangles[index + 5] != first + 3)
                {
                    finite = false;
                    break;
                }
                Vector3 start = (vertices[first] + vertices[first + 1]) * 0.5f;
                Vector3 end = (vertices[first + 2] + vertices[first + 3]) * 0.5f;
                length += Vector3.Distance(start, end);
                previous = first;
            }
            LengthMm = length * 1000f;
            WidthMm = sectionCount > 0 ? totalWidth / sectionCount : 0f;
            MinimumWidthMm = sectionCount > 0 ? minWidth : 0f;
            MaximumWidthMm = maxWidth;
            MeshAndTimesValid = finite;
            if (vertices.Length >= 2)
            {
                Vector3 bottom = SaberMotion.VisualBottom(saber);
                Vector3 axis = (SaberMotion.VisualTop(saber) - bottom).normalized;
                Vector3 first = vertices[vertices.Length - 2];
                Vector3 second = vertices[vertices.Length - 1];
                if (line)
                    HeadAlignmentErrorMm = Vector3.Distance((first + second) * 0.5f,
                        bottom + axis * trail.Definition.Z) * 1000f;
                else
                    HeadAlignmentErrorMm = Math.Max(Vector3.Distance(first, bottom + axis * trail.Definition.Bottom),
                        Vector3.Distance(second, bottom + axis * trail.Definition.Top)) * 1000f;
            }
            else
                HeadAlignmentErrorMm = -1f;
        }

        internal float[]? GradientStopPositions { get; }
        public string Name { get; }
        public string Kind { get; }
        public string Blend { get; }
        public int RendererInstanceId { get; }
        public int MeshInstanceId { get; }
        public int SortingOrder { get; }
        public string ShaderName { get; }
        public int PassCount { get; }
        public bool BloomPassEnabled { get; }
        public int SampleCount { get; }
        public int RawSampleCount { get; }
        public int IndexCount { get; }
        public bool MeshAndTimesValid { get; }
        public float HeadAlignmentErrorMm { get; }
        public float MinimumWidthMm { get; }
        public float MaximumWidthMm { get; }
        public bool RendererShown { get; }
        public float LengthMm { get; }
        public float WidthMm { get; }
        public float[] ColorRgba { get; }
        public float[] BoundsCenter { get; }
        public float Now { get; }
        public float[] SampleTimes { get; }
        [JsonProperty(NullValueHandling = NullValueHandling.Ignore)]
        public float[]? SampleAges { get; }
        public float[][] VertexColors { get; }
        public float[][] VertexUvs { get; }
        internal Vector3[] PlaneVertices { get; } = Array.Empty<Vector3>();
        internal int[] PlaneIndices { get; } = Array.Empty<int>();
    }
}
