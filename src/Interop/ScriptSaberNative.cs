using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace ScriptSaber.Interop
{
    internal sealed class SaberDefinitionBuffer
    {
        private static readonly Encoding MeshNameEncoding = new UTF8Encoding(false, true);
        private readonly object gate = new object();
        private byte[] definition = Array.Empty<byte>();
        private byte[] diagnostic = Array.Empty<byte>();
        private int definitionLength;

        // A failed Open leaves the last successfully opened definition available.
        internal SourceDiagnostic? Open(byte[] source)
        {
            if (source is null)
                throw new ArgumentNullException(nameof(source));
            lock (gate)
                return OpenLocked(source);
        }

        private unsafe SourceDiagnostic? OpenLocked(byte[] source)
        {
            byte[] candidate = definition;
            byte[] diagnosticBuffer = diagnostic;
            while (true)
            {
                NativeMethods.OpenResult result;
                NativeMethods.Status status;
                fixed (byte* sourcePtr = source)
                fixed (byte* definitionPtr = candidate)
                fixed (byte* diagnosticPtr = diagnosticBuffer)
                {
                    status = NativeMethods.Open(
                        sourcePtr, new UIntPtr((uint)source.Length),
                        definitionPtr, new UIntPtr((uint)candidate.Length),
                        diagnosticPtr, new UIntPtr((uint)diagnosticBuffer.Length),
                        out result);
                }

                int requiredDefinition = NativeMethods.Length(result.DefinitionBytes);
                int requiredDiagnostic = NativeMethods.Length(result.DiagnosticBytes);
                switch (status)
                {
                    case NativeMethods.Status.Ok:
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
                        if (requiredDefinition > candidate.Length)
                        {
                            candidate = new byte[requiredDefinition];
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

        internal void Build(MeshBuffer output) => Build(output, readMaterial: false);

        internal void Build(MeshBuffer output, out BladeMaterial material) =>
            material = Build(output, readMaterial: true);

        internal IReadOnlyList<NamedMesh> BuildMeshes()
        {
            lock (gate)
            {
                EnsureDefinitionLocked();
                var meshes = new List<NamedMesh>();
                byte[] name = Array.Empty<byte>();
                for (uint index = 0; ReadMeshInfoLocked(index, ref name, out var info); index++)
                {
                    var mesh = new MeshBuffer();
                    mesh.BuildNamed(definition, definitionLength, index);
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

        private unsafe bool ReadMeshInfoLocked(uint index, ref byte[] name, out NativeMethods.MeshInfoResult result)
        {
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

        internal void Build(MeshBuffer blade, MeshBuffer handle, out BladeMaterial bladeMaterial, out BladeMaterial? handleMaterial)
        {
            if (blade is null)
                throw new ArgumentNullException(nameof(blade));
            if (handle is null)
                throw new ArgumentNullException(nameof(handle));
            if (ReferenceEquals(blade, handle))
                throw new ArgumentException("Use separate buffers for the blade and handle.", nameof(handle));

            lock (gate)
            {
                EnsureDefinitionLocked();
                BladeMaterial bladeAppearance = ReadBladeMaterialLocked();
                BladeMaterial? handleAppearance = ReadMaterialLocked(NativeMethods.Part.Handle);
                MeshBuffer.BuildPair(blade, handle, definition, definitionLength, handleAppearance.HasValue);
                bladeMaterial = bladeAppearance;
                handleMaterial = handleAppearance;
            }
        }

        private BladeMaterial Build(MeshBuffer output, bool readMaterial)
        {
            if (output is null)
                throw new ArgumentNullException(nameof(output));
            lock (gate)
            {
                EnsureDefinitionLocked();
                BladeMaterial material = readMaterial ? ReadBladeMaterialLocked() : default;
                output.Build(definition, definitionLength);
                return material;
            }
        }

        private void EnsureDefinitionLocked()
        {
            if (definitionLength == 0)
                throw new InvalidOperationException("Open a definition before building a mesh.");
        }

        private BladeMaterial ReadBladeMaterialLocked() => ReadMaterialLocked(NativeMethods.Part.Blade)
            ?? throw new InvalidOperationException("Native Material returned no blade.");

        private unsafe BladeMaterial? ReadMaterialLocked(NativeMethods.Part part)
        {
            NativeMethods.Status status;
            NativeMethods.MaterialResult result;
            fixed (byte* bytes = definition)
            {
                var length = new UIntPtr((uint)definitionLength);
                status = part == NativeMethods.Part.Blade
                    ? NativeMethods.Material(bytes, length, out result)
                    : NativeMethods.PartMaterial(bytes, length, part, out result);
            }

            if (status == NativeMethods.Status.PartMissing && part == NativeMethods.Part.Handle)
                return null;
            if (status != NativeMethods.Status.Ok)
                throw new InvalidOperationException($"Native Material failed: {status}.");

            return DecodeMaterial(result.ColorSrgb, result.Emission);
        }

        private static BladeMaterial DecodeMaterial(uint colorSrgb, float emission) => new BladeMaterial(
            colorSrgb == 0x01000000 ? BladeColorSource.PlayerColor : BladeColorSource.FixedSrgb,
            (byte)((colorSrgb >> 16) & 0xFF),
            (byte)((colorSrgb >> 8) & 0xFF),
            (byte)(colorSrgb & 0xFF),
            emission);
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

        internal FrameColor[] CreateUpdateBuffer() => new FrameColor[updateCount];

        internal static bool ValidSpeed(float speed) => speed >= 0f && !float.IsInfinity(speed);

        // Evaluations sharing an output are serialized. Callers sharing an output must hold the
        // same lock while reading it, and across evaluation and reading to keep both together.
        internal unsafe int Evaluate(float speed, FrameColor[] updates)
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
                fixed (FrameColor* output = updates)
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
    internal struct FrameColor
    {
        internal uint MeshIndex;
        internal uint ColorSrgb;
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
        private static long lastLockOrder;
        private readonly object gate = new object();
        private readonly long lockOrder = Interlocked.Increment(ref lastLockOrder);
        private MeshVertex[] vertices = Array.Empty<MeshVertex>();
        private uint[] indices = Array.Empty<uint>();
        private int vertexCount;
        private int indexCount;

        internal ArraySegment<MeshVertex> Vertices
        {
            get
            {
                lock (gate)
                    return new ArraySegment<MeshVertex>(vertices, 0, vertexCount);
            }
        }

        internal ArraySegment<uint> Indices
        {
            get
            {
                lock (gate)
                    return new ArraySegment<uint>(indices, 0, indexCount);
            }
        }

        internal static void BuildPair(MeshBuffer blade, MeshBuffer handle, byte[] definition, int definitionLength, bool hasHandle)
        {
            MeshBuffer first = blade.lockOrder < handle.lockOrder ? blade : handle;
            MeshBuffer second = ReferenceEquals(first, blade) ? handle : blade;
            // Preserve the mesh pair even when other definitions use these same outputs.
            lock (first.gate)
            lock (second.gate)
            {
                blade.BuildLocked(definition, definitionLength, NativeMethods.Part.Blade);
                if (hasHandle)
                    handle.BuildLocked(definition, definitionLength, NativeMethods.Part.Handle);
                else
                {
                    handle.vertexCount = 0;
                    handle.indexCount = 0;
                }
            }
        }

        internal void Build(byte[] definition, int definitionLength)
        {
            lock (gate)
                BuildLocked(definition, definitionLength, NativeMethods.Part.Blade);
        }

        internal void BuildNamed(byte[] definition, int definitionLength, uint index)
        {
            lock (gate)
                BuildLocked(definition, definitionLength, NativeMethods.Part.Blade, index);
        }

        private unsafe void BuildLocked(byte[] definition, int definitionLength, NativeMethods.Part part, uint? index = null)
        {
            if (definitionLength < 0 || definitionLength > definition.Length)
                throw new ArgumentOutOfRangeException(nameof(definitionLength));

            MeshVertex[] candidateVertices = vertices;
            uint[] candidateIndices = indices;
            while (true)
            {
                NativeMethods.BuildResult result;
                NativeMethods.Status status;
                fixed (byte* definitionPtr = definition)
                fixed (MeshVertex* verticesPtr = candidateVertices)
                fixed (uint* indicesPtr = candidateIndices)
                {
                    var length = new UIntPtr((uint)definitionLength);
                    var vertexCapacity = new UIntPtr((uint)candidateVertices.Length);
                    var indexCapacity = new UIntPtr((uint)candidateIndices.Length);
                    if (index.HasValue)
                        status = NativeMethods.BuildMesh(definitionPtr, length, index.Value, verticesPtr, vertexCapacity,
                            indicesPtr, indexCapacity, out result);
                    else if (part == NativeMethods.Part.Blade)
                        status = NativeMethods.Build(definitionPtr, length, verticesPtr, vertexCapacity, indicesPtr,
                            indexCapacity, out result);
                    else
                        status = NativeMethods.BuildPart(definitionPtr, length, part, verticesPtr, vertexCapacity,
                            indicesPtr, indexCapacity, out result);
                }

                int requiredVertices = NativeMethods.Length(result.VertexCount);
                int requiredIndices = NativeMethods.Length(result.IndexCount);
                if (status == NativeMethods.Status.Ok)
                {
                    vertices = candidateVertices;
                    indices = candidateIndices;
                    vertexCount = requiredVertices;
                    indexCount = requiredIndices;
                    return;
                }
                if (status != NativeMethods.Status.BufferTooSmall)
                    throw new InvalidOperationException($"Native Build failed: {status}.");

                if (requiredVertices <= candidateVertices.Length && requiredIndices <= candidateIndices.Length)
                    throw new InvalidOperationException("Build reported insufficient buffer capacity without larger counts.");
                if (requiredVertices > candidateVertices.Length)
                    candidateVertices = new MeshVertex[requiredVertices];
                if (requiredIndices > candidateIndices.Length)
                    candidateIndices = new uint[requiredIndices];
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

        internal enum Part : uint
        {
            Blade = 0,
            Handle = 1,
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct OpenResult
        {
            internal UIntPtr DefinitionBytes;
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
        internal struct MaterialResult
        {
            internal uint ColorSrgb;
            internal float Emission;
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
        internal struct FrameProgramResult
        {
            internal UIntPtr ProgramBytes;
            internal UIntPtr MaxUpdates;
        }

        internal static int Length(UIntPtr count) => checked((int)count.ToUInt64());

        [DllImport(Library, EntryPoint = "scriptsaber_open_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status Open(
            byte* source, UIntPtr sourceLength,
            byte* definition, UIntPtr definitionCapacity,
            byte* diagnostic, UIntPtr diagnosticCapacity,
            out OpenResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_build_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status Build(
            byte* definition, UIntPtr definitionLength,
            MeshVertex* vertices, UIntPtr vertexCapacity,
            uint* indices, UIntPtr indexCapacity,
            out BuildResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_material_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status Material(
            byte* definition, UIntPtr definitionLength, out MaterialResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_build_part_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status BuildPart(
            byte* definition, UIntPtr definitionLength, Part part,
            MeshVertex* vertices, UIntPtr vertexCapacity,
            uint* indices, UIntPtr indexCapacity,
            out BuildResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_part_material_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status PartMaterial(
            byte* definition, UIntPtr definitionLength, Part part, out MaterialResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_mesh_info_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status MeshInfo(
            byte* definition, UIntPtr definitionLength, uint meshIndex,
            byte* name, UIntPtr nameCapacity, out MeshInfoResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_build_mesh_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status BuildMesh(
            byte* definition, UIntPtr definitionLength, uint meshIndex,
            MeshVertex* vertices, UIntPtr vertexCapacity,
            uint* indices, UIntPtr indexCapacity,
            out BuildResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_frame_program_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status GetFrameProgram(
            byte* definition, UIntPtr definitionLength,
            byte* program, UIntPtr programCapacity, out FrameProgramResult result);

        [DllImport(Library, EntryPoint = "scriptsaber_evaluate_frame_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status EvaluateFrame(
            byte* program, UIntPtr programLength, float speed,
            FrameColor* updates, UIntPtr updateCapacity, out UIntPtr updateCount);

        [DllImport(Library, EntryPoint = "scriptsaber_mesh_surface_v1", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
        internal static extern Status MeshSurface(
            byte* definition, UIntPtr definitionLength, uint meshIndex, out MeshSurface result);
    }
}
