using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Newtonsoft.Json.Linq;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber.TestHarness
{
    /// <summary>
    /// The expected saber that the product mod should build, derived from the trial input with the
    /// shared core. This is the only source of part, frame color, and trail expectations.
    /// </summary>
    internal sealed class SaberExpectation
    {
        private SaberExpectation(IReadOnlyList<PartExpectation> parts, FrameProgram? frameProgram,
            IReadOnlyList<TrailDefinition> trails, IReadOnlyList<RequiredPartPixels> requirePixels)
        {
            Parts = parts;
            FrameProgram = frameProgram;
            Trails = trails;
            RequiredPixels = requirePixels;
        }

        internal IReadOnlyList<PartExpectation> Parts { get; }
        internal FrameProgram? FrameProgram { get; }
        internal IReadOnlyList<TrailDefinition> Trails { get; }
        internal IReadOnlyList<RequiredPartPixels> RequiredPixels { get; }

        /// <summary>
        /// The stored color of every part at one hand's measured speed. A part updated by the frame
        /// program uses that update as a fixed color; every other part keeps its base material.
        /// </summary>
        internal MaterialExpectation?[] MaterialsAt(float? speed)
        {
            var frameColors = new uint?[Parts.Count];
            if (FrameProgram != null && speed.HasValue && FrameProgram.ValidSpeed(speed.Value))
            {
                FrameUpdate[] updates = FrameProgram.CreateUpdateBuffer();
                int updateCount = FrameProgram.Evaluate(speed.Value, updates);
                for (int index = 0; index < updateCount; index++)
                {
                    if (updates[index].TargetKind != 0 || updates[index].ColorKind != 0)
                        continue;
                    uint meshIndex = updates[index].TargetIndex;
                    if (meshIndex >= frameColors.Length)
                        throw new InvalidOperationException("Native EvaluateFrame returned an invalid mesh color.");
                    frameColors[meshIndex] = updates[index].Color0;
                }
            }

            var materials = new MaterialExpectation?[Parts.Count];
            for (int index = 0; index < Parts.Count; index++)
            {
                BladeMaterial material = Parts[index].Material;
                materials[index] = frameColors[index] is uint color
                    ? new MaterialExpectation(BladeColorSource.FixedSrgb, (int)((color >> 16) & 0xFF),
                        (int)((color >> 8) & 0xFF), (int)(color & 0xFF), material.Emission)
                    : new MaterialExpectation(material);
            }
            return materials;
        }

        internal FrameUpdate?[] TrailUpdatesAt(float? speed)
        {
            var frameUpdates = new FrameUpdate?[Trails.Count];
            if (FrameProgram != null && speed.HasValue && FrameProgram.ValidSpeed(speed.Value))
            {
                FrameUpdate[] updates = FrameProgram.CreateUpdateBuffer();
                int updateCount = FrameProgram.Evaluate(speed.Value, updates);
                for (int index = 0; index < updateCount; index++)
                {
                    if (updates[index].TargetKind != 1)
                        continue;
                    uint trailIndex = updates[index].TargetIndex;
                    if (trailIndex >= frameUpdates.Length)
                        throw new InvalidOperationException("Native EvaluateFrame returned an invalid trail update.");
                    frameUpdates[trailIndex] = updates[index];
                }
            }
            return frameUpdates;
        }

        /// <summary>
        /// Samples a static trail gradient at the given ages. Player color is supplied as sRGB bytes.
        /// </summary>
        internal NativeMethods.TrailColorSample[]? TrailSamplesAt(
            int trailIndex,
            float[] ages,
            uint playerColorSrgb,
            IReadOnlyList<TrailStop>? gradient = null)
        {
            gradient ??= Trails[trailIndex].Gradient;
            return gradient == null
                ? null
                : TrailSampling.Sample(gradient, ages, playerColorSrgb,
                    Trails[trailIndex].Material.Emission);
        }

        internal static IReadOnlyList<TrailStop>? TrailStops(FrameUpdate update)
        {
            if (update.ColorKind != 1 || update.StopCount < 2 || update.StopCount > 4)
                return null;
            uint[] colors = { update.Color0, update.Color1, update.Color2, update.Color3 };
            float[] positions = { update.Position0, update.Position1, update.Position2, update.Position3 };
            var stops = new TrailStop[update.StopCount];
            for (int index = 0; index < stops.Length; index++)
            {
                uint color = colors[index];
                stops[index] = color == 0x01000000
                    ? new TrailStop(positions[index], BladeColorSource.PlayerColor, 0, 0, 0)
                    : new TrailStop(positions[index], BladeColorSource.FixedSrgb,
                        (byte)(color >> 16), (byte)(color >> 8), (byte)color);
            }
            return stops;
        }

        /// <summary>
        /// The stored color of every trail at one hand's measured speed. A trail updated by the frame
        /// program uses that update as a fixed color; every other trail keeps its base material.
        /// </summary>
        internal MaterialExpectation?[] TrailMaterialsAt(float? speed)
        {
            FrameUpdate?[] frameUpdates = TrailUpdatesAt(speed);
            var materials = new MaterialExpectation?[Trails.Count];
            for (int index = 0; index < Trails.Count; index++)
            {
                BladeMaterial material = Trails[index].Material;
                materials[index] = frameUpdates[index] is FrameUpdate update && update.ColorKind == 0
                    ? new MaterialExpectation(BladeColorSource.FixedSrgb, (int)((update.Color0 >> 16) & 0xFF),
                        (int)((update.Color0 >> 8) & 0xFF), (int)(update.Color0 & 0xFF), material.Emission)
                    : new MaterialExpectation(material);
            }
            return materials;
        }

        /// <summary>
        /// Opens the trial input with the core. Returns null when the core rejects the input or the
        /// input defines no parts. Required part names are checked against the opened definition.
        /// </summary>
        internal static SaberExpectation? Open(byte[] source, IReadOnlyList<RequiredPartPixels> requirePixels, double[]? overrides = null)
        {
            var definition = new SaberDefinitionBuffer();
            if (definition.Open(source, overrides) != null)
                return null;

            IReadOnlyList<NamedMesh> meshes = definition.BuildMeshes();
            if (meshes.Count == 0)
                return null;

            FrameProgram? program = definition.ReadFrameProgram();
            IReadOnlyList<TrailDefinition> trails = definition.ReadTrails();
            var frameTargets = new bool[meshes.Count];
            if (program != null)
            {
                // Every evaluation writes the same targets, including at zero speed.
                FrameUpdate[] updates = program.CreateUpdateBuffer();
                int updateCount = program.Evaluate(0f, updates);
                for (int index = 0; index < updateCount; index++)
                {
                    uint kind = updates[index].TargetKind;
                    uint target = updates[index].TargetIndex;
                    if (kind == 0)
                    {
                        if (target >= meshes.Count)
                            throw new InvalidOperationException("A frame update targets an unknown mesh.");
                        frameTargets[target] = true;
                    }
                    else if (kind == 1)
                    {
                        if (target >= trails.Count || trails[(int)target].Kind == TrailKind.Stock)
                            throw new InvalidOperationException("A frame update targets an unknown trail.");
                    }
                    else
                    {
                        throw new InvalidOperationException("A frame update has an unknown target kind.");
                    }
                }
            }

            var parts = new PartExpectation[meshes.Count];
            for (int index = 0; index < meshes.Count; index++)
                parts[index] = new PartExpectation(meshes[index], frameTargets[index]);
            foreach (RequiredPartPixels required in requirePixels)
            {
                if (!parts.Any(part => part.Kind == required.Kind && string.Equals(part.Name, required.Name, StringComparison.Ordinal)))
                    throw new InvalidDataException($"RequirePixels names a part this script does not contain: {required}");
            }
            return new SaberExpectation(parts, program, trails, requirePixels);
        }

        /// <summary>
        /// Reads the request's <c>requirePixels</c> array. Each entry is <c>blade.&lt;name&gt;</c> or
        /// <c>grip.&lt;name&gt;</c>; the shape and duplicates are rejected as invalid requests.
        /// </summary>
        internal static RequiredPartPixels[] ReadRequirePixels(JToken? value)
        {
            if (value == null || value.Type == JTokenType.Null)
                return Array.Empty<RequiredPartPixels>();
            if (!(value is JArray array))
                throw new InvalidDataException("requirePixels must be an array of part names.");

            var required = new List<RequiredPartPixels>(array.Count);
            foreach (JToken entry in array)
            {
                if (entry.Type != JTokenType.String)
                    throw new InvalidDataException("requirePixels entries must be part names.");
                string text = (string)entry!;
                MeshKind kind;
                string name;
                if (text.StartsWith("blade.", StringComparison.Ordinal))
                {
                    kind = MeshKind.Blade;
                    name = text.Substring("blade.".Length);
                }
                else if (text.StartsWith("grip.", StringComparison.Ordinal))
                {
                    kind = MeshKind.Grip;
                    name = text.Substring("grip.".Length);
                }
                else
                {
                    throw new InvalidDataException("requirePixels entries must start with blade. or grip.");
                }
                if (name.Length == 0)
                    throw new InvalidDataException("requirePixels entries must name a part after blade. or grip.");
                if (required.Any(candidate => candidate.Kind == kind && string.Equals(candidate.Name, name, StringComparison.Ordinal)))
                    throw new InvalidDataException($"requirePixels repeats the part {text}.");
                required.Add(new RequiredPartPixels(kind, name));
            }
            return required.ToArray();
        }

        internal object? ExpectedPartsJson => Parts.Select(part => part.ToJson()).ToArray();

        /// <summary>The core's part list in the order the product mod builds the meshes.</summary>
        internal sealed class PartExpectation
        {
            internal PartExpectation(NamedMesh mesh, bool usesFrameColor)
            {
                Name = mesh.Name;
                Kind = mesh.Kind;
                Mesh = mesh.Mesh;
                Material = mesh.Material;
                Surface = mesh.Surface;
                UsesFrameColor = usesFrameColor;
                BoundsMinMm = Bounds(mesh.Mesh, minimum: true);
                BoundsMaxMm = Bounds(mesh.Mesh, minimum: false);
                ExpectedSurface = mesh.Surface.HasValue ? new SurfaceExpectation(mesh.Surface.Value) : null;
            }

            internal string Name { get; }
            internal MeshKind Kind { get; }
            internal MeshBuffer Mesh { get; }
            internal BladeMaterial Material { get; }
            internal MeshSurface? Surface { get; }
            internal bool UsesFrameColor { get; }
            internal float[] BoundsMinMm { get; }
            internal float[] BoundsMaxMm { get; }
            internal SurfaceExpectation? ExpectedSurface { get; }

            internal object ToJson() => new
            {
                name = Name,
                kind = Kind == MeshKind.Blade ? "blade" : "grip",
                vertexCount = Mesh.Vertices.Count,
                indexCount = Mesh.Indices.Count,
                boundsMinMm = BoundsMinMm,
                boundsMaxMm = BoundsMaxMm,
                colorSource = Material.ColorSource == BladeColorSource.PlayerColor ? "context.playerColor" : "fixedSrgb",
                colorRgb = Material.ColorSource == BladeColorSource.PlayerColor
                    ? null : new[] { (int)Material.Red, (int)Material.Green, (int)Material.Blue },
                emission = Material.Emission,
                usesFrameColor = UsesFrameColor,
                surface = ExpectedSurface,
            };

            private static float[] Bounds(MeshBuffer mesh, bool minimum)
            {
                var bound = new Vector3(float.PositiveInfinity, float.PositiveInfinity, float.PositiveInfinity);
                if (!minimum)
                    bound = new Vector3(float.NegativeInfinity, float.NegativeInfinity, float.NegativeInfinity);
                ArraySegment<MeshVertex> vertices = mesh.Vertices;
                foreach (MeshVertex vertex in vertices)
                {
                    var point = new Vector3(vertex.X, vertex.Y, vertex.Z);
                    bound = minimum ? Vector3.Min(bound, point) : Vector3.Max(bound, point);
                }
                if (vertices.Count == 0)
                    bound = Vector3.zero;
                return new[] { bound.x * 1000f, bound.y * 1000f, bound.z * 1000f };
            }
        }
    }

    internal readonly struct RequiredPartPixels
    {
        internal RequiredPartPixels(MeshKind kind, string name)
        {
            Kind = kind;
            Name = name;
        }

        internal MeshKind Kind { get; }
        internal string Name { get; }

        public override string ToString() => (Kind == MeshKind.Blade ? "blade." : "grip.") + Name;
    }
}
