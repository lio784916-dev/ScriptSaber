using System.Collections.Generic;
using ScriptSaber.Interop;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Surface
{
    internal sealed class PartSurfaceObservation
    {
        private StripeProbe? stripeProbe;
        private StripeMeasurement? stripes;

        internal PartSurfaceObservation(PartObservation part, SurfaceExpectation? expected)
        {
            Part = part;
            var material = part.SharedMaterial;
            if (material != null && expected != null)
                Surface = new SurfaceComparison(part.MaterialShader, material, expected);
        }

        internal PartObservation Part { get; }
        internal SurfaceComparison? Surface { get; }
        internal bool SurfaceMatches => Surface?.Matches == true;
        internal bool StripesMatch => Part.ExpectedMaterial?.TextureKind != ColorTextureKind.Stripes
            || (stripes != null && (!stripes.Applicable || stripes.Matches));

        internal static int[] AppendTriangles(PartSurfaceObservation[] parts, List<Triangle> triangles)
        {
            var starts = new int[parts.Length];
            for (int index = 0; index < parts.Length; index++)
                starts[index] = parts[index].Part.AppendTriangles(triangles);
            return starts;
        }

        internal void AttachStripes(CameraSnapshot camera, int width, int height, IReadOnlyList<Triangle> occluders,
            int firstTriangle)
        {
            if (Part.ExpectedMaterial is MeshMaterial material && material.TextureKind == ColorTextureKind.Stripes)
            {
                var (vertices, normals, uvs, indices) = Part.WorldMesh;
                stripeProbe = StripeProbe.Create(camera, width, height, material, vertices, normals, uvs, indices,
                    firstTriangle, occluders);
            }
        }

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height)
        {
            Part.MeasureDisplayPixels(pixels, width, height);
            stripes = stripeProbe?.Measure(pixels, width, height);
        }

        internal object ToJson() => Part.ToJson(Surface, stripes);
    }
}
