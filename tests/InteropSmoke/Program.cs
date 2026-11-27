using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using ScriptSaber.Interop;

internal static class Program
{
    private static void Main()
    {
        byte[] sample = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "compact-prism-core.scriptsaber"));
        CheckPrismAndDiagnostics(sample);
        CheckBladeMaterials(sample);
        CheckBladeAndHandle(sample);
        CheckNamedMeshes();
        CheckFrameProgram(sample);
        CheckMeshSurfaces(sample);
        CheckNativeBufferContract(sample);
        CheckConcurrentCalls(sample);
        CheckConcurrentPartBuilds();
        Console.WriteLine("PASS: Windows DLL returned named meshes, surface and per-frame materials, legacy part results, and position-aware diagnostics.");
    }

    private static void CheckPrismAndDiagnostics(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open((byte[])sample.Clone()) is null, "Open rejected the sample.");
        var mesh = new MeshBuffer();
        definition.Build(mesh);

        Require(Marshal.SizeOf<MeshVertex>() == 32, "Unexpected vertex stride.");
        Require(mesh.Vertices.Count == 24 && mesh.Indices.Count == 36, "Unexpected mesh size.");
        Require(mesh.Indices.All(index => index < mesh.Vertices.Count), "Index out of range.");
        Near(mesh.Vertices.Min(vertex => vertex.X), -0.026f, "minimum X");
        Near(mesh.Vertices.Max(vertex => vertex.X), 0.026f, "maximum X");
        Near(mesh.Vertices.Min(vertex => vertex.Y), -0.016f, "minimum Y");
        Near(mesh.Vertices.Max(vertex => vertex.Y), 0.016f, "maximum Y");
        Near(mesh.Vertices.Min(vertex => vertex.Z), 0, "root Z");
        Near(mesh.Vertices.Max(vertex => vertex.Z), 0.7f, "tip Z");
        MeshVertex root = mesh.Vertices.ElementAt(0);
        MeshVertex tip = mesh.Vertices.ElementAt(4);
        MeshVertex rootCorner = mesh.Vertices.ElementAt(2);
        Near(root.NormalZ, -1, "root normal");
        Near(tip.NormalZ, 1, "tip normal");
        Near(rootCorner.U, 1, "root UV.x");
        Near(rootCorner.V, 1, "root UV.y");

        var other = new SaberDefinitionBuffer();
        byte[] otherSource = Encoding.UTF8.GetBytes("saber 0.0\nblade { box { size = (40mm, 30mm, 500mm) } }");
        Require(other.Open(otherSource) is null, "Open rejected the second definition.");
        Array.Clear(otherSource, 0, otherSource.Length);
        MeshVertex[]? vertices = mesh.Vertices.Array;
        uint[]? indices = mesh.Indices.Array;
        other.Build(mesh);
        Near(mesh.Vertices.Max(vertex => vertex.Z), 0.5f, "second tip Z");
        Require(ReferenceEquals(vertices, mesh.Vertices.Array), "Vertex array was replaced despite sufficient capacity.");
        Require(ReferenceEquals(indices, mesh.Indices.Array), "Index array was replaced despite sufficient capacity.");

        const string invalidPrefix = "saber 0.0\r\n// 刃\r\nblade { box { size = (52";
        byte[] invalid = Encoding.UTF8.GetBytes(invalidPrefix + "px, 32mm, 700mm) } }");
        SourceDiagnostic? diagnostic = definition.Open(invalid);
        Require(diagnostic.HasValue, "Open accepted an invalid unit.");
        SourceDiagnostic error = diagnostic.GetValueOrDefault();
        Require(error.Line == 3 && error.Column == 25, "Unexpected diagnostic line or column.");
        Require(error.ByteOffset == (ulong)Encoding.UTF8.GetByteCount(invalidPrefix), "Unexpected diagnostic byte offset.");
        Require(error.Message.Contains("length unit"), "Unexpected diagnostic message.");

        definition.Build(mesh);
        Near(mesh.Vertices.Max(vertex => vertex.Z), 0.7f, "tip Z after a failed Open and an interleaved Build");
    }

    private static void CheckBladeMaterials(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        var mesh = new MeshBuffer();
        Require(definition.Open(sample) is null, "Open rejected the default material.");
        definition.Build(mesh, out var material);
        Require(material.ColorSource == BladeColorSource.PlayerColor, "Unexpected default color source.");
        Near(material.Emission, 1f, "default emission");

        const string prefix = "saber 0.0\nblade { box { size = (52mm, 32mm, 700mm) } material { ";
        byte[] source = Encoding.UTF8.GetBytes(prefix + "color = #1256FF emission = 1.5 } }");
        Require(definition.Open(source) is null, "Open rejected the fixed material.");
        Array.Clear(source, 0, source.Length);
        definition.Build(mesh, out material);
        CheckFixedMaterial(material);
        Near(mesh.Vertices.Max(vertex => vertex.Z), 0.7f, "fixed material tip Z");

        SourceDiagnostic? diagnostic = definition.Open(Encoding.UTF8.GetBytes(prefix + "emission = 9 } }"));
        Require(diagnostic.HasValue && diagnostic.Value.Message.Contains("emission must be between 0 and 8"),
            "Open accepted out-of-range emission or returned the wrong diagnostic.");
        definition.Build(mesh, out material);
        CheckFixedMaterial(material);
    }

    private static void CheckFixedMaterial(BladeMaterial material)
    {
        Require(material.ColorSource == BladeColorSource.FixedSrgb, "Unexpected fixed color source.");
        Require(material.Red == 0x12 && material.Green == 0x56 && material.Blue == 0xFF, "Unexpected fixed sRGB color.");
        Near(material.Emission, 1.5f, "fixed material emission");
    }

    private static void CheckBladeAndHandle(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        var blade = new MeshBuffer();
        var handle = new MeshBuffer();
        Require(definition.Open(WithHandle(700, 180)) is null, "Open rejected the handle definition.");
        definition.Build(blade, handle, out var bladeMaterial, out var handleMaterial);
        CheckFixedMaterial(bladeMaterial);
        Require(handleMaterial is BladeMaterial appearance && appearance.ColorSource == BladeColorSource.FixedSrgb
            && appearance.Red == 0xA1 && appearance.Green == 0x53 && appearance.Blue == 0x0B && appearance.Emission == 0.5f,
            "The handle material did not round-trip.");
        Require(blade.Vertices.Count == 24 && blade.Indices.Count == 36, "Unexpected blade mesh size.");
        Require(handle.Vertices.Count == 24 && handle.Indices.Count == 36, "Unexpected handle mesh size.");
        Near(blade.Vertices.Min(vertex => vertex.Z), 0f, "blade root Z with a handle");
        Near(blade.Vertices.Max(vertex => vertex.Z), 0.7f, "blade tip Z with a handle");
        Near(handle.Vertices.Min(vertex => vertex.Z), -0.18f, "handle bottom Z");
        Near(handle.Vertices.Max(vertex => vertex.Z), 0f, "handle top Z");
        Near(handle.Vertices.Min(vertex => vertex.X), -0.014f, "handle minimum X");
        Near(handle.Vertices.Max(vertex => vertex.Y), 0.012f, "handle maximum Y");

        definition.Build(blade, out var legacyBladeMaterial);
        CheckFixedMaterial(legacyBladeMaterial);
        Near(blade.Vertices.Max(vertex => vertex.Z), 0.7f, "legacy API still builds the blade");

        SourceDiagnostic? diagnostic = definition.Open(WithHandle(700, 0));
        Require(diagnostic.HasValue && diagnostic.Value.Message.Contains("Z dimension must be positive"),
            "Open accepted a zero-length handle.");
        definition.Build(blade, handle, out _, out handleMaterial);
        Require(handleMaterial.HasValue, "The prior handle was lost after a failed Open.");

        Require(definition.Open(sample) is null, "Could not reopen the blade-only definition.");
        definition.Build(blade, handle, out _, out handleMaterial);
        Require(handleMaterial is null && handle.Vertices.Count == 0 && handle.Indices.Count == 0,
            "The handle output retained a prior result after reopening a blade-only definition.");

        try
        {
            definition.Build(blade, blade, out _, out _);
            throw new InvalidOperationException("Build allowed the same mesh buffer for both parts.");
        }
        catch (ArgumentException error) when (error.ParamName == "handle")
        {
        }
    }

    private static void CheckNamedMeshes()
    {
        var definition = new SaberDefinitionBuffer();
        byte[] source = Encoding.UTF8.GetBytes(
            "let steel = material().color(#A4ADB9).emission(1.15)\n"
            + "blade {\n"
            + "  let guide = box(20mm, 10mm, 80mm)\n"
            + "  let rib = cylinder(1.5mm, 680mm).move(y = 7mm, z = 350mm).material(steel).color(#275D88)\n"
            + "  let secondBlade = box(20mm, 10mm, 80mm).move(z = 40mm).material(steel)\n"
            + "  delete guide\n"
            + "}\n"
            + "grip { let handle = cylinder(20mm, 150mm).move(z = -75mm) }\n"
            + "trail {}");
        Require(definition.Open(source) is null, "Open rejected the named multi-mesh definition.");
        var meshes = definition.BuildMeshes();
        Require(meshes.Select(mesh => mesh.Name).SequenceEqual(new[] { "rib", "secondBlade", "handle" }),
            "Named ABI did not preserve the order and names of surviving meshes.");
        Require(meshes.Select(mesh => mesh.Kind).SequenceEqual(new[] { MeshKind.Blade, MeshKind.Blade, MeshKind.Grip }),
            "Named ABI returned the wrong mesh kinds.");
        Require(meshes[0].Material.ColorSource == BladeColorSource.FixedSrgb && meshes[0].Material.Red == 0x27
            && meshes[0].Material.Green == 0x5D && meshes[0].Material.Blue == 0x88, "The rib color override did not round-trip.");
        Near(meshes[0].Material.Emission, 1.15f, "inherited rib emission");
        Require(meshes[1].Material.Red == 0xA4 && meshes[1].Material.Green == 0xAD && meshes[1].Material.Blue == 0xB9,
            "The rib color override changed the shared material value.");
        Require(meshes[2].Material.ColorSource == BladeColorSource.PlayerColor, "The default grip color changed.");
        Near(meshes[0].Mesh.Vertices.Min(vertex => vertex.Y), 0.0055f, "translated rib minimum Y");
        Near(meshes[0].Mesh.Vertices.Min(vertex => vertex.Z), 0.01f, "translated rib minimum Z");
        Near(meshes[0].Mesh.Vertices.Max(vertex => vertex.Z), 0.69f, "translated rib maximum Z");
        Near(meshes[1].Mesh.Vertices.Max(vertex => vertex.Z), 0.08f, "second blade maximum Z");
        Near(meshes[2].Mesh.Vertices.Min(vertex => vertex.Z), -0.15f, "translated grip minimum Z");

        foreach (int length in new[] { -1, source.Length + 1 })
        {
            try
            {
                new MeshBuffer().BuildNamed(source, length, 0);
                throw new InvalidOperationException("BuildNamed accepted a definition length outside of its array.");
            }
            catch (ArgumentOutOfRangeException error) when (error.ParamName == "definitionLength")
            {
            }
        }
    }

    private static void CheckFrameProgram(byte[] staticSample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open(staticSample) is null && definition.ReadFrameProgram() is null,
            "A static saber unexpectedly produced a frame program.");
        byte[] script = Encoding.UTF8.GetBytes(
            "let ribRest = #275D88\n"
            + "let ribFast = #80E8F2\n"
            + "blade {\n"
            + "  let rib = cylinder(1.5mm, 680mm).color(ribRest).emission(1.5)\n"
            + "  let body = box(40mm, 12mm, 700mm)\n"
            + "}\n"
            + "on frame {\n"
            + "  let amount = (saber.speed / (8m / 1s)).clamp(0, 1)\n"
            + "  blade.body.color(#112233)\n"
            + "  blade.rib.color(mix(ribRest, ribFast, amount))\n"
            + "}");
        Require(definition.Open(script) is null, "Open rejected the frame color definition.");
        FrameProgram program = definition.ReadFrameProgram()
            ?? throw new InvalidOperationException("The motion definition did not produce a frame program.");

        var left = program.CreateUpdateBuffer();
        var right = program.CreateUpdateBuffer();
        Require(program.Evaluate(0f, left) == 2 && left[0].MeshIndex == 1 && left[0].ColorSrgb == 0x112233
            && left[1].MeshIndex == 0 && left[1].ColorSrgb == 0x275D88, "Frame color writes did not preserve statement order.");
        Require(program.Evaluate(4f, right) == 2 && right[1].ColorSrgb == 0x54A3BD,
            "The half-speed frame color did not round sRGB channels up at the midpoint.");
        Require(program.Evaluate(12f, right) == 2 && right[1].ColorSrgb == 0x80E8F2
            && left[1].ColorSrgb == 0x275D88, "Frame colors did not clamp or keep hand buffers independent.");

        FrameProgram second = definition.ReadFrameProgram()
            ?? throw new InvalidOperationException("The second frame program was unavailable.");
        using var started = new ManualResetEventSlim();
        Task competingEvaluation;
        lock (left)
        {
            competingEvaluation = Task.Run(() =>
            {
                started.Set();
                second.Evaluate(12f, left);
            });
            Require(started.Wait(TimeSpan.FromSeconds(5)), "The competing frame evaluation did not start.");
            Require(!competingEvaluation.Wait(TimeSpan.FromMilliseconds(100)) && left[1].ColorSrgb == 0x275D88,
                "A different frame program bypassed the caller's output lock.");
            Require(program.Evaluate(4f, left) == 2 && left[1].ColorSrgb == 0x54A3BD,
                "The caller could not evaluate and read while holding the output lock.");
        }
        Require(competingEvaluation.Wait(TimeSpan.FromSeconds(5)) && left[1].ColorSrgb == 0x80E8F2,
            "The queued frame evaluation did not complete after the caller released its output lock.");

        Require(definition.Open(staticSample) is null && definition.ReadFrameProgram() is null,
            "Opening a static source left a stale frame program.");
        Require(program.Evaluate(4f, left) == 2 && left[1].ColorSrgb == 0x54A3BD,
            "Opening other source changed the extracted frame program.");
    }

    private static void CheckMeshSurfaces(byte[] staticSample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(Marshal.SizeOf<MeshSurface>() == 104 && Marshal.SizeOf<SurfaceLight>() == 24,
            "The surface ABI has the wrong managed layout.");
        Require(definition.Open(staticSample) is null && definition.BuildMeshes().Single().Surface == null,
            "A legacy box unexpectedly has surface effects.");

        byte[] script = Encoding.UTF8.GetBytes(
            "let grain = texture.noise(scale = 1.5mm, seed = 4294967295)\n"
            + "let cap = matcap().color(#253043)"
            + ".light(angle = 0deg, tilt = 90deg, intensity = 0.4, color = #A3CFFF, width = 60deg)\n"
            + "let steel = material().color(#A4ADB9).matcap(cap)"
            + ".texture(grain.range(0.82, 1)).normalMap(grain.toNormal(height = 0.08mm))\n"
            + "let stripes = texture.stripes(along = v, repeat = 12, colors = (#FFFFFF, #808080))\n"
            + "let wrap = material().color(#465369).texture(stripes)\n"
            + "blade { let body = box(40mm, 12mm, 700mm).material(steel) }\n"
            + "grip { let handle = cylinder(20mm, 150mm).material(wrap) }");
        Require(definition.Open(script) is null, "Open rejected the surface appearance definition.");
        var meshes = definition.BuildMeshes();
        MeshSurface body = meshes[0].Surface ?? throw new InvalidOperationException("The body has no surface effects.");
        MeshSurface handle = meshes[1].Surface ?? throw new InvalidOperationException("The handle has no surface effects.");
        Require(body.Effects == (SurfaceEffects.ColorNoise | SurfaceEffects.NormalNoise | SurfaceEffects.MatCap)
            && body.ColorNoiseSeed == uint.MaxValue && body.NormalNoiseSeed == uint.MaxValue
            && body.MatCapColor == 0x253043 && body.LightCount == 1 && body.Light0.ColorSrgb == 0xA3CFFF,
            "Surface metadata, colors, seeds, or light count were not transferred independently.");
        Near(body.ColorNoiseScale, 0.0015f, "color noise scale");
        Near(body.NoiseRangeMin, 0.82f, "color noise minimum");
        Near(body.NoiseRangeMax, 1f, "color noise maximum");
        Near(body.NormalNoiseScale, 0.0015f, "normal noise scale");
        Near(body.NormalHeight, 0.00008f, "normal noise height");
        Near(body.Light0.DirectionX, 1f, "first light X direction");
        Near(body.Light0.DirectionY, 0f, "first light Y direction");
        Near(body.Light0.DirectionZ, 0f, "first light Z direction");
        Near(body.Light0.CosWidth, 0.5f, "cosine of first light width");
        Near(body.Light0.Intensity, 0.4f, "first light intensity");
        Require(handle.Effects == SurfaceEffects.Stripes && handle.StripeAxis == 1 && handle.StripeRepeat == 12
            && handle.StripeColorA == 0xFFFFFF && handle.StripeColorB == 0x808080 && handle.LightCount == 0,
            "The handle did not retain its independent V-axis stripes.");
    }

    private static unsafe void CheckNativeBufferContract(byte[] sample)
    {
        const byte sentinel = 0xA5;
        byte[] small = { sentinel };
        NativeMethods.OpenResult open;
        fixed (byte* source = sample)
        fixed (byte* output = small)
        {
            var status = NativeMethods.Open(source, Size(sample.Length), output, Size(small.Length), null, UIntPtr.Zero, out open);
            Require(status == NativeMethods.Status.BufferTooSmall && open.DefinitionBytes.ToUInt64() > 1, "Open did not report the required capacity.");
        }
        Require(small[0] == sentinel, "Open partially wrote an undersized definition buffer.");

        int definitionSize = NativeMethods.Length(open.DefinitionBytes);
        byte[] definition = new byte[definitionSize + 1];
        definition[definitionSize] = sentinel;
        var vertices = new MeshVertex[24];
        var indices = new uint[1];
        Require(Marshal.SizeOf<NativeMethods.MaterialResult>() == 8, "Unexpected material result size.");
        vertices[0].X = 123;
        indices[0] = 123;
        fixed (byte* source = sample)
        fixed (byte* bytes = definition)
        fixed (MeshVertex* vertexBuffer = vertices)
        fixed (uint* indexBuffer = indices)
        {
            var status = NativeMethods.Open(source, Size(sample.Length), bytes, Size(definition.Length), null, UIntPtr.Zero, out open);
            Require(status == NativeMethods.Status.Ok && open.DefinitionBytes == Size(definitionSize), "Open failed with a large enough buffer.");
            Require(definition[definitionSize] == sentinel, "Open wrote past the definition length.");

            status = NativeMethods.Build(bytes, Size(definitionSize), vertexBuffer, Size(vertices.Length), indexBuffer, Size(indices.Length), out var build);
            Require(status == NativeMethods.Status.BufferTooSmall && build.VertexCount == Size(24) && build.IndexCount == Size(36), "Build did not report both required counts.");
            Require(vertices[0].X == 123 && indices[0] == 123, "Build partially wrote an undersized mesh.");

            status = NativeMethods.Build(bytes, Size(definitionSize - 1), vertexBuffer, Size(vertices.Length), indexBuffer, Size(indices.Length), out _);
            Require(status == NativeMethods.Status.InvalidDefinition, "Build accepted a truncated definition.");

            status = NativeMethods.Material(bytes, Size(definitionSize), out var material);
            Require(status == NativeMethods.Status.Ok && material.ColorSrgb == 0x01000000 && material.Emission == 1f,
                "The material ABI returned the wrong default color or emission.");
            status = NativeMethods.Material(bytes, Size(definitionSize + 1), out _);
            Require(status == NativeMethods.Status.InvalidDefinition, "Material accepted bytes beyond the definition.");
            status = NativeMethods.BuildPart(bytes, Size(definitionSize), NativeMethods.Part.Handle,
                vertexBuffer, Size(vertices.Length), indexBuffer, Size(indices.Length), out var handle);
            Require(status == NativeMethods.Status.PartMissing && handle.VertexCount == UIntPtr.Zero && handle.IndexCount == UIntPtr.Zero,
                "BuildPart did not report the missing handle.");
            Require(vertices[0].X == 123 && indices[0] == 123, "A missing handle changed the output mesh.");
            status = NativeMethods.PartMaterial(bytes, Size(definitionSize), (NativeMethods.Part)42, out _);
            Require(status == NativeMethods.Status.InvalidArgument, "PartMaterial accepted an invalid part code.");

            int materialOffset = definitionSize - Marshal.SizeOf<NativeMethods.MaterialResult>();
            definition[materialOffset + 3] = 0x02;
            status = NativeMethods.Material(bytes, Size(definitionSize), out _);
            Require(status == NativeMethods.Status.InvalidDefinition, "Material accepted an unknown color code.");

            definition[materialOffset + 3] = 0x01;
            BitConverter.GetBytes(float.NaN).CopyTo(definition, materialOffset + 4);
            status = NativeMethods.Build(bytes, Size(definitionSize), vertexBuffer, Size(vertices.Length), indexBuffer, Size(indices.Length), out _);
            Require(status == NativeMethods.Status.InvalidDefinition, "Build accepted a nonfinite emission multiplier.");
        }

        // A revision-1 definition from before the material fields were added.
        byte[] legacy = { (byte)'S', (byte)'S', (byte)'B', 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        byte[] meshName = { sentinel, sentinel, sentinel, sentinel, sentinel, sentinel };
        BitConverter.GetBytes(0.052f).CopyTo(legacy, 4);
        BitConverter.GetBytes(0.032f).CopyTo(legacy, 8);
        BitConverter.GetBytes(0.7f).CopyTo(legacy, 12);
        fixed (byte* bytes = legacy)
        fixed (byte* nameBuffer = meshName)
        {
            var status = NativeMethods.Build(bytes, Size(legacy.Length), null, UIntPtr.Zero, null, UIntPtr.Zero, out var build);
            Require(status == NativeMethods.Status.BufferTooSmall && build.VertexCount == Size(24) && build.IndexCount == Size(36),
                "Build rejected the legacy definition.");
            status = NativeMethods.Material(bytes, Size(legacy.Length), out var material);
            Require(status == NativeMethods.Status.Ok && material.ColorSrgb == 0x01000000 && material.Emission == 1f,
                "The legacy definition did not receive the default material.");
            status = NativeMethods.MeshInfo(bytes, Size(legacy.Length), 0, nameBuffer, Size(1), out var info);
            Require(status == NativeMethods.Status.BufferTooSmall && info.NameBytes == Size(5),
                "MeshInfo did not report the required UTF-8 length.");
            Require(meshName.All(value => value == sentinel), "MeshInfo partially wrote an undersized name buffer.");
            status = NativeMethods.MeshInfo(bytes, Size(legacy.Length), 0, nameBuffer, Size(meshName.Length), out info);
            Require(status == NativeMethods.Status.Ok && info.NameBytes == Size(5) && info.Kind == MeshKind.Blade
                && info.ColorSrgb == 0x01000000 && info.Emission == 1f, "MeshInfo returned the wrong legacy blade metadata.");
            Require(Encoding.UTF8.GetString(meshName, 0, 5) == "blade" && meshName[5] == sentinel,
                "MeshInfo did not return exactly the name bytes.");
            status = NativeMethods.MeshInfo(bytes, Size(legacy.Length), 1, nameBuffer, Size(meshName.Length), out _);
            Require(status == NativeMethods.Status.PartMissing, "MeshInfo did not report the end of the named meshes.");
            status = NativeMethods.BuildMesh(bytes, Size(legacy.Length), 1, null, UIntPtr.Zero, null, UIntPtr.Zero, out _);
            Require(status == NativeMethods.Status.PartMissing, "BuildMesh accepted an index past the named meshes.");
        }
    }

    private static void CheckConcurrentPartBuilds()
    {
        var first = new SaberDefinitionBuffer();
        var second = new SaberDefinitionBuffer();
        Require(first.Open(WithHandle(700, 180)) is null && second.Open(WithHandle(500, 130)) is null,
            "Open rejected a concurrently built definition.");
        var firstOutput = new MeshBuffer();
        var secondOutput = new MeshBuffer();
        for (int iteration = 0; iteration < 32; iteration++)
        {
            bool reverse = iteration % 2 == 0;
            Task buildFirst = Task.Run(() => first.Build(firstOutput, secondOutput, out _, out _));
            Task buildSecond = Task.Run(() => second.Build(reverse ? secondOutput : firstOutput,
                reverse ? firstOutput : secondOutput, out _, out _));
            Require(Task.WaitAll(new[] { buildFirst, buildSecond }, TimeSpan.FromSeconds(5)),
                "Concurrent part builds did not finish.");

            float firstTip = firstOutput.Vertices.Max(vertex => vertex.Z);
            if (firstTip == 0.7f)
            {
                Near(secondOutput.Vertices.Min(vertex => vertex.Z), -0.18f, "handle paired with the first blade");
            }
            else if (reverse)
            {
                Near(firstOutput.Vertices.Min(vertex => vertex.Z), -0.13f, "handle paired with the second blade in reverse order");
                Near(secondOutput.Vertices.Max(vertex => vertex.Z), 0.5f, "second blade in reverse order");
            }
            else
            {
                Near(firstTip, 0.5f, "second blade");
                Near(secondOutput.Vertices.Min(vertex => vertex.Z), -0.13f, "handle paired with the second blade");
            }
        }
    }

    private static byte[] WithHandle(int bladeLengthMm, int handleLengthMm) => Encoding.UTF8.GetBytes(
        $"saber 0.0\nhandle {{ box {{ size = (28mm, 24mm, {handleLengthMm}mm) }} material {{ color = #A1530B emission = 0.5 }} }}\n"
        + $"blade {{ box {{ size = (52mm, 32mm, {bladeLengthMm}mm) }} material {{ color = #1256FF emission = 1.5 }} }}");

    private static void CheckConcurrentCalls(byte[] sample)
    {
        var first = new SaberDefinitionBuffer();
        var second = new SaberDefinitionBuffer();
        Require(first.Open(sample) is null && second.Open(sample) is null, "Open rejected the concurrent test sample.");
        var mesh = new MeshBuffer();
        byte[] badVersion = Encoding.UTF8.GetBytes("saber 1.0");
        byte[] badWidth = Encoding.UTF8.GetBytes("saber 0.0\nblade { box { size = (-52mm, 32mm, 700mm) } }");

        Parallel.For(0, 64, iteration =>
        {
            if (iteration % 2 == 0)
            {
                var error = first.Open(badVersion);
                Require(error.HasValue && error.Value.Message.Contains("language version"), "Incorrect version diagnostic.");
                first.Build(mesh);
            }
            else
            {
                var error = first.Open(badWidth);
                Require(error.HasValue && error.Value.Message.Contains("X dimension"), "Incorrect dimension diagnostic.");
                second.Build(mesh);
            }
        });

        Require(mesh.Vertices.Count == 24 && mesh.Indices.Count == 36, "Unexpected mesh size after concurrent calls.");
        Near(mesh.Vertices.Max(vertex => vertex.Z), 0.7f, "tip Z after concurrent calls");

        byte[] fixedColor = Encoding.UTF8.GetBytes(
            "saber 0.0\nblade { box { size = (52mm, 32mm, 500mm) } material { color = #1256FF emission = 1.5 } }");
        Parallel.For(0, 64, iteration =>
        {
            var output = new MeshBuffer();
            Require(first.Open(iteration % 2 == 0 ? sample : fixedColor) is null, "The concurrent material Open failed.");
            first.Build(output, out var material);
            float tip = output.Vertices.Max(vertex => vertex.Z);
            if (material.ColorSource == BladeColorSource.PlayerColor)
            {
                Near(material.Emission, 1f, "concurrent default emission");
                Near(tip, 0.7f, "concurrent default material tip Z");
            }
            else
            {
                CheckFixedMaterial(material);
                Near(tip, 0.5f, "concurrent fixed material tip Z");
            }
        });
    }

    private static UIntPtr Size(int value) => new UIntPtr((uint)value);

    private static void Near(float actual, float expected, string label)
    {
        Require(Math.Abs(actual - expected) <= 0.000001f, $"Unexpected {label}: {actual} instead of {expected}.");
    }

    private static void Require(bool condition, string message)
    {
        if (!condition)
            throw new InvalidOperationException(message);
    }
}
