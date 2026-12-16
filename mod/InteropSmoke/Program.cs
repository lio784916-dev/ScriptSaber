using System;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using ScriptSaber.Interop;

internal sealed unsafe class Program
{
    private const uint LeftHand = AbiConstants.HAND_LEFT;
    private const uint RightHand = AbiConstants.HAND_RIGHT;
    private const string Catalog = "[{\"id\":\"sample.scriptsaber\",\"name\":\"Sample\"}]";
    private const string Prism = "let core = material().bloom(1)\n"
        + "blade { let body = box(52mm, 32mm, 700mm).move(z = 350mm).material(core) }\n"
        + "grip {}\ntrail { let ribbon = plane(bottom = 0mm, top = 700mm) }\n";

    private readonly NativeMethods native;

    private Program(NativeMethods native) => this.native = native;

    private static int Main()
    {
        try
        {
            using var native = NativeMethods.Load(Path.Combine(AppContext.BaseDirectory, "scriptsaber.dll"));
            new Program(native).Run();
            Console.WriteLine("InteropSmoke passed: ABI layout, panes, meshes, colors, SDF, state, adjusted source, Studio and AI commands, song events, and trails.");
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private void Run()
    {
        Require(Marshal.SizeOf<InputEvent>() == 24 && Marshal.OffsetOf<InputEvent>("Pane").ToInt32() == 20
            && Marshal.SizeOf<StepInfo>() == 56 && Marshal.OffsetOf<StepInfo>("AtlasGeneration").ToInt32() == 16
            && Marshal.OffsetOf<StepInfo>(nameof(StepInfo.PreviewContentGeneration)).ToInt32() == 36
            && Marshal.OffsetOf<StepInfo>(nameof(StepInfo.PreviewHandheld)).ToInt32() == 40
            && Marshal.OffsetOf<StepInfo>(nameof(StepInfo.PreviewTime)).ToInt32() == 48
            && Marshal.SizeOf<PreviewScene>() == 128
            && Marshal.OffsetOf<PreviewScene>(nameof(PreviewScene.FitCenterXM)).ToInt32() == 64
            && Marshal.OffsetOf<PreviewScene>(nameof(PreviewScene.ModelZoomMin)).ToInt32() == 92
            && Marshal.OffsetOf<PreviewScene>(nameof(PreviewScene.GridCount)).ToInt32() == 120
            && Marshal.SizeOf<PreviewGridLine>() == 32
            && Marshal.SizeOf<PreviewRigidTransform>() == 48
            && Marshal.SizeOf<PreviewTrailVertex>() == 40
            && Marshal.OffsetOf<PreviewGridLine>(nameof(PreviewGridLine.Mark)).ToInt32() == 28
            && Marshal.SizeOf<SaberInfo>() == 24 && Marshal.SizeOf<UiVertex>() == 48
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.BorderColor)).ToInt32() == 32
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.CornerRadius)).ToInt32() == 36
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.BorderWidth)).ToInt32() == 40
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.Reserved)).ToInt32() == 44
            && Marshal.SizeOf<UiBatch>() == 32 && Marshal.SizeOf<MeshMaterial>() == 84
            && Marshal.SizeOf<ParticleCamera>() == 48 && Marshal.SizeOf<ParticleVertex>() == 44
            && Marshal.OffsetOf<ParticleVertex>("Shape").ToInt32() == 40 && Marshal.SizeOf<ParticleCounts>() == 8
            && Marshal.SizeOf<FrameContext>() == 96 && Marshal.SizeOf<TrailSection>() == 52, "ABI layout");

        byte[] source = Utf8(Prism);
        byte[] parent;
        byte[] adjusted;
        Check(native.Create(HostKind.Desktop, out uint handle));
        try
        {
            Check(native.SetViewport(handle, Pane.Main, 960, 600, 1));
            Require(native.SetViewport(handle, Pane.Left, 320, 600, 1) == Status.InvalidArgument, "Desktop rejects side panes");
            byte[] settings = Utf8("{\"version\":1,\"enabled\":false,\"language\":\"ja\"}");
            fixed (byte* bytes = settings)
                Check(native.LoadState(handle, bytes, (uint)settings.Length));
            OpenExternal(handle, source, verifySavedState: true);
            Check(native.Saber(handle, ContentKind.Active, RightHand, out SaberInfo saber));
            Require(saber.Enabled == 0 && saber.MeshCount == 1 && saber.EventMask == 31, "disabled setting keeps the previewable saber");

            Check(native.SetPreviewPlayerColors(handle, 0xff030201, 0xff060504));
            Check(native.Step(handle, 0, out StepInfo step));
            Require(step.MeshGenerations[(int)Pane.Main] > 0 && step.MeshGenerations[(int)Pane.Left] == 0
                && step.MeshGenerations[(int)Pane.Right] == 0 && step.AtlasPages > 0, "Desktop Main generation");
            Require(step.PreviewHandheld == 0, "Desktop uses the pane preview");
            CheckUi(handle);
            CheckBox(handle);
            Check(native.PreviewScene(handle, out PreviewScene scene));
            Require(scene.GridCount == 18 && scene.Hand == 0, "preview grid count and hand");
            var grid = new PreviewGridLine[scene.GridCount];
            fixed (PreviewGridLine* lines = grid)
            {
                grid[0].Mark = 99;
                Require(native.PreviewGrid(handle, lines, scene.GridCount - 1, out uint required) == Status.BufferTooSmall
                    && required == scene.GridCount && grid[0].Mark == 99, "short grid buffer preserves output");
                Check(native.PreviewGrid(handle, lines, scene.GridCount, out uint written));
                Require(written == scene.GridCount, "preview grid length");
            }
            Require(grid[0].Mark == 1 && grid[0].EndZ == 0f && grid[1].Mark == 1 && grid[1].EndZ == 1f,
                "preview grid marks in metres");

            using var viewer = ReadState(handle);
            string originalId = viewer.RootElement.GetProperty("contentId").GetString()!;
            Click(handle, 650, 36);
            Click(handle, 870, 162);
            byte[] payload = TakeAction(handle, ActionKind.SaveAdjusted, out uint action);
            using var save = JsonDocument.Parse(payload);
            Require(save.RootElement.GetProperty("parentContentId").GetString() == originalId, "derived parent ID");
            parent = Utf8(originalId);
            adjusted = Utf8(save.RootElement.GetProperty("source").GetString()!);
            Require(Encoding.UTF8.GetString(adjusted).Contains("thickness"), "derived source contains adjustment");
            Check(native.CompleteIo(handle, action, 0, null, 0));
            Require(ReadAdjusted(handle), "active derived work");

            using var opened = SourceCommand(handle, "open", source);
            Require(opened.RootElement.GetProperty("result").GetProperty("steps").GetInt32() > 0, "Source open steps");
            using var sourcePage = ReadState(handle);
            Require(sourcePage.RootElement.GetProperty("page").GetString() == "source", "Source tab");
            using var guide = SourceCommand(handle, "ai-guide");
            string guideText = guide.RootElement.GetProperty("result").GetProperty("guide").GetString()!;
            Require(guideText.Contains("ScriptSaber v1 DSL reference") && guideText.Contains("live ai"),
                "AI guide includes the DSL reference and live command");
            using var get = SourceCommand(handle, "ai get");
            var current = get.RootElement.GetProperty("result");
            Require(current.GetProperty("source").GetString() == Encoding.UTF8.GetString(source)
                && current.GetProperty("diagnostics").GetArrayLength() == 0
                && current.GetProperty("stepCount").GetInt32() > 0
                && !current.TryGetProperty("steps", out _), "AI get returns the draft and step count");
            using var aiSteps = SourceCommand(handle, "ai get --fields steps");
            Require(aiSteps.RootElement.GetProperty("result").GetProperty("steps").GetArrayLength()
                == current.GetProperty("stepCount").GetInt32(), "AI get explicitly returns step details");
            byte[] outline = Encoding.UTF8.GetBytes(
                "blade { let outline = path2(0mm, 0mm).lineTo(4mm, 0mm).lineTo(0mm, 4mm).close()\nlet body = box(10mm, 10mm, 700mm) } grip {} trail {}");
            using var outlined = SourceCommand(handle, "open", outline);
            using var pathStep = SourceCommand(handle, "step 1");
            using var section = ReadState(handle);
            Require(section.RootElement.GetProperty("source").GetProperty("displayMode").GetString() == "section",
                "Source section view follows the path2 step");
        }
        finally
        {
            Check(native.Destroy(handle));
        }

        Check(native.Create(HostKind.Web, out handle));
        try
        {
            Check(native.SetViewport(handle, Pane.Main, 960, 600, 1));
            fixed (byte* id = parent, bytes = adjusted)
                Check(native.RegisterAdjustedSource(handle, id, (uint)parent.Length, bytes, (uint)adjusted.Length));
            OpenExternal(handle, source, verifySavedState: false);
            Require(ReadAdjusted(handle), "restored derived work");
            Click(handle, 650, 36);
            Click(handle, 650, 76);
            byte[] payload = TakeAction(handle, ActionKind.SaveAdjusted, out uint action);
            using var reset = JsonDocument.Parse(payload);
            Require(reset.RootElement.GetProperty("source").GetString() == "" && !ReadAdjusted(handle),
                "Reset requests deletion and restores the original");
            Check(native.CompleteIo(handle, action, 0, null, 0));
        }
        finally
        {
            Check(native.Destroy(handle));
        }

        Check(native.Create(HostKind.Vr, out handle));
        try
        {
            foreach (Pane pane in new[] { Pane.Main, Pane.Left, Pane.Right })
                Check(native.SetViewport(handle, pane, 480, 600, 1));
            Check(native.Step(handle, 0, out StepInfo step));
            Require(step.MeshGenerations[(int)Pane.Left] > 0 && step.MeshGenerations[(int)Pane.Right] > 0,
                "VR has separate side mesh generations");
            Require(step.PreviewHandheld == 1 && step.PreviewTime == 0.0, "VR opens with handheld preview at the initial trial time");
            Require(native.UiMesh(handle, Pane.Right, null, 0, null, 0, null, 0, out UiMeshInfo right) == Status.BufferTooSmall
                && right.VertexCount > 0, "right pane mesh");
            CheckGameplay(handle);
        }
        finally
        {
            Check(native.Destroy(handle));
        }
    }

    private void OpenExternal(uint handle, byte[] source, bool verifySavedState)
    {
        byte[] catalog = Utf8(Catalog);
        byte[] file = Utf8("sample.scriptsaber");
        fixed (byte* catalogBytes = catalog, id = file)
        {
            Check(native.SyncCatalog(handle, catalogBytes, (uint)catalog.Length));
            Check(native.SelectSource(handle, id, (uint)file.Length));
        }
        byte[] settings = TakeAction(handle, ActionKind.SaveState, out uint save);
        if (verifySavedState)
        {
            using var saved = JsonDocument.Parse(settings);
            Require(!saved.RootElement.GetProperty("enabled").GetBoolean()
                && saved.RootElement.GetProperty("language").GetString() == "ja"
                && saved.RootElement.GetProperty("selected").GetString() == "sample.scriptsaber", "SaveState round trip");
        }
        Check(native.CompleteIo(handle, save, 0, null, 0));
        byte[] read = TakeAction(handle, ActionKind.ReadSource, out uint request);
        Require(read.SequenceEqual(file), "ReadSource payload");
        fixed (byte* bytes = source)
            Check(native.CompleteIo(handle, request, 0, bytes, (uint)source.Length));
    }

    private void CheckUi(uint handle)
    {
        UiVertex marker = new UiVertex { Color = 0xaabbccdd };
        Require(native.UiMesh(handle, Pane.Main, null, 0, &marker, 1, null, 0, out UiMeshInfo counts) == Status.BufferTooSmall
            && counts.BatchCount > 1 && counts.VertexCount > 1 && marker.Color == 0xaabbccdd, "short UI buffer is untouched");
        var batches = new UiBatch[counts.BatchCount];
        var vertices = new UiVertex[counts.VertexCount];
        var indices = new uint[counts.IndexCount];
        fixed (UiBatch* batch = batches)
        fixed (UiVertex* vertex = vertices)
        fixed (uint* index = indices)
            Check(native.UiMesh(handle, Pane.Main, batch, counts.BatchCount, vertex, counts.VertexCount, index, counts.IndexCount, out _));
        Require(batches.Any(batch => batch.AtlasPage == 0) && vertices.Any(vertex => vertex.Kind == AbiConstants.UI_SDF)
            && indices.All(index => index < vertices.Length), "clipped vector UI");
        Require(native.UiAtlas(handle, 0, null, 0, out AtlasInfo atlas) == Status.BufferTooSmall
            && atlas.Width == 1024 && atlas.Height == 1024, "Japanese SDF atlas");
        var pixels = new byte[atlas.ByteCount];
        fixed (byte* bytes = pixels)
            Check(native.UiAtlas(handle, 0, bytes, atlas.ByteCount, out _));
        Require(pixels.Any(pixel => pixel > 127), "SDF atlas pixels");
    }

    private void CheckBox(uint handle)
    {
        Require(native.SaberMesh(handle, ContentKind.Active, RightHand, 0, null, 0, null, 0, out MeshInfo mesh) == Status.BufferTooSmall
            && mesh.VertexCount == 24 && mesh.IndexCount == 36 && mesh.Part == MeshKind.Blade, "blade box topology");
        var right = new MeshVertex[mesh.VertexCount];
        var left = new MeshVertex[mesh.VertexCount];
        var indices = new uint[mesh.IndexCount];
        fixed (MeshVertex* r = right, l = left)
        fixed (uint* i = indices)
        {
            Check(native.SaberMesh(handle, ContentKind.Active, RightHand, 0, r, mesh.VertexCount, i, mesh.IndexCount, out _));
            Check(native.SaberMesh(handle, ContentKind.Active, LeftHand, 0, l, mesh.VertexCount, i, mesh.IndexCount, out _));
        }
        Require(Near(right.Max(v => v.X) - right.Min(v => v.X), 0.052f)
            && Near(right.Max(v => v.Y) - right.Min(v => v.Y), 0.032f)
            && Near(right.Min(v => v.Z), 0) && Near(right.Max(v => v.Z), 0.7f)
            && right.Zip(left, (r, l) => Math.Abs(r.X + l.X) < 0.00001f).All(value => value), "box dimensions and hand reflection");
        CheckName(handle, AbiConstants.PAINT_MESH, "body");
        Check(native.SaberMaterial(handle, ContentKind.Active, RightHand, 0, out MeshMaterial material));
        Require(material.ColorSource == BladeColorSource.PlayerColor && material.Bloom == 1, "surface material");
        Check(native.PreviewMeshInverse(handle, 0, out PreviewRigidTransform inverse));
        Require(Near(inverse.M00, 1) && Near(inverse.M11, 1) && Near(inverse.M22, 1)
            && Near(inverse.M13, -0.12f) && native.PreviewMeshInverse(handle, 2, out _) == Status.NotFound,
            "inverse left placement and out-of-range mesh");
        Require(native.PreviewMesh(handle, 0, null, 0, null, 0, out MeshInfo leftPreview) == Status.BufferTooSmall
            && native.PreviewMesh(handle, 1, null, 0, null, 0, out MeshInfo rightPreview) == Status.BufferTooSmall
            && leftPreview.Color == 0xff030201 && rightPreview.Color == 0xff060504, "independent preview colors");
    }

    private void CheckName(uint handle, uint target, string expected)
    {
        var bytes = new byte[32];
        uint length;
        fixed (byte* buffer = bytes)
            Check(native.SaberName(handle, ContentKind.Active, RightHand, target, 0, buffer, (uint)bytes.Length, out length));
        Require(Encoding.UTF8.GetString(bytes, 0, (int)length) == expected, "named mesh or trail");
    }

    private void CheckGameplay(uint handle)
    {
        OpenExternal(handle, Utf8(@"
            blade {
                let body = box(30mm, 35mm, 600mm).onFrame {
                    let color = match events.latest() {
                        noteCut => #0066AA,
                        _ => #112233,
                    }
                    self.color(color)
                }
            }
            grip {}
            trail {
                let ribbon = plane(bottom = 0mm, top = 600mm, color = gradient(0 context.playerColor, 1 #0000FF))
            }
            particles { let p = point(rate=0, shape=ring).burst(on=events.noteCut,count=2) }
        "), verifySavedState: false);
        CheckName(handle, AbiConstants.PAINT_TRAIL, "ribbon");
        Check(native.NotifyGame(handle, new GameNotification { Time = 1, Kind = FrameEvent.NoteCut, Hand = LeftHand }));
        Check(native.NotifyGame(handle, new GameNotification {
            Time = 1.1, Kind = (FrameEvent)AbiConstants.EVENT_COMBO, Hand = AbiConstants.HAND_SONG, Value = 7
        }));
        var sample = new FrameSample { Hand = LeftHand, Time = 1.25 };
        Check(native.SongContext(handle, sample, out FrameContext context));
        Require(context.Combo == 7 && context.Latest == FrameEvent.NoteCut && context.NoteCut.Count == 1
            && context.NoteCut.Elapsed == 0.25, "combo notification preserves the latest cut");
        EvaluatedPaint left, right;
        Check(native.EvaluateFrame(handle, ContentKind.Active, sample, &left, 1, out uint paintCount));
        sample.Hand = RightHand;
        Check(native.EvaluateFrame(handle, ContentKind.Active, sample, &right, 1, out _));
        Require(paintCount == 1 && left.Paint.First.Color == 0xffaa6600 && right.Paint.First.Color == 0xff332211,
            "frame paints use independent hand histories");

        var camera = new ParticleCamera { RightX = 1, UpY = 1, ForwardZ = 1 };
        var particlePose = new TrailFrame { Time = 1.25f, RotationW = 1 };
        ParticleVertex* vertices = stackalloc ParticleVertex[8];
        uint* indices = stackalloc uint[12];
        Require(native.ParticleGeometry(handle, ContentKind.Active, LeftHand, &particlePose, camera, 0, 255,
            null, 0, null, 0, out ParticleCounts particles) == Status.BufferTooSmall
            && particles.Additive == 2 && particles.Alpha == 0, "particle probe");
        Require(native.ParticleGeometry(handle, ContentKind.Active, LeftHand, &particlePose, camera, 0, 255,
            vertices, 8, indices, 11, out particles) == Status.BufferTooSmall, "short particle index buffer");
        particlePose.Time = 2;
        Check(native.ParticleGeometry(handle, ContentKind.Active, LeftHand, &particlePose, camera, 0, 255,
            vertices, 8, indices, 12, out particles));
        Require(particles.Additive == 2 && vertices[0].Shape == 4 && vertices[0].R == 1.5f
            && indices[11] == 7, "particle copy after uncommitted probe");
        Check(native.ParticleGeometry(handle, ContentKind.Active, RightHand, &particlePose, camera, 0, 255,
            vertices, 8, indices, 12, out particles));
        Require(particles.Additive == 0, "independent particle hands");

        const int sectionCapacity = 64;
        TrailSection* sections = stackalloc TrailSection[sectionCapacity];
        var pose = new TrailFrame { Time = 1, RotationW = 1 };
        Check(native.TrailGeometry(handle, ContentKind.Active, RightHand, 0, pose, null, sections, sectionCapacity, out uint count));
        Require(count == 0, "first trail pose has no geometry");
        pose.Time = 1.05f;
        pose.BottomX = 0.15f;
        pose.RotationY = 1;
        Check(native.TrailGeometry(handle, ContentKind.Active, RightHand, 0, pose, null, sections, sectionCapacity, out count));
        Check(native.TrailPoseCount(handle, ContentKind.Active, RightHand, 0, out uint poses));
        Require(count > 2 && poses == 2 && Near(sections[0].SecondZ, 0.6f)
            && Near(sections[count - 1].SecondX, 0.75f) && Near(sections[count - 1].SecondZ, 0),
            "trail rotation maps local +Z to world +X");
        float* ages = stackalloc float[] { 0f, 1f };
        TrailColorSample* colors = stackalloc TrailColorSample[2];
        Check(native.TrailColors(handle, ContentKind.Active, 0, &sample, 0xff0000ff, ages, 2, colors, 2, out count));
        Require(count == 2 && colors[0].Color == 0xff0000ff && colors[0].BloomAlpha == 1
            && colors[1].Color == 0xffff0000 && colors[1].BloomAlpha == 0, "trail colors and Bloom");
        Check(native.ResetSong(handle));
        Check(native.SongTime(handle, out double time));
        Check(native.TrailPoseCount(handle, ContentKind.Active, RightHand, 0, out poses));
        Require(time == 0 && poses == 0, "song and trail reset");
    }

    private void Click(uint handle, float x, float y)
    {
        var input = new InputEvent { Kind = InputKind.Press, Pane = Pane.Main, X = x / 960, Y = y / 600 };
        Check(native.PushInput(handle, input, null, 0));
        input.Kind = InputKind.Release;
        Check(native.PushInput(handle, input, null, 0));
        Check(native.Step(handle, 0, out _));
    }

    private bool ReadAdjusted(uint handle)
    {
        using var state = ReadState(handle);
        return state.RootElement.GetProperty("adjusted").GetBoolean();
    }

    private JsonDocument ReadState(uint handle)
    {
        Require(native.ViewerState(handle, null, 0, out uint count) == Status.BufferTooSmall, "viewer state size");
        byte[] json = new byte[count];
        fixed (byte* bytes = json)
            Check(native.ViewerState(handle, bytes, count, out _));
        return JsonDocument.Parse(json);
    }

    private JsonDocument SourceCommand(uint handle, string command, byte[]? source = null)
    {
        byte[] name = Utf8(command);
        uint sourceLength = (uint)(source?.Length ?? 0);
        byte[] json;
        fixed (byte* commandBytes = name, sourceBytes = source)
        {
            Require(native.StudioCommand(handle, commandBytes, (uint)name.Length, sourceBytes, sourceLength, null, 0, out uint count)
                == Status.BufferTooSmall, $"Source command size: {command}");
            json = new byte[count];
            fixed (byte* output = json)
                Check(native.StudioCommand(handle, commandBytes, (uint)name.Length, sourceBytes, sourceLength, output, count, out _));
        }
        var reply = JsonDocument.Parse(json);
        Require(reply.RootElement.GetProperty("ok").GetBoolean(), reply.RootElement.ToString());
        return reply;
    }

    private byte[] TakeAction(uint handle, ActionKind kind, out uint action)
    {
        Status status = native.PollAction(handle, null, 0, out ActionInfo info);
        Require(status == Status.BufferTooSmall || status == Status.Ok, $"expected {kind} action, got {status}");
        byte[] bytes = new byte[info.ByteCount];
        if (status == Status.BufferTooSmall)
        {
            fixed (byte* buffer = bytes)
                Check(native.PollAction(handle, buffer, (uint)bytes.Length, out info));
        }
        Require(info.Kind == kind, $"expected {kind} action, got {info.Kind}");
        action = info.Id;
        return bytes;
    }

    private static byte[] Utf8(string value) => Encoding.UTF8.GetBytes(value);
    private static bool Near(float left, float right) => Math.Abs(left - right) < 0.00001f;
    private static void Check(Status status, [CallerArgumentExpression("status")] string? call = null)
        => Require(status == Status.Ok, $"{call} returned {status}");
    private static void Require(bool condition, string label)
    {
        if (!condition) throw new InvalidOperationException($"Interop check failed: {label}.");
    }
}
