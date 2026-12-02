using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class TrailObservation
    {
        internal TrailObservation(SaberTrailVisual trail)
        {
            Name = trail.Definition.Name;
            Kind = trail.Definition.Kind.ToString().ToLowerInvariant();
            Blend = trail.Definition.Blend.ToString().ToLowerInvariant();
            RendererInstanceId = trail.Renderer != null ? trail.Renderer.GetInstanceID() : 0;
            MeshInstanceId = trail.Mesh != null ? trail.Mesh.GetInstanceID() : 0;
            SortingOrder = trail.Renderer != null ? trail.Renderer.sortingOrder : 0;
            ShaderName = trail.Material != null && trail.Material.shader != null
                ? trail.Material.shader.name : string.Empty;
            PassCount = trail.Material != null ? trail.Material.passCount : 0;
            SampleCount = trail.SampleCount;
            RendererShown = trail.Renderer != null && trail.Renderer.enabled
                && trail.Renderer.gameObject.activeInHierarchy && trail.Renderer.sharedMaterial != null
                && trail.Mesh != null && trail.Mesh.vertexCount > 0;
            Color stored = trail.Material != null ? trail.Material.color : trail.Color;
            ColorRgba = new[] { stored.r, stored.g, stored.b, stored.a };
            Now = trail.Now;
            SampleTimes = new float[trail.SampleCount];
            for (int index = 0; index < SampleTimes.Length; index++)
                SampleTimes[index] = trail.SampleTime(index);
            Color[] meshColors = trail.Mesh != null ? trail.Mesh.colors : Array.Empty<Color>();
            VertexColors = meshColors.Select(color => new[] { color.r, color.g, color.b, color.a }).ToArray();

            Vector3[] vertices = trail.Mesh != null ? trail.Mesh.vertices : Array.Empty<Vector3>();
            BoundsCenter = trail.Mesh != null
                ? new[] { trail.Mesh.bounds.center.x, trail.Mesh.bounds.center.y, trail.Mesh.bounds.center.z }
                : new float[3];
            Vector2[] uvs = trail.Mesh != null ? trail.Mesh.uv : Array.Empty<Vector2>();
            VertexUvs = uvs.Select(uv => new[] { uv.x, uv.y }).ToArray();
            bool line = trail.Definition.Kind == Interop.TrailKind.Line;
            if (vertices.Length > 0)
            {
                LengthMm = PathLengthMm(vertices, line);
            }
            if (line && vertices.Length >= 2)
            {
                float total = 0f;
                int pairs = 0;
                for (int index = 0; index + 1 < vertices.Length; index += 2)
                {
                    total += Vector3.Distance(vertices[index], vertices[index + 1]);
                    pairs++;
                }
                if (pairs > 0)
                    WidthMm = total / pairs * 1000f;
            }
            else if (vertices.Length >= 2)
            {
                WidthMm = Vector3.Distance(vertices[0], vertices[1]) * 1000f;
            }
        }

        /// <summary>
        /// Sums the distance between the tracked points of adjacent history samples.
        /// A plane stores two vertices per sample and a line stores a pair per sample.
        /// </summary>
        private static float PathLengthMm(Vector3[] vertices, bool line)
        {
            int stride = line ? 2 : 4;
            var centers = new List<Vector3>();
            for (int index = 0; index + stride <= vertices.Length; index += stride)
            {
                centers.Add((vertices[index] + vertices[index + 1]) * 0.5f);
                if (!line)
                    centers.Add((vertices[index + 2] + vertices[index + 3]) * 0.5f);
            }
            float total = 0f;
            for (int index = 1; index < centers.Count; index++)
                total += Vector3.Distance(centers[index - 1], centers[index]);
            return total * 1000f;
        }

        public string Name { get; }
        public string Kind { get; }
        public string Blend { get; }
        public int RendererInstanceId { get; }
        public int MeshInstanceId { get; }
        public int SortingOrder { get; }
        public string ShaderName { get; }
        public int PassCount { get; }
        public int SampleCount { get; }
        public bool RendererShown { get; }
        public float LengthMm { get; }
        public float WidthMm { get; }
        public float[] ColorRgba { get; }
        public float[] BoundsCenter { get; }
        public float Now { get; }
        public float[] SampleTimes { get; }
        public float[][] VertexColors { get; }
        public float[][] VertexUvs { get; }
    }
}
