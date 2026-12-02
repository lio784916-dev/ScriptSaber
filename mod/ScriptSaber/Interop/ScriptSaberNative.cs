using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

namespace ScriptSaber.Interop
{
    internal enum SaberParameterDimension
    {
        Scalar,
        Length,
        Angle,
        Time,
        Speed,
    }

    internal readonly struct SaberParameter
    {
        internal string Name { get; }
        internal string Label { get; }
        internal SaberParameterDimension Dimension { get; }
        internal double Default { get; }
        internal double Min { get; }
        internal double Max { get; }
        internal double Step { get; }

        internal SaberParameter(string name, string label, SaberParameterDimension dimension,
            double initial, double min, double max, double step)
        {
            Name = name;
            Label = label;
            Dimension = dimension;
            Default = initial;
            Min = min;
            Max = max;
            Step = step;
        }
    }

    internal sealed class SaberDefinitionBuffer
    {
        private static readonly Encoding MeshNameEncoding = new UTF8Encoding(false, true);
        private readonly object gate = new object();
        private byte[] definition = Array.Empty<byte>();
        private byte[] diagnostic = Array.Empty<byte>();
        private byte[] parameterBuffer = Array.Empty<byte>();
        private IReadOnlyList<SaberParameter> parameters = Array.Empty<SaberParameter>();
        private int definitionLength;

        // A failed Open leaves the last successfully opened definition available.
        internal SourceDiagnostic? Open(byte[] source, double[]? overrides = null)
        {
            if (source is null)
                throw new ArgumentNullException(nameof(source));
            lock (gate)
                return OpenLocked(source, overrides ?? Array.Empty<double>());
        }

        private unsafe SourceDiagnostic? OpenLocked(byte[] source, double[] overrides)
        {
            byte[] candidate = definition;
            byte[] candidateParameters = parameterBuffer;
            byte[] diagnosticBuffer = diagnostic;
            while (true)
            {
                NativeMethods.OpenResult result;
                NativeMethods.Status status;
                fixed (byte* sourcePtr = source)
                fixed (double* overridePtr = overrides)
                fixed (byte* definitionPtr = candidate)
                fixed (byte* parameterPtr = candidateParameters)
                fixed (byte* diagnosticPtr = diagnosticBuffer)
                {
                    status = NativeMethods.Open(
                        sourcePtr, new UIntPtr((uint)source.Length),
                        overridePtr, new UIntPtr((uint)overrides.Length),
                        definitionPtr, new UIntPtr((uint)candidate.Length),
                        parameterPtr, new UIntPtr((uint)candidateParameters.Length),
                        diagnosticPtr, new UIntPtr((uint)diagnosticBuffer.Length),
                        out result);
                }

                int requiredDefinition = NativeMethods.Length(result.DefinitionBytes);
                int requiredParameters = NativeMethods.Length(result.ParameterBytes);
                int requiredDiagnostic = NativeMethods.Length(result.DiagnosticBytes);
                switch (status)
                {
                    case NativeMethods.Status.Ok:
                        parameters = DecodeParameters(candidateParameters, requiredParameters);
                        parameterBuffer = candidateParameters;
                        definition = candidate;
                        definitionLength = requiredDefinition;
                        return null;
                    case NativeMethods.Status.InvalidSource:
                        diagnostic = diagnosticBuffer;
                        string message = Encoding.UTF8.GetString(diagnosticBuffer, 0, requiredDiagnostic);
                        return new SourceDiagnostic(
                            message, result.ByteOffset.ToUInt64(),
                            result.Line.ToUInt64(), result.Column.ToUInt64());
                    case NativeMethods.Status.BufferTooSmall:
                        if (requiredDefinition > candidate.Length || requiredParameters > candidateParameters.Length)
                        {
                            if (requiredDefinition > candidate.Length)
                                candidate = new byte[requiredDefinition];
                            if (requiredParameters > candidateParameters.Length)
                                candidateParameters = new byte[requiredParameters];
                            continue;
                        }
                        if (requiredDiagnostic > diagnosticBuffer.Length)
                        {
                            diagnosticBuffer = new byte[requiredDiagnostic];
                            continue;
                        }
                        throw new InvalidOperationException("Open reported insufficient buffer capacity without a larger size.");
                    default:
                        throw new InvalidOperationException($"Native Open failed: {status}.");
                }
            }
        }

        internal IReadOnlyList<SaberParameter> ReadParameters()
        {
            lock (gate)
            {
                EnsureDefinitionLocked();
                return parameters;
            }
        }

        private static IReadOnlyList<SaberParameter> DecodeParameters(byte[] bytes, int length)
        {
            if (length == 0)
                return Array.Empty<SaberParameter>();

            using var stream = new MemoryStream(bytes, 0, length, writable: false);
            using var reader = new BinaryReader(stream, MeshNameEncoding);
            uint count = reader.ReadUInt32();
            if (count == 0 || count > (stream.Length - stream.Position) / 44)
                throw new InvalidOperationException("Native Open returned an invalid parameter count.");
            var decoded = new SaberParameter[count];
            for (int index = 0; index < decoded.Length; index++)
            {
                uint dimension = reader.ReadUInt32();
                double initial = reader.ReadDouble();
                double min = reader.ReadDouble();
                double max = reader.ReadDouble();
                double step = reader.ReadDouble();
                string name = ReadParameterText(reader);
                string label = ReadParameterText(reader);
                if (dimension > (uint)SaberParameterDimension.Speed
                    || double.IsInfinity(min) || double.IsInfinity(max)
                    || !(min < max && initial >= min && initial <= max && step > 0 && step <= max - min))
                    throw new InvalidOperationException("Native Open returned invalid parameter metadata.");
                decoded[index] = new SaberParameter(name, label, (SaberParameterDimension)dimension, initial, min, max, step);
            }
            if (stream.Position != stream.Length)
                throw new InvalidOperationException("Native Open returned excess parameter metadata.");
            return Array.AsReadOnly(decoded);
        }

        private static string ReadParameterText(BinaryReader reader)
        {
            int length = reader.ReadInt32();
            if (length <= 0 || length > reader.BaseStream.Length - reader.BaseStream.Position)
                throw new InvalidOperationException("Native Open returned invalid parameter text.");
            return MeshNameEncoding.GetString(reader.ReadBytes(length));
        }

        internal IReadOnlyList<NamedMesh> BuildMeshes()
        {
            lock (gate)
            {
                EnsureDefinitionLocked();
                var meshes = new List<NamedMesh>();
                byte[] name = Array.Empty<byte>();
                for (uint index = 0; ReadMeshInfoLocked(index, ref name, out var info); index++)
                {
                    var mesh = new MeshBuffer(definition, definitionLength, index);
                    meshes.Add(new NamedMesh(
                        MeshNameEncoding.GetString(name, 0, NativeMethods.Length(info.NameBytes)),
                        info.Kind,
                        DecodeMaterial(info.ColorSrgb, info.Emission),
                        mesh,
                        ReadSurfaceLocked(index)));
                }
                return meshes;
            }
        }

        internal IReadOnlyList<TrailDefinition> ReadTrails()
        {
            lock (gate)
            {
                EnsureDefinitionLocked();
                var trails = new List<TrailDefinition>();
                byte[] name = Array.Empty<byte>();
                for (uint index = 0; ReadTrailInfoLocked(index, ref name, out var info); index++)
                {
                    if ((uint)info.Kind > (uint)TrailKind.Line
                        || (uint)info.Blend > (uint)TrailBlend.Alpha
                        || !Finite(info.Bottom) || !Finite(info.Top) || !Finite(info.Z)
                        || !Finite(info.Width) || !Finite(info.Duration) || !Finite(info.Opacity)
                        || !(info.Duration > 0f && info.Duration <= 2f)
                        || !(info.Opacity >= 0f && info.Opacity <= 1f))
                        throw new InvalidOperationException("Native TrailInfo returned invalid parameters.");
                    trails.Add(new TrailDefinition(
                        MeshNameEncoding.GetString(name, 0, NativeMethods.Length(info.NameBytes)),
                        (TrailKind)info.Kind,
                        info.Bottom, info.Top, info.Z, info.Width, info.Duration, info.Opacity,
                        DecodeMaterial(info.ColorSrgb, info.Emission), (TrailBlend)info.Blend,
                        ReadTrailGradientLocked(index)));
                }
                return trails;
            }
        }

        private unsafe IReadOnlyList<TrailStop>? ReadTrailGradientLocked(uint index)
        {
            NativeMethods.TrailGradientStop[] buffer = new NativeMethods.TrailGradientStop[4];
            NativeMethods.TrailGradientResult result;
            NativeMethods.Status status;
            fixed (byte* definitionPtr = definition)
            fixed (NativeMethods.TrailGradientStop* values = buffer)
            {
                status = NativeMethods.TrailGradient(definitionPtr, new UIntPtr((uint)definitionLength),
                    index, values, new UIntPtr((uint)buffer.Length), out result);
            }
            if (status == NativeMethods.Status.PartMissing)
                return null;
            int count = NativeMethods.Length(result.StopCount);
            if (status != NativeMethods.Status.Ok || count < 2 || count > buffer.Length)
                throw new InvalidOperationException($"Native TrailGradient returned an unexpected result: {status}.");
            var stops = new TrailStop[count];
            for (int slot = 0; slot < count; slot++)
            {
                NativeMethods.TrailGradientStop stop = buffer[slot];
                if (!Finite(stop.Position) || stop.Position < 0f || stop.Position > 1f
                    || !(stop.ColorSrgb == 0x01000000 || stop.ColorSrgb <= 0x00FFFFFF))
                    throw new InvalidOperationException("Native TrailGradient returned invalid stops.");
                stops[slot] = DecodeTrailStop(stop);
            }
            return stops;
        }

        private static TrailStop DecodeTrailStop(NativeMethods.TrailGradientStop stop)
        {
            if (stop.ColorSrgb == 0x01000000)
                return new TrailStop(stop.Position, BladeColorSource.PlayerColor, 0, 0, 0);
            return new TrailStop(stop.Position, BladeColorSource.FixedSrgb,
                (byte)(stop.ColorSrgb >> 16), (byte)(stop.ColorSrgb >> 8), (byte)stop.ColorSrgb);
        }

        private unsafe MeshSurface? ReadSurfaceLocked(uint index)
        {
            NativeMethods.Status status;
            MeshSurface surface;
            fixed (byte* definitionPtr = definition)
            {
                status = NativeMethods.MeshSurface(definitionPtr, new UIntPtr((uint)definitionLength), index, out surface);
            }
            if (status == NativeMethods.Status.PartMissing)
                return null;
            const SurfaceEffects known = SurfaceEffects.Stripes | SurfaceEffects.ColorNoise
                | SurfaceEffects.NormalNoise | SurfaceEffects.MatCap;
            if (status != NativeMethods.Status.Ok || surface.Effects == 0 || (surface.Effects & ~known) != 0
                || surface.LightCount > 2)
                throw new InvalidOperationException($"Native MeshSurface returned an unexpected result: {status}.");

            return surface;
        }

        internal unsafe FrameProgram? ReadFrameProgram()
        {
            lock (gate)
            {
                EnsureDefinitionLocked();
                byte[] program = Array.Empty<byte>();
                while (true)
                {
                    NativeMethods.FrameProgramResult result;
                    NativeMethods.Status status;
                    fixed (byte* definitionPtr = definition)
                    fixed (byte* programPtr = program)
                    {
                        status = NativeMethods.GetFrameProgram(definitionPtr, new UIntPtr((uint)definitionLength),
                            programPtr, new UIntPtr((uint)program.Length), out result);
                    }

                    if (status == NativeMethods.Status.PartMissing)
                        return null;
                    int required = NativeMethods.Length(result.ProgramBytes);
                    if (status == NativeMethods.Status.Ok && required > 0 && required <= program.Length
                        && result.MaxUpdates != UIntPtr.Zero)
                        return new FrameProgram(program, required, NativeMethods.Length(result.MaxUpdates));
                    if (status != NativeMethods.Status.BufferTooSmall || required <= program.Length)
                        throw new InvalidOperationException($"Native FrameProgram returned an unexpected result: {status}.");

                    program = new byte[required];
                }
            }
        }

        private unsafe bool ReadMeshInfoLocked(uint index, ref byte[] name, out NativeMethods.MeshInfoResult result)        {
            while (true)
            {
                NativeMethods.Status status;
                fixed (byte* definitionPtr = definition)
                fixed (byte* namePtr = name)
                {
                    status = NativeMethods.MeshInfo(definitionPtr, new UIntPtr((uint)definitionLength), index,
                        namePtr, new UIntPtr((uint)name.Length), out result);
                }

                if (status == NativeMethods.Status.PartMissing)
                    return false;
                int required = NativeMethods.Length(result.NameBytes);
                if (status == NativeMethods.Status.Ok && required > 0 && required <= name.Length
                    && (result.Kind == MeshKind.Blade || result.Kind == MeshKind.Grip))
                    return true;
                if (status != NativeMethods.Status.BufferTooSmall || required <= name.Length)
                    throw new InvalidOperationException($"Native MeshInfo returned an unexpected result: {status}.");

                name = new byte[required];
            }
        }

        private unsafe bool ReadTrailInfoLocked(uint index, ref byte[] name, out NativeMethods.TrailInfoResult result)
        {
            while (true)
            {
                NativeMethods.Status status;
                fixed (byte* definitionPtr = definition)
                fixed (byte* namePtr = name)
                {
                    status = NativeMethods.TrailInfo(definitionPtr, new UIntPtr((uint)definitionLength), index,
                        namePtr, new UIntPtr((uint)name.Length), out result);
                }

                if (status == NativeMethods.Status.PartMissing)
                    return false;
                int required = NativeMethods.Length(result.NameBytes);
                if (status == NativeMethods.Status.Ok && required > 0 && required <= name.Length)
                    return true;
                if (status != NativeMethods.Status.BufferTooSmall || required <= name.Length)
                    throw new InvalidOperationException($"Native TrailInfo returned an unexpected result: {status}.");

                name = new byte[required];
            }
        }

        private void EnsureDefinitionLocked()
        {
            if (definitionLength == 0)
                throw new InvalidOperationException("Open a definition before building a mesh.");
        }

        private static BladeMaterial DecodeMaterial(uint colorSrgb, float emission) => new BladeMaterial(
            colorSrgb == 0x01000000 ? BladeColorSource.PlayerColor : BladeColorSource.FixedSrgb,
            (byte)((colorSrgb >> 16) & 0xFF),
            (byte)((colorSrgb >> 8) & 0xFF),
            (byte)(colorSrgb & 0xFF),
            emission);

        private static bool Finite(float value) => !float.IsNaN(value) && !float.IsInfinity(value);
    }

    internal enum TrailKind : uint
    {
        Stock = 0,
        Plane = 1,
        Line = 2,
    }

    internal enum TrailBlend : uint
    {
        Additive = 0,
        Alpha = 1,
    }

    internal readonly struct TrailStop
    {
        internal TrailStop(float position, BladeColorSource colorSource, byte red, byte green, byte blue)
        {
            Position = position;
            ColorSource = colorSource;
            Red = red;
            Green = green;
            Blue = blue;
        }

        internal float Position { get; }
        internal BladeColorSource ColorSource { get; }
        internal byte Red { get; }
        internal byte Green { get; }
        internal byte Blue { get; }
    }

    internal readonly struct TrailDefinition
    {
        internal TrailDefinition(string name, TrailKind kind, float bottom, float top, float z, float width,
            float duration, float opacity, BladeMaterial material, TrailBlend blend,
            IReadOnlyList<TrailStop>? gradient)
        {
            Name = name;
            Kind = kind;
            Bottom = bottom;
            Top = top;
            Z = z;
            Width = width;
            Duration = duration;
            Opacity = opacity;
            Material = material;
            Blend = blend;
            Gradient = gradient;
        }

        internal string Name { get; }
        internal TrailKind Kind { get; }
        internal float Bottom { get; }
        internal float Top { get; }
        internal float Z { get; }
        internal float Width { get; }
        internal float Duration { get; }
        internal float Opacity { get; }
        internal BladeMaterial Material { get; }
        internal TrailBlend Blend { get; }
        internal IReadOnlyList<TrailStop>? Gradient { get; }
    }

    internal enum MeshKind : uint
    {
        Blade = 0,
        Grip = 1,
    }

    internal readonly struct NamedMesh
    {
        internal NamedMesh(string name, MeshKind kind, BladeMaterial material, MeshBuffer mesh, MeshSurface? surface)
        {
            Name = name;
            Kind = kind;
            Material = material;
            Mesh = mesh;
            Surface = surface;
        }

        internal string Name { get; }
        internal MeshKind Kind { get; }
        internal BladeMaterial Material { get; }
        internal MeshBuffer Mesh { get; }
        internal MeshSurface? Surface { get; }
    }

    [Flags]
    internal enum SurfaceEffects : uint
    {
        Stripes = 1,
        ColorNoise = 2,
        NormalNoise = 4,
        MatCap = 8,
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct SurfaceLight
    {
        internal float DirectionX;
        internal float DirectionY;
        internal float DirectionZ;
        internal float CosWidth;
        internal float Intensity;
        internal uint ColorSrgb;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MeshSurface
    {
        internal SurfaceEffects Effects;
        internal uint StripeAxis;
        internal uint StripeRepeat;
        internal uint StripeColorA;
        internal uint StripeColorB;
        internal uint ColorNoiseSeed;
        internal uint NormalNoiseSeed;
        internal uint MatCapColor;
        internal uint LightCount;
        internal float ColorNoiseScale;
        internal float NoiseRangeMin;
        internal float NoiseRangeMax;
        internal float NormalNoiseScale;
        internal float NormalHeight;
        internal SurfaceLight Light0;
        internal SurfaceLight Light1;
    }

    internal sealed class FrameProgram
    {
        private readonly byte[] bytes;
        private readonly int length;
        private readonly int updateCount;

        internal FrameProgram(byte[] bytes, int length, int updateCount)
        {
            if (length <= 0 || length > bytes.Length)
                throw new ArgumentOutOfRangeException(nameof(length));
            if (updateCount <= 0)
                throw new ArgumentOutOfRangeException(nameof(updateCount));
            this.bytes = bytes;
            this.length = length;
            this.updateCount = updateCount;
        }

        internal FrameUpdate[] CreateUpdateBuffer() => new FrameUpdate[updateCount];

        internal static bool ValidSpeed(float speed) => speed >= 0f && !float.IsInfinity(speed);

        // Evaluations sharing an output are serialized. Callers sharing an output must hold the
        // same lock while reading it, and across evaluation and reading to keep both together.
        internal unsafe int Evaluate(float speed, FrameUpdate[] updates)
        {
            if (!ValidSpeed(speed))
                throw new ArgumentOutOfRangeException(nameof(speed));
            if (updates is null)
                throw new ArgumentNullException(nameof(updates));
            if (updates.Length < updateCount)
                throw new ArgumentException("The frame color buffer is too small.", nameof(updates));

            NativeMethods.Status status;
            UIntPtr count;
            lock (updates)
            {
                fixed (byte* program = bytes)
                fixed (FrameUpdate* output = updates)
                {
                    status = NativeMethods.EvaluateFrame(program, new UIntPtr((uint)length), speed,
                        output, new UIntPtr((uint)updates.Length), out count);
                }
            }
            if (status != NativeMethods.Status.Ok || count != new UIntPtr((uint)updateCount))
                throw new InvalidOperationException($"Native EvaluateFrame returned an unexpected result: {status}.");

            return updateCount;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct FrameUpdate
    {
        internal uint TargetKind;
        internal uint TargetIndex;
        internal uint ColorKind;
        internal uint StopCount;
        internal uint Color0;
        internal uint Color1;
        internal uint Color2;
        internal uint Color3;
        internal float Position0;
        internal float Position1;
        internal float Position2;
        internal float Position3;
    }

    internal enum BladeColorSource
    {
        PlayerColor,
        FixedSrgb,
    }

    internal readonly struct BladeMaterial
    {
        internal BladeMaterial(BladeColorSource colorSource, byte red, byte green, byte blue, float emission)
        {
            ColorSource = colorSource;
            Red = red;
            Green = green;
            Blue = blue;
            Emission = emission;
        }

        internal BladeColorSource ColorSource { get; }
        internal byte Red { get; }
        internal byte Green { get; }
        internal byte Blue { get; }
        internal float Emission { get; }
    }

    internal readonly struct SourceDiagnostic
    {
        internal SourceDiagnostic(string message, ulong byteOffset, ulong line, ulong column)
        {
            Message = message;
            ByteOffset = byteOffset;
            Line = line;
            Column = column;
        }

        internal string Message { get; }
        internal ulong ByteOffset { get; }
        internal ulong Line { get; }
        internal ulong Column { get; }
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MeshVertex
    {
        internal float X;
        internal float Y;
        internal float Z;
        internal float NormalX;
        internal float NormalY;
        internal float NormalZ;
        internal float U;
        internal float V;
    }

    internal sealed class MeshBuffer
    {
        internal ArraySegment<MeshVertex> Vertices { get; }
        internal ArraySegment<uint> Indices { get; }

        internal unsafe MeshBuffer(byte[] definition, int definitionLength, uint index)
        {
            if (definitionLength < 0 || definitionLength > definition.Length)
                throw new ArgumentOutOfRangeException(nameof(definitionLength));

            MeshVertex[] vertices = Array.Empty<MeshVertex>();
            uint[] indices = Array.Empty<uint>();
            while (true)
            {
                NativeMethods.BuildResult result;
                NativeMethods.Status status;
                fixed (byte* definitionPtr = definition)
                fixed (MeshVertex* verticesPtr = vertices)
                fixed (uint* indicesPtr = indices)
                {
                    var length = new UIntPtr((uint)definitionLength);
                    var vertexCapacity = new UIntPtr((uint)vertices.Length);
                    var indexCapacity = new UIntPtr((uint)indices.Length);
                    status = NativeMethods.BuildMesh(definitionPtr, length, index, verticesPtr, vertexCapacity,
                        indicesPtr, indexCapacity, out result);
                }

                int requiredVertices = NativeMethods.Length(result.VertexCount);
                int requiredIndices = NativeMethods.Length(result.IndexCount);
                if (status == NativeMethods.Status.Ok)
                {
                    Vertices = new ArraySegment<MeshVertex>(vertices, 0, requiredVertices);
                    Indices = new ArraySegment<uint>(indices, 0, requiredIndices);
                    return;
                }
                if (status != NativeMethods.Status.BufferTooSmall)
                    throw new InvalidOperationException($"Native BuildMesh failed: {status}.");

                if (requiredVertices <= vertices.Length && requiredIndices <= indices.Length)
                    throw new InvalidOperationException("BuildMesh reported insufficient buffer capacity without larger counts.");
                if (requiredVertices > vertices.Length)
                    vertices = new MeshVertex[requiredVertices];
                if (requiredIndices > indices.Length)
                    indices = new uint[requiredIndices];
            }
        }
    }

    internal static unsafe class NativeMethods
    {
        private const string Library = "scriptsaber_core";

        internal enum Status : int
        {
            Ok = 0,
            BufferTooSmall = 1,
            InvalidSource = 2,
            InvalidDefinition = 3,
            InvalidArgument = 4,
            InternalError = 5,
            PartMissing = 6,
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct OpenResult
        {
            internal UIntPtr DefinitionBytes;
            internal UIntPtr ParameterBytes;
            internal UIntPtr DiagnosticBytes;
            internal UIntPtr ByteOffset;
            internal UIntPtr Line;
            internal UIntPtr Column;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct BuildResult
        {
            internal UIntPtr VertexCount;
            internal UIntPtr IndexCount;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct MeshInfoResult
        {
            internal UIntPtr NameBytes;
            internal MeshKind Kind;
            internal uint ColorSrgb;
            internal float Emission;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct TrailGradientStop
        {
            internal float Position;
            internal uint ColorSrgb;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct TrailGradientResult
        {
            internal UIntPtr StopCount;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct TrailColorSample
        {
            internal uint ColorSrgb;
            internal float BloomAlpha;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct FrameProgramResult
        {
            internal UIntPtr ProgramBytes;
            internal UIntPtr MaxUpdates;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct TrailInfoResult
        {
            internal UIntPtr NameBytes;
            internal TrailKind Kind;
            internal uint ColorSrgb;
            internal float Emission;
            internal float Duration;
            internal float Opacity;
            internal float Bottom;
            internal float Top;
            internal float Z;
            internal float Width;
            internal TrailBlend Blend;
        }

        internal static int Length(UIntPtr count) => checked((int)count.ToUInt64());

        [DllImport(Library, EntryPoint = "scriptsaber_open_v2", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status Open(
            byte* source, UIntPtr sourceLength,
            double* overrides, UIntPtr overrideCount,
            byte* definition, UIntPtr definitionCapacity,
            byte* parameters, UIntPtr parameterCapacity,
            byte* diagnostic, UIntPtr diagnosticCapacity,
            out OpenResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_mesh_info_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status MeshInfo(
            byte* definition, UIntPtr definitionLength, uint meshIndex,
            byte* name, UIntPtr nameCapacity, out MeshInfoResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_trail_info_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status TrailInfo(
            byte* definition, UIntPtr definitionLength, uint trailIndex,
            byte* name, UIntPtr nameCapacity, out TrailInfoResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_trail_gradient_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status TrailGradient(
            byte* definition, UIntPtr definitionLength, uint trailIndex,
            TrailGradientStop* stops, UIntPtr stopCapacity, out TrailGradientResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_trail_colors_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status TrailColors(
            TrailGradientStop* stops, uint stopCount,
            float* ages, UIntPtr ageCount,
            uint playerColorSrgb, float emission,
            TrailColorSample* samples, UIntPtr sampleCapacity,
            out UIntPtr count);

        [DllImport(Library, EntryPoint = "scriptsaber_build_mesh_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status BuildMesh(
            byte* definition, UIntPtr definitionLength, uint meshIndex,
            MeshVertex* vertices, UIntPtr vertexCapacity,
            uint* indices, UIntPtr indexCapacity,
            out BuildResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_frame_program_v3", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status GetFrameProgram(
            byte* definition, UIntPtr definitionLength,
            byte* program, UIntPtr programCapacity, out FrameProgramResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_evaluate_frame_v3", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status EvaluateFrame(
            byte* program, UIntPtr programLength, float speed,
            FrameUpdate* updates, UIntPtr updateCapacity, out UIntPtr updateCount);

        [DllImport(Library, EntryPoint = "scriptsaber_mesh_surface_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status MeshSurface(
            byte* definition, UIntPtr definitionLength, uint meshIndex, out MeshSurface result);
    }
}
