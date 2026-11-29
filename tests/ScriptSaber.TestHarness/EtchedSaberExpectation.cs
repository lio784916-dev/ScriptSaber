using System;
using System.Linq;
using Newtonsoft.Json.Linq;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    internal sealed class EtchedSaberExpectation
    {
        internal EtchedSaberExpectation(Vector3 bodyBounds, BladeMaterialExpectation bodyMaterial,
            BladeProfileExpectation bodyProfile, bool motion, bool full)
        {
            Motion = motion;
            Full = full;
            Handle = new CylinderExpectation(20f, 0f, -150f, 0f);
            Parts = new[]
            {
                new NamedMeshExpectation("body", MeshKind.Blade, bodyBounds, bodyMaterial, bodyProfile),
                Cylinder("rib", MeshKind.Blade, new CylinderExpectation(1.5f, 7f, 10f, 690f), "#275D88", 1.5f),
                Cylinder("handle", MeshKind.Grip, Handle, "#465369", 1f),
                Cylinder("collar", MeshKind.Grip, new CylinderExpectation(22f, 0f, -10f, -2f), "#C7A67A", full ? 1f : 1.15f),
            };
        }

        internal bool Motion { get; }
        internal bool Full { get; }
        internal CylinderExpectation Handle { get; }
        internal NamedMeshExpectation[] Parts { get; }

        internal BladeMaterialExpectation? MaterialAtSpeed(NamedMeshExpectation? part, float? speed)
        {
            bool isBody = part?.Name == "body";
            if (part == null || !(isBody && Full || part.Name == "rib" && Motion))
                return part?.Material;
            if (!speed.HasValue || !(speed.Value >= 0f) || float.IsInfinity(speed.Value))
                return null;

            double factor = Math.Min(speed.Value / 8d, 1d);
            (int R, int G, int B) rest = isBody ? (0x28, 0x63, 0xAD) : (0x27, 0x5D, 0x88);
            (int R, int G, int B) fast = isBody ? (0x52, 0xF4, 0xFF) : (0x80, 0xE8, 0xF2);
            int r = MixChannel(rest.R, fast.R, factor);
            int g = MixChannel(rest.G, fast.G, factor);
            int b = MixChannel(rest.B, fast.B, factor);
            return new BladeMaterialExpectation(new JObject
            {
                ["expectedColor"] = $"#{r:X2}{g:X2}{b:X2}",
                ["expectedEmission"] = part.Material.Emission,
            });
        }

        private static int MixChannel(int rest, int fast, double factor) =>
            (int)Math.Floor(rest + (fast - rest) * factor + 0.5d);

        private static NamedMeshExpectation Cylinder(string name, MeshKind kind, CylinderExpectation cylinder, string color,
            float emission) => new NamedMeshExpectation(name, kind, cylinder.BoundsMm,
                new BladeMaterialExpectation(new JObject { ["expectedColor"] = color, ["expectedEmission"] = emission }),
                cylinder: cylinder);
    }

    internal sealed class NamedMeshExpectation
    {
        internal NamedMeshExpectation(string name, MeshKind kind, Vector3 boundsMm, BladeMaterialExpectation material,
            BladeProfileExpectation? profile = null, CylinderExpectation? cylinder = null)
        {
            Name = name;
            Kind = kind;
            BoundsMm = boundsMm;
            Material = material;
            Profile = profile;
            Cylinder = cylinder;
        }

        internal string Name { get; }
        internal MeshKind Kind { get; }
        internal Vector3 BoundsMm { get; }
        internal BladeMaterialExpectation Material { get; }
        internal BladeProfileExpectation? Profile { get; }
        internal CylinderExpectation? Cylinder { get; }
    }

    internal sealed class CylinderExpectation
    {
        private const int SideCount = 32;
        private const float RingToleranceMetres = 0.00001f;
        private readonly float radius;
        private readonly float centerY;
        private readonly Vector3 min;
        private readonly Vector3 max;

        internal CylinderExpectation(float radiusMm, float centerYMm, float minZMm, float maxZMm)
        {
            radius = radiusMm / 1000f;
            centerY = centerYMm / 1000f;
            min = new Vector3(-radiusMm, centerYMm - radiusMm, minZMm) / 1000f;
            max = new Vector3(radiusMm, centerYMm + radiusMm, maxZMm) / 1000f;
            BoundsMm = new Vector3(radiusMm * 2f, radiusMm * 2f, maxZMm - minZMm);
        }

        internal Vector3 BoundsMm { get; }
        internal int VertexCount => 4 * (SideCount + 1);
        internal int IndexCount => 12 * SideCount;

        internal bool MatchesBounds(Bounds bounds) => MeshObservation.Near(bounds.min, min)
            && MeshObservation.Near(bounds.max, max);

        internal bool MatchesGeometry(Vector3[] vertices)
        {
            bool radial = vertices.All(vertex =>
            {
                float distance = new Vector2(vertex.x, vertex.y - centerY).magnitude;
                return (distance <= RingToleranceMetres || Math.Abs(distance - radius) <= RingToleranceMetres)
                    && (Math.Abs(vertex.z - min.z) <= RingToleranceMetres || Math.Abs(vertex.z - max.z) <= RingToleranceMetres);
            });
            return radial && RingAt(vertices, min.z) && RingAt(vertices, max.z);
        }

        private bool RingAt(Vector3[] vertices, float z) => Enumerable.Range(0, SideCount).All(index =>
        {
            float angle = index * 2f * Mathf.PI / SideCount;
            var expected = new Vector3(radius * Mathf.Cos(angle), centerY + radius * Mathf.Sin(angle), z);
            return vertices.Any(vertex => (vertex - expected).sqrMagnitude <= RingToleranceMetres * RingToleranceMetres);
        });
    }

    internal sealed class NamedMeshObservation : MeshObservation
    {
        private readonly GripStripeProbe? gripStripeProbe;

        internal NamedMeshObservation(Saber saber, SaberPartVisual part, Camera camera, Color? playerColor,
            NamedMeshExpectation? expected, BladeMaterialExpectation? expectedMaterial, bool poseIsCurrent, bool full)
        {
            Name = part.Name;
            Kind = part.Kind == MeshKind.Blade ? "blade" : "grip";
            ExpectedColor = expectedMaterial?.ColorSource;
            ExpectedEmission = expectedMaterial?.Emission;
            InspectMesh(saber, part.Renderer, camera, playerColor, expected?.BoundsMm, expectedMaterial,
                extendsBackwards: part.Kind == MeshKind.Grip, poseIsCurrent: poseIsCurrent,
                expectedProfile: expected?.Profile, expectedCylinder: expected?.Cylinder);
            if (full && part.Renderer.sharedMaterial is Material material && material != null)
                Surface = new SurfaceObservation(material, Name == "handle");
            if (full && Name == "handle" && InViewport)
                gripStripeProbe = GripStripeProbe.Project(camera, part.Renderer.transform);
        }

        public string Name { get; }
        public string Kind { get; }
        public string? ExpectedColor { get; }
        public float? ExpectedEmission { get; }
        public bool TracksSaber => TracksGame;
        public float? OriginErrorMm => RootErrorMm;
        public float? DirectionError => DirectionErrorDegrees;
        public float? AxialLengthMm => LengthMm;
        public BladePixelMeasurement? Pixels => DisplayPixels;
        public SurfaceObservation? Surface { get; }
        public GripStripeMeasurement? GripStripes { get; private set; }

        internal void MeasureNamedPixels(Color32[] pixels, int width, int height)
        {
            MeasureDisplayPixels(pixels, width, height);
            GripStripes = gripStripeProbe?.Measure(pixels, width, height);
        }
    }
}
