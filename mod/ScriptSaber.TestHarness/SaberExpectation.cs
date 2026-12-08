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
    internal sealed class SaberExpectation : IDisposable
    {
        private const string Id = "trial.scriptsaber";
        private readonly NativeMethods native;
        private readonly RuntimeSession runtime;
        private EvaluatedPaint[] paints = Array.Empty<EvaluatedPaint>();

        private SaberExpectation(NativeMethods native, RuntimeSession runtime, IReadOnlyList<RequiredPartPixels> requirePixels,
            SaberAppearance appearance)
        {
            this.native = native;
            this.runtime = runtime;
            RequiredPixels = requirePixels;
            Appearance = appearance;
            SaberInfo saber = runtime.Saber(RuntimeSession.Right);
            UsesStock = saber.StockTrail != 0;
            var parts = new PartExpectation[saber.MeshCount];
            var leftParts = new PartExpectation[saber.MeshCount];
            var trails = new List<TrailDefinition>();
            int initialUpdates = runtime.Evaluate(new FrameSample { Hand = RuntimeSession.Right }, ref paints);
            HasFrame = initialUpdates != 0;
            for (uint index = 0; index < saber.MeshCount; index++)
            {
                bool changes = paints.Take(initialUpdates).Any(paint => paint.Target == 0 && paint.Index == index);
                parts[index] = new PartExpectation(runtime, RuntimeSession.Right, index, changes);
                leftParts[index] = new PartExpectation(runtime, RuntimeSession.Left, index, changes);
            }
            for (uint index = 0; index < saber.TrailCount; index++)
            {
                TrailInfo trail = runtime.Trail(RuntimeSession.Right, index);
                if (trail.Visible != 0)
                    trails.Add(new TrailDefinition(index, runtime.Name(RuntimeSession.Right, 1, index), trail));
            }
            foreach (RequiredPartPixels required in requirePixels)
                if (!parts.Any(part => part.Kind == required.Kind && part.Name == required.Name))
                    throw new InvalidDataException($"RequirePixels names a part this script does not contain: {required}");

            Parts = parts;
            LeftParts = leftParts;
            Trails = trails;
        }

        internal IReadOnlyList<PartExpectation> Parts { get; }
        internal IReadOnlyList<PartExpectation> LeftParts { get; }
        internal bool HasFrame { get; }
        internal IReadOnlyList<TrailDefinition> Trails { get; }
        internal IReadOnlyList<RequiredPartPixels> RequiredPixels { get; }
        internal SaberAppearance Appearance { get; }
        internal bool UsesStock { get; }

        internal MaterialExpectation?[] MaterialsAt(float? speed, uint hand)
        {
            var colors = new ColorStop?[Parts.Count];
            int count = Evaluate(speed, hand);
            for (int index = 0; index < count; index++)
                if (paints[index].Target == 0)
                    colors[paints[index].Index] = paints[index].Paint.First;
            return Parts.Select((part, index) => colors[index] is ColorStop stop
                ? new MaterialExpectation(new TrailMaterial(stop, part.Material.Emission))
                : new MaterialExpectation(part.Material)).ToArray();
        }

        internal PaintInfo?[] TrailUpdatesAt(float? speed, uint hand = RuntimeSession.Right)
        {
            var result = new PaintInfo?[Trails.Count];
            int count = Evaluate(speed, hand);
            for (int trail = 0; trail < Trails.Count; trail++)
                for (int index = 0; index < count; index++)
                    if (paints[index].Target == 1 && paints[index].Index == Trails[trail].Index)
                        result[trail] = paints[index].Paint;
            return result;
        }

        internal MaterialExpectation?[] TrailMaterialsAt(float? speed, uint hand)
        {
            PaintInfo?[] frame = TrailUpdatesAt(speed, hand);
            return Trails.Select((trail, index) => new MaterialExpectation(frame[index] is PaintInfo paint
                ? new TrailMaterial(paint.First, trail.Material.Emission) : trail.Material)).ToArray();
        }

        internal TrailColorSample[] TrailSamplesAt(int trailIndex, float[] ages, uint playerColor, float speed, uint hand)
        {
            var result = new TrailColorSample[ages.Length];
            runtime.TrailColors(Trails[trailIndex].Index, new FrameSample { Hand = hand, Speed = speed },
                playerColor, ages, result, ages.Length);
            return result;
        }

        private int Evaluate(float? speed, uint hand) => speed.HasValue && RuntimeSession.ValidSpeed(speed.Value)
            ? runtime.Evaluate(new FrameSample { Hand = hand, Speed = speed.Value }, ref paints) : 0;

        internal static SaberExpectation? Open(byte[] source, IReadOnlyList<RequiredPartPixels> requirePixels,
            double[]? overrides = null, SaberAppearance appearance = default)
        {
            var native = new NativeMethods(Path.Combine(IPA.Utilities.UnityGame.InstallPath, "Libs", "Native", "scriptsaber.dll"));
            RuntimeSession? runtime = null;
            bool transferred = false;
            try
            {
                runtime = new RuntimeSession(native, HostKind.Vr);
                runtime.SyncCatalog(System.Text.Encoding.UTF8.GetBytes("[{\"id\":\"" + Id + "\",\"name\":\"Trial\"}]"));
                runtime.Select(Id);
                Status status = runtime.Register(Id, source);
                if (status == Status.InvalidSource)
                    return null;
                RuntimeSession.Check(status);
                string content = (string)JObject.Parse(System.Text.Encoding.UTF8.GetString(runtime.State()))["partContentIds"]![0]!;
                var state = new JObject
                {
                    ["version"] = 1,
                    ["parts"] = new JArray(Id, Id, Id),
                    ["adjustments"] = new JObject { [content] = appearance.Json(overrides) },
                };
                runtime.LoadState(System.Text.Encoding.UTF8.GetBytes(state.ToString(Newtonsoft.Json.Formatting.None)));
                if (runtime.Saber(RuntimeSession.Right).MeshCount == 0)
                    return null;
                var expectation = new SaberExpectation(native, runtime, requirePixels, appearance);
                transferred = true;
                return expectation;
            }
            finally
            {
                if (!transferred)
                {
                    runtime?.Dispose();
                    native.Dispose();
                }
            }
        }

        public void Dispose()
        {
            runtime.Dispose();
            native.Dispose();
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
            internal PartExpectation(RuntimeSession runtime, uint hand, uint index, bool usesFrameColor)
            {
                Name = runtime.Name(hand, 0, index);
                Mesh = runtime.Mesh(hand, index);
                Kind = Mesh.Info.Part;
                Material = runtime.Material(hand, index);
                UsesFrameColor = usesFrameColor;
                BoundsMinMm = Bounds(Mesh, minimum: true);
                BoundsMaxMm = Bounds(Mesh, minimum: false);
                ExpectedSurface = new SurfaceExpectation(Material);
            }

            internal string Name { get; }
            internal MeshKind Kind { get; }
            internal MeshBuffer Mesh { get; }
            internal MeshMaterial Material { get; }
            internal bool UsesFrameColor { get; }
            internal float[] BoundsMinMm { get; }
            internal float[] BoundsMaxMm { get; }
            internal SurfaceExpectation ExpectedSurface { get; }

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
                    ? null : new[] { (int)(byte)Material.Color, (int)(byte)(Material.Color >> 8), (int)(byte)(Material.Color >> 16) },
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
