using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using ScriptSaber;
using ScriptSaber.Interop;

internal static class Program
{
    private static void Main()
    {
        byte[] sample = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "compact-prism-core.scriptsaber"));
        CheckPrismAndDiagnostics(sample);
        CheckBladeMaterials(sample);
        CheckBladeAndGrip(sample);
        CheckNamedMeshes();
        CheckTrails(sample);
        CheckParameters();
        CheckFrameProgram(sample);
        CheckMeshSurfaces(sample);
        CheckNativeBufferContract(sample);
        CheckConcurrentCalls(sample);
        Console.WriteLine("PASS: Windows DLL and PC settings passed the interop and persistence checks.");
    }

    private static void CheckParameters()
    {
        byte[] source = Encoding.UTF8.GetBytes(
            "param w = 32mm range(20mm, 60mm) step(1mm) label(\"刃の幅\") "
            + "blade { let body = box(w, 30mm, 700mm) } grip {} trail {} on frame {}");
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open(source, new[] { 0.050 }) is null, "Open rejected a valid parameter override.");
        SaberParameter parameter = definition.ReadParameters().Single();
        Require(parameter.Name == "w" && parameter.Label == "刃の幅"
            && parameter.Dimension == SaberParameterDimension.Length
            && parameter.Default == 0.032 && parameter.Min == 0.020
            && parameter.Max == 0.060 && parameter.Step == 0.001,
            "Parameter metadata did not round-trip.");
        Near(definition.BuildMeshes().Single().Mesh.Vertices.Max(vertex => vertex.X), 0.025f, "overridden blade width");
        Require(definition.Open(source, new[] { 0.080 }).HasValue, "Open accepted a value outside the parameter range.");
        Near(definition.BuildMeshes().Single().Mesh.Vertices.Max(vertex => vertex.X), 0.025f, "blade width after invalid override");
        Require(definition.Open(source) is null, "Open rejected the parameter default.");
        Near(definition.BuildMeshes().Single().Mesh.Vertices.Max(vertex => vertex.X), 0.016f, "default blade width");
        CheckSaberLibrary(source);
    }

    private static void CheckSaberLibrary(byte[] source)
    {
        const string first = "First.scriptsaber";
        const string second = "Second.scriptsaber";
        const string rewritten = "Copy.scriptsaber";
        string temp = Path.Combine(Path.GetTempPath(), "scriptsaber-smoke-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(temp);
        try
        {
            File.WriteAllBytes(Path.Combine(temp, first), source);
            File.WriteAllText(Path.Combine(temp, second), Encoding.UTF8.GetString(source) + "\n// Second saber\n");
            File.WriteAllText(Path.Combine(temp, rewritten), Encoding.UTF8.GetString(source) + "\r\n\r\n", Encoding.UTF8);
            var library = new SaberLibrary(temp);
            Require(library.SelectedFile == "active.scriptsaber", "A new profile did not keep the legacy default.");
            library.Save(library.Read(first), new[] { 0.05 });
            library.Save(library.Read(second), new[] { 0.06 });

            var reopened = new SaberLibrary(temp);
            Require(reopened.SelectedFile == second, "The last saved saber was not restored.");
            Require(reopened.Read(first).Values.Single() == 0.05 && reopened.Read(second).Values.Single() == 0.06,
                "The sabers did not restore their own settings.");
            Require(reopened.Read(rewritten).Values.Single() == 0.05, "Settings did not survive BOM and line-ending normalization.");
            Require(File.ReadAllBytes(Path.Combine(temp, first)).SequenceEqual(source), "Saving edited the source file.");

            reopened.SelectStock();
            Require(new SaberLibrary(temp).SelectedFile == "", "Selecting the standard saber did not persist.");
            File.WriteAllText(Path.Combine(temp, "settings.json"), "{");
            Require(new SaberLibrary(temp).SelectedFile == "active.scriptsaber", "Unreadable settings did not recover.");
        }
        finally
        {
            Directory.Delete(temp, recursive: true);
        }
    }

    private static void CheckPrismAndDiagnostics(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open((byte[])sample.Clone()) is null, "Open rejected the sample.");
        var mesh = definition.BuildMeshes().Single().Mesh;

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
        byte[] otherSource = Encoding.UTF8.GetBytes("blade { let body = box(40mm, 30mm, 500mm).move(z = 250mm) } grip {} trail {} on frame {}");
        Require(other.Open(otherSource) is null, "Open rejected the second definition.");
        Array.Clear(otherSource, 0, otherSource.Length);
        var otherMesh = other.BuildMeshes().Single().Mesh;
        Near(otherMesh.Vertices.Max(vertex => vertex.Z), 0.5f, "second tip Z");
        Near(mesh.Vertices.Max(vertex => vertex.Z), 0.7f, "first mesh after building a second definition");

        const string invalidLinePrefix = "    let body = box(52";
        const string invalidPrefix = "// 刃\r\nblade {\r\n" + invalidLinePrefix;
        byte[] invalid = Encoding.UTF8.GetBytes(invalidPrefix + "px, 32mm, 700mm)\r\n}");
        SourceDiagnostic? diagnostic = definition.Open(invalid);
        Require(diagnostic.HasValue, "Open accepted an invalid unit.");
        SourceDiagnostic error = diagnostic.GetValueOrDefault();
        Require(error.Line == 3 && error.Column == (ulong)invalidLinePrefix.Length + 1,
            "Unexpected diagnostic line or column.");
        Require(error.ByteOffset == (ulong)Encoding.UTF8.GetByteCount(invalidPrefix), "Unexpected diagnostic byte offset.");
        Require(error.Message.Contains("length unit"), "Unexpected diagnostic message.");

        Near(definition.BuildMeshes().Single().Mesh.Vertices.Max(vertex => vertex.Z), 0.7f,
            "tip Z after a failed Open");
    }

    private static void CheckBladeMaterials(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open(sample) is null, "Open rejected the default material.");
        BladeMaterial material = definition.BuildMeshes().Single().Material;
        Require(material.ColorSource == BladeColorSource.PlayerColor, "Unexpected default color source.");
        Near(material.Emission, 1f, "default emission");

        const string prefix = "blade { let body = box(52mm, 32mm, 700mm).move(z = 350mm)";
        byte[] source = Encoding.UTF8.GetBytes(prefix + ".color(#1256FF).emission(1.5) } grip {} trail {} on frame {}");
        Require(definition.Open(source) is null, "Open rejected the fixed material.");
        Array.Clear(source, 0, source.Length);
        NamedMesh named = definition.BuildMeshes().Single();
        CheckFixedMaterial(named.Material);
        Near(named.Mesh.Vertices.Max(vertex => vertex.Z), 0.7f, "fixed material tip Z");

        SourceDiagnostic? diagnostic = definition.Open(Encoding.UTF8.GetBytes(prefix + ".emission(9) }"));
        Require(diagnostic.HasValue && diagnostic.Value.Message.Contains("emission must be between 0 and 8"),
            "Open accepted out-of-range emission or returned the wrong diagnostic.");
        CheckFixedMaterial(definition.BuildMeshes().Single().Material);
    }

    private static void CheckFixedMaterial(BladeMaterial material)
    {
        Require(material.ColorSource == BladeColorSource.FixedSrgb, "Unexpected fixed color source.");
        Require(material.Red == 0x12 && material.Green == 0x56 && material.Blue == 0xFF, "Unexpected fixed sRGB color.");
        Near(material.Emission, 1.5f, "fixed material emission");
    }

    private static void CheckBladeAndGrip(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open(WithGrip(180)) is null, "Open rejected the grip definition.");
        var meshes = definition.BuildMeshes();
        Require(meshes.Select(mesh => mesh.Name).SequenceEqual(new[] { "body", "body" })
            && meshes.Select(mesh => mesh.Kind).SequenceEqual(new[] { MeshKind.Grip, MeshKind.Blade }),
            "MeshInfo did not preserve the order or kind of the box meshes.");
        MeshBuffer grip = meshes[0].Mesh;
        MeshBuffer blade = meshes[1].Mesh;
        CheckFixedMaterial(meshes[1].Material);
        BladeMaterial appearance = meshes[0].Material;
        Require(appearance.ColorSource == BladeColorSource.FixedSrgb && appearance.Red == 0xA1
            && appearance.Green == 0x53 && appearance.Blue == 0x0B && appearance.Emission == 0.5f,
            "The grip material did not round-trip.");
        Require(blade.Vertices.Count == 24 && blade.Indices.Count == 36, "Unexpected blade mesh size.");
        Require(grip.Vertices.Count == 24 && grip.Indices.Count == 36, "Unexpected grip mesh size.");
        Near(blade.Vertices.Min(vertex => vertex.Z), 0f, "blade root Z with a grip");
        Near(blade.Vertices.Max(vertex => vertex.Z), 0.7f, "blade tip Z with a grip");
        Near(grip.Vertices.Min(vertex => vertex.Z), -0.18f, "grip bottom Z");
        Near(grip.Vertices.Max(vertex => vertex.Z), 0f, "grip top Z");
        Near(grip.Vertices.Min(vertex => vertex.X), -0.014f, "grip minimum X");
        Near(grip.Vertices.Max(vertex => vertex.Y), 0.012f, "grip maximum Y");

        SourceDiagnostic? diagnostic = definition.Open(WithGrip(0));
        Require(diagnostic.HasValue && diagnostic.Value.Message.Contains("Z dimension must be positive"),
            "Open accepted a zero-length grip.");
        Require(definition.BuildMeshes().Count == 2, "The prior grip was lost after a failed Open.");

        Require(definition.Open(sample) is null, "Could not reopen the blade-only definition.");
        Require(definition.BuildMeshes().Single().Kind == MeshKind.Blade,
            "The definition retained a grip after reopening a blade-only source.");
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
            + "trail {}\n"
            + "on frame {}");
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
                _ = new MeshBuffer(source, length, 0);
                throw new InvalidOperationException("MeshBuffer accepted a definition length outside of its array.");
            }
            catch (ArgumentOutOfRangeException error) when (error.ParamName == "definitionLength")
            {
            }
        }
    }

    private static unsafe void CheckTrails(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open(sample) is null, "Open rejected the trail sample.");
        var trails = definition.ReadTrails();
        Require(trails.Count == 1, "The compact sample did not expose exactly one trail.");
        TrailDefinition ribbon = trails[0];
        Require(ribbon.Name == "ribbon" && ribbon.Kind == TrailKind.Plane
            && ribbon.Material.ColorSource == BladeColorSource.PlayerColor
            && ribbon.Blend == TrailBlend.Additive,
            "TrailInfo did not round-trip the plane name, kind, blend, or default color.");
        Near(ribbon.Bottom, 0f, "plane bottom");
        Near(ribbon.Top, 0.7f, "plane top");
        Near(ribbon.Duration, 0.15f, "plane default duration");
        Near(ribbon.Opacity, 1f, "plane default opacity");
        Near(ribbon.Material.Emission, 1f, "plane default emission");

        byte[] source = Encoding.UTF8.GetBytes(
            "blade { let body = box(52mm, 32mm, 700mm) }\n"
            + "grip {}\n"
            + "trail {\n"
            + "  let standard = stock\n"
            + "  let sheet = plane(bottom = 10mm, top = 600mm, duration = 200ms, opacity = 0.5, color = #1256FF, emission = 2)\n"
            + "  let edge = line(z = 650mm, width = 12mm, blend = alpha)\n"
            + "  delete sheet\n"
            + "}\n"
            + "on frame {}");
        var named = new SaberDefinitionBuffer();
        Require(named.Open(source) is null, "Open rejected the stock and line trails.");
        var surviving = named.ReadTrails();
        Require(surviving.Select(trail => (trail.Name, trail.Kind)).SequenceEqual(
            new[] { ("standard", TrailKind.Stock), ("edge", TrailKind.Line) }),
            "TrailInfo did not preserve the surviving trail order or kinds.");
        Near(surviving[1].Z, 0.65f, "line z");
        Near(surviving[1].Width, 0.012f, "line width");
        Require(surviving[1].Blend == TrailBlend.Alpha, "TrailInfo did not round-trip the alpha blend.");

        byte[] gradientSource = Encoding.UTF8.GetBytes(
            "blade { let body = box(52mm, 32mm, 700mm) }\n"
            + "grip {}\n"
            + "trail { let sheet = plane(bottom = 0mm, top = 600mm, color = gradient(0 context.playerColor, 0.5 #00FF00, 1 #FF0000)) }\n"
            + "on frame {}");
        var gradientDefinition = new SaberDefinitionBuffer();
        Require(gradientDefinition.Open(gradientSource) is null, "Open rejected the static gradient.");
        TrailDefinition gradient = gradientDefinition.ReadTrails()[0];
        Require(gradient.Gradient != null && gradient.Gradient.Count == 3
            && gradient.Gradient[0].ColorSource == BladeColorSource.PlayerColor
            && gradient.Gradient[1].Green == 0xFF
            && gradient.Gradient[2].Red == 0xFF,
            "TrailGradient did not round-trip the static gradient.");
        Require(Marshal.SizeOf<NativeMethods.TrailGradientStop>() == 8,
            "The trail gradient stop has the wrong managed layout.");

        Require(Marshal.SizeOf<NativeMethods.TrailInfoResult>() == 48,
            "The trail info result has the wrong managed layout.");
        NativeMethods.OpenResult open;
        fixed (byte* input = source)
            NativeMethods.Open(input, Size(source.Length), null, UIntPtr.Zero, null, UIntPtr.Zero, null, UIntPtr.Zero, null, UIntPtr.Zero, out open);
        int length = NativeMethods.Length(open.DefinitionBytes);
        byte[] bytes = new byte[length];
        fixed (byte* input = source)
        fixed (byte* output = bytes)
        {
            Require(NativeMethods.Open(input, Size(source.Length), null, UIntPtr.Zero, output, Size(length), null, UIntPtr.Zero, null, UIntPtr.Zero, out open)
                == NativeMethods.Status.Ok, "Open failed for the trail ABI check.");
            byte[] name = { 0xA5, 0xA5, 0xA5, 0xA5, 0xA5, 0xA5, 0xA5, 0xA5, 0xA5 };
            fixed (byte* nameBuffer = name)
            {
                var status = NativeMethods.TrailInfo(output, Size(length), 0, nameBuffer, Size(1), out var info);
                Require(status == NativeMethods.Status.BufferTooSmall && info.NameBytes == Size(8)
                    && name.All(value => value == 0xA5),
                    "TrailInfo did not report the name capacity without writing.");
                status = NativeMethods.TrailInfo(output, Size(length), 0, nameBuffer, Size(name.Length), out info);
                Require(status == NativeMethods.Status.Ok && info.Kind == TrailKind.Stock
                    && Encoding.UTF8.GetString(name, 0, 8) == "standard" && name[8] == 0xA5,
                    "TrailInfo returned the wrong stock record or name.");
                status = NativeMethods.TrailInfo(output, Size(length), 1, nameBuffer, Size(name.Length), out info);
                Require(status == NativeMethods.Status.Ok && info.Kind == TrailKind.Line && info.Width == 0.012f,
                    "TrailInfo returned the wrong line record.");
                status = NativeMethods.TrailInfo(output, Size(length), 2, nameBuffer, Size(name.Length), out info);
                Require(status == NativeMethods.Status.PartMissing && info.NameBytes == UIntPtr.Zero,
                    "TrailInfo did not report the end of the trails.");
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
            + "grip {}\n"
            + "trail { let ribbon = plane(bottom = 0mm, top = 700mm) }\n"
            + "on frame {\n"
            + "  let amount = (saber.speed / (8m / 1s)).clamp(0, 1)\n"
            + "  blade.body.color(#112233)\n"
            + "  blade.rib.color(mix(ribRest, ribFast, amount))\n"
            + "  trail.ribbon.color(mix(ribRest, ribFast, amount))\n"
            + "}");
        Require(definition.Open(script) is null, "Open rejected the frame color definition.");
        FrameProgram program = definition.ReadFrameProgram()
            ?? throw new InvalidOperationException("The motion definition did not produce a frame program.");

        var left = program.CreateUpdateBuffer();
        var right = program.CreateUpdateBuffer();
        Require(program.Evaluate(0f, left) == 3
            && left[0].TargetKind == 0 && left[0].TargetIndex == 1 && left[0].Color0 == 0x112233
            && left[1].TargetKind == 0 && left[1].TargetIndex == 0 && left[1].Color0 == 0x275D88
            && left[2].TargetKind == 1 && left[2].TargetIndex == 0 && left[2].Color0 == 0x275D88,
            "Frame color writes did not preserve statement order.");
        Require(program.Evaluate(4f, right) == 3 && right[1].Color0 == 0x54A3BD
            && right[2].Color0 == 0x54A3BD,
            "The half-speed frame color did not round sRGB channels up at the midpoint.");
        Require(program.Evaluate(12f, right) == 3 && right[1].Color0 == 0x80E8F2
            && right[2].Color0 == 0x80E8F2 && left[1].Color0 == 0x275D88
            && left[2].Color0 == 0x275D88,
            "Frame colors did not clamp or keep hand buffers independent.");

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
            Require(!competingEvaluation.Wait(TimeSpan.FromMilliseconds(100)) && left[1].Color0 == 0x275D88,
                "A different frame program bypassed the caller's output lock.");
            Require(program.Evaluate(4f, left) == 3 && left[1].Color0 == 0x54A3BD,
                "The caller could not evaluate and read while holding the output lock.");
        }
        Require(competingEvaluation.Wait(TimeSpan.FromSeconds(5)) && left[1].Color0 == 0x80E8F2,
            "The queued frame evaluation did not complete after the caller released its output lock.");

        Require(definition.Open(staticSample) is null && definition.ReadFrameProgram() is null,
            "Opening a static source left a stale frame program.");
        Require(program.Evaluate(4f, left) == 3 && left[1].Color0 == 0x54A3BD,
            "Opening other source changed the extracted frame program.");

        byte[] gradientScript = Encoding.UTF8.GetBytes(
            "blade { let body = box(1mm, 1mm, 1mm) }\n"
            + "grip {}\n"
            + "trail { let ribbon = plane(bottom = 0mm, top = 10mm) }\n"
            + "on frame {\n"
            + "  let t = (saber.speed / (8m / 1s)).clamp(0, 1)\n"
            + "  trail.ribbon.color(gradient(t context.playerColor, 1 #FF0000))\n"
            + "}");
        var gradientDefinition = new SaberDefinitionBuffer();
        Require(gradientDefinition.Open(gradientScript) is null,
            "Open rejected the gradient frame definition.");
        FrameProgram gradientProgram = gradientDefinition.ReadFrameProgram()
            ?? throw new InvalidOperationException("The gradient frame program was unavailable.");
        Require(Marshal.SizeOf<FrameUpdate>() == 48,
            "The frame update record has the wrong managed layout.");
        var gradientUpdates = gradientProgram.CreateUpdateBuffer();
        Require(gradientProgram.Evaluate(8f, gradientUpdates) == 1
            && gradientUpdates[0].TargetKind == 1
            && gradientUpdates[0].TargetIndex == 0
            && gradientUpdates[0].ColorKind == 1
            && gradientUpdates[0].StopCount == 2
            && gradientUpdates[0].Color0 == 0x01000000
            && gradientUpdates[0].Color1 == 0xFF0000
            && gradientUpdates[0].Position0 == 1f
            && gradientUpdates[0].Position1 == 1f,
            "Gradient frame updates did not preserve the player marker or clamped positions.");
    }

    private static void CheckMeshSurfaces(byte[] staticSample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(Marshal.SizeOf<MeshSurface>() == 104 && Marshal.SizeOf<SurfaceLight>() == 24,
            "The surface ABI has the wrong managed layout.");
        Require(definition.Open(staticSample) is null && definition.BuildMeshes().Single().Surface == null,
            "A plain box unexpectedly has surface effects.");

        byte[] script = Encoding.UTF8.GetBytes(
            "let grain = texture.noise(scale = 1.5mm, seed = 4294967295)\n"
            + "let cap = matcap().color(#253043)"
            + ".light(angle = 0deg, tilt = 90deg, intensity = 0.4, color = #A3CFFF, width = 60deg)\n"
            + "let steel = material().color(#A4ADB9).matcap(cap)"
            + ".texture(grain.range(0.82, 1)).normalMap(grain.toNormal(height = 0.08mm))\n"
            + "let stripes = texture.stripes(along = v, repeat = 12, colors = (#FFFFFF, #808080))\n"
            + "let wrap = material().color(#465369).texture(stripes)\n"
            + "blade { let body = box(40mm, 12mm, 700mm).material(steel) }\n"
            + "grip { let handle = cylinder(20mm, 150mm).material(wrap) }\n"
            + "trail {}\n"
            + "on frame {}");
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
            var status = NativeMethods.Open(source, Size(sample.Length), null, UIntPtr.Zero, output, Size(small.Length), null, UIntPtr.Zero, null, UIntPtr.Zero, out open);
            Require(status == NativeMethods.Status.BufferTooSmall && open.DefinitionBytes.ToUInt64() > 1, "Open did not report the required capacity.");
        }
        Require(small[0] == sentinel, "Open partially wrote an undersized definition buffer.");

        int definitionSize = NativeMethods.Length(open.DefinitionBytes);
        byte[] definition = new byte[definitionSize + 1];
        definition[definitionSize] = sentinel;
        byte[] meshName = { sentinel, sentinel, sentinel, sentinel, sentinel };
        var vertices = new MeshVertex[24];
        var indices = new uint[1];
        Require(Marshal.SizeOf<NativeMethods.MeshInfoResult>() == 24, "Unexpected mesh info result size.");
        vertices[0].X = 123;
        indices[0] = 123;
        fixed (byte* source = sample)
        fixed (byte* bytes = definition)
        fixed (byte* nameBuffer = meshName)
        fixed (MeshVertex* vertexBuffer = vertices)
        fixed (uint* indexBuffer = indices)
        {
            var status = NativeMethods.Open(source, Size(sample.Length), null, UIntPtr.Zero, bytes, Size(definition.Length), null, UIntPtr.Zero, null, UIntPtr.Zero, out open);
            Require(status == NativeMethods.Status.Ok && open.DefinitionBytes == Size(definitionSize), "Open failed with a large enough buffer.");
            Require(definition[definitionSize] == sentinel, "Open wrote past the definition length.");

            status = NativeMethods.BuildMesh(bytes, Size(definitionSize), 0, vertexBuffer, Size(vertices.Length), indexBuffer, Size(indices.Length), out var build);
            Require(status == NativeMethods.Status.BufferTooSmall && build.VertexCount == Size(24) && build.IndexCount == Size(36),
                "BuildMesh did not report both required counts.");
            Require(vertices[0].X == 123 && indices[0] == 123, "BuildMesh partially wrote an undersized mesh.");

            status = NativeMethods.BuildMesh(bytes, Size(definitionSize - 1), 0, vertexBuffer, Size(vertices.Length), indexBuffer, Size(indices.Length), out build);
            Require(status == NativeMethods.Status.InvalidDefinition && build.VertexCount == UIntPtr.Zero && build.IndexCount == UIntPtr.Zero,
                "BuildMesh accepted a truncated definition or returned nonzero counts.");
            status = NativeMethods.BuildMesh(bytes, Size(definitionSize), 1, vertexBuffer, Size(vertices.Length), indexBuffer, Size(indices.Length), out build);
            Require(status == NativeMethods.Status.PartMissing && build.VertexCount == UIntPtr.Zero && build.IndexCount == UIntPtr.Zero,
                "BuildMesh did not report an index past the named meshes.");
            Require(vertices[0].X == 123 && indices[0] == 123, "A rejected mesh build changed the outputs.");

            status = NativeMethods.MeshInfo(bytes, Size(definitionSize), 0, nameBuffer, Size(1), out var info);
            Require(status == NativeMethods.Status.BufferTooSmall && info.NameBytes == Size(4),
                "MeshInfo did not report the required UTF-8 length.");
            Require(meshName.All(value => value == sentinel), "MeshInfo partially wrote an undersized name buffer.");
            status = NativeMethods.MeshInfo(bytes, Size(definitionSize), 0, nameBuffer, Size(meshName.Length), out info);
            Require(status == NativeMethods.Status.Ok && info.NameBytes == Size(4) && info.Kind == MeshKind.Blade
                && info.ColorSrgb == 0x01000000 && info.Emission == 1f, "MeshInfo returned the wrong blade metadata.");
            Require(Encoding.UTF8.GetString(meshName, 0, 4) == "body" && meshName[4] == sentinel,
                "MeshInfo did not return exactly the name bytes.");
            status = NativeMethods.MeshInfo(bytes, Size(definitionSize), 1, nameBuffer, Size(meshName.Length), out info);
            Require(status == NativeMethods.Status.PartMissing && info.NameBytes == UIntPtr.Zero,
                "MeshInfo did not report the end of the named meshes.");
            status = NativeMethods.MeshInfo(bytes, Size(definitionSize + 1), 0, nameBuffer, Size(meshName.Length), out info);
            Require(status == NativeMethods.Status.InvalidDefinition && info.NameBytes == UIntPtr.Zero,
                "MeshInfo accepted bytes beyond the definition.");
        }
    }

    private static byte[] WithGrip(int gripLengthMm) => Encoding.UTF8.GetBytes(
        $"grip {{ let body = box(28mm, 24mm, {gripLengthMm}mm).move(z = -90mm).color(#A1530B).emission(0.5) }}\n"
        + "blade { let body = box(52mm, 32mm, 700mm).move(z = 350mm).color(#1256FF).emission(1.5) }\n"
        + "trail {}\n"
        + "on frame {}");

    private static void CheckConcurrentCalls(byte[] sample)
    {
        var definition = new SaberDefinitionBuffer();
        Require(definition.Open(sample) is null, "Open rejected the concurrent test sample.");
        byte[] badMaterial = Encoding.UTF8.GetBytes("blade { let body = box(52mm, 32mm, 700mm).material(missing) }");
        byte[] badWidth = Encoding.UTF8.GetBytes("blade { let body = box(-52mm, 32mm, 700mm) }");
        byte[] fixedColor = Encoding.UTF8.GetBytes(
            "blade { let body = box(52mm, 32mm, 500mm).move(z = 250mm).color(#1256FF).emission(1.5) } grip {} trail {} on frame {}");

        Parallel.For(0, 64, iteration =>
        {
            int choice = iteration % 4;
            if (choice == 0)
            {
                var error = definition.Open(badMaterial);
                Require(error.HasValue && error.Value.Message.Contains("unknown material `missing`"), "Incorrect material diagnostic.");
            }
            else if (choice == 1)
            {
                var error = definition.Open(badWidth);
                Require(error.HasValue && error.Value.Message.Contains("X dimension"), "Incorrect dimension diagnostic.");
            }
            else
            {
                Require(definition.Open(choice == 2 ? sample : fixedColor) is null, "The concurrent Open failed.");
            }

            NamedMesh output = definition.BuildMeshes().Single();
            Require(output.Mesh.Vertices.Count == 24 && output.Mesh.Indices.Count == 36,
                "Unexpected mesh size during concurrent calls.");
            float tip = output.Mesh.Vertices.Max(vertex => vertex.Z);
            if (output.Material.ColorSource == BladeColorSource.PlayerColor)
            {
                Near(output.Material.Emission, 1f, "concurrent default emission");
                Near(tip, 0.7f, "concurrent default material tip Z");
            }
            else
            {
                CheckFixedMaterial(output.Material);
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
