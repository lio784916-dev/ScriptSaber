using System;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class TrailObservation
    {
        internal TrailObservation(SaberTrailVisual trail)
        {
            Name = trail.Definition.Name;
            Kind = trail.Definition.Kind.ToString().ToLowerInvariant();
            RendererInstanceId = trail.Renderer != null ? trail.Renderer.GetInstanceID() : 0;
            MeshInstanceId = trail.Mesh != null ? trail.Mesh.GetInstanceID() : 0;
            SampleCount = trail.SampleCount;
            RendererShown = trail.Renderer != null && trail.Renderer.enabled
                && trail.Renderer.gameObject.activeInHierarchy && trail.Renderer.sharedMaterial != null
                && trail.Mesh != null && trail.Mesh.vertexCount > 0;
            ColorRgba = new[] { trail.Color.r, trail.Color.g, trail.Color.b, trail.Color.a };

            Vector3[] vertices = trail.Mesh != null ? trail.Mesh.vertices : Array.Empty<Vector3>();
            if (vertices.Length > 0)
            {
                Vector3 min = vertices[0];
                Vector3 max = vertices[0];
                foreach (Vector3 vertex in vertices)
                {
                    min = Vector3.Min(min, vertex);
                    max = Vector3.Max(max, vertex);
                }
                LengthMm = (max - min).magnitude * 1000f;
            }
            if (trail.Definition.Kind == Interop.TrailKind.Line && vertices.Length >= 2)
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

        public string Name { get; }
        public string Kind { get; }
        public int RendererInstanceId { get; }
        public int MeshInstanceId { get; }
        public int SampleCount { get; }
        public bool RendererShown { get; }
        public float LengthMm { get; }
        public float WidthMm { get; }
        public float[] ColorRgba { get; }
    }
}
