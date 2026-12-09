using System;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using static Native;

internal static unsafe class Program
{
    private const uint LeftHand = 0;
    private const uint RightHand = 1;
    private const string Catalog = "[{\"id\":\"sample.scriptsaber\",\"name\":\"Sample\"}]";

    private static int Main()
    {
        try
        {
            Run();
            Console.WriteLine("InteropSmoke passed: ABI layout, panes, meshes, colors, SDF, state, adjusted source, Studio and AI commands, song events, and trails.");
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static void Run()
    {
        Require(Marshal.SizeOf<InputEvent>() == 24 && Marshal.OffsetOf<InputEvent>("Pane").ToInt32() == 20
            && Marshal.SizeOf<StepInfo>() == 40 && Marshal.OffsetOf<StepInfo>("AtlasGeneration").ToInt32() == 16
            && Marshal.SizeOf<SaberInfo>() == 24 && Marshal.SizeOf<UiVertex>() == 48
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.BorderColor)).ToInt32() == 32
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.CornerRadius)).ToInt32() == 36
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.BorderWidth)).ToInt32() == 40
            && Marshal.OffsetOf<UiVertex>(nameof(UiVertex.Reserved)).ToInt32() == 44
            && Marshal.SizeOf<UiBatch>() == 32 && Marshal.SizeOf<MaterialInfo>() == 84
            && Marshal.SizeOf<SongContext>() == 96 && Marshal.SizeOf<TrailSection>() == 52, "ABI layout");

        byte[] source = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "compact-prism-core.scriptsaber"));
        byte[] parent;
        byte[] adjusted;
        Check(Create(HostKind.Desktop, out uint handle));
        try
        {
            Check(SetViewport(handle, Pane.Main, 960, 600, 1));
            Require(SetViewport(handle, Pane.Left, 320, 600, 1) == Status.InvalidArgument, "Desktop rejects side panes");
            byte[] settings = Utf8("{\"version\":1,\"enabled\":false,\"language\":\"ja\"}");
            Check(LoadState(handle, settings, (uint)settings.Length));
            OpenExternal(handle, source, verifySavedState: true);
            Check(ActiveSaber(handle, RightHand, out SaberInfo saber));
            Require(saber.Enabled == 0 && saber.MeshCount == 1 && saber.EventMask == 31, "disabled setting keeps the previewable saber");

            Check(SetPreviewPlayerColors(handle, 0xff030201, 0xff060504));
            Check(Step(handle, 0, out StepInfo step));
            Require(step.MeshGenerations[(int)Pane.Main] > 0 && step.MeshGenerations[(int)Pane.Left] == 0
                && step.MeshGenerations[(int)Pane.Right] == 0 && step.AtlasPages > 0, "Desktop Main generation");
            CheckUi(handle);
            CheckBox(handle);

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
            Check(Complete(handle, action, 0, null, 0));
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
            Check(Destroy(handle));
        }

        Check(Create(HostKind.Web, out handle));
        try
        {
            Check(SetViewport(handle, Pane.Main, 960, 600, 1));
            Check(RegisterAdjusted(handle, parent, (uint)parent.Length, adjusted, (uint)adjusted.Length));
            OpenExternal(handle, source, verifySavedState: false);
            Require(ReadAdjusted(handle), "restored derived work");
            Click(handle, 650, 36);
            Click(handle, 650, 76);
            byte[] payload = TakeAction(handle, ActionKind.SaveAdjusted, out uint action);
            using var reset = JsonDocument.Parse(payload);
            Require(reset.RootElement.GetProperty("source").GetString() == "" && !ReadAdjusted(handle),
                "Reset requests deletion and restores the original");
            Check(Complete(handle, action, 0, null, 0));
        }
        finally
        {
            Check(Destroy(handle));
        }

        Check(Create(HostKind.Vr, out handle));
        try
        {
            foreach (Pane pane in new[] { Pane.Main, Pane.Left, Pane.Right })
                Check(SetViewport(handle, pane, 480, 600, 1));
            Check(Step(handle, 0, out StepInfo step));
            Require(step.MeshGenerations[(int)Pane.Left] > 0 && step.MeshGenerations[(int)Pane.Right] > 0,
                "VR has separate side mesh generations");
            Require(UiMesh(handle, Pane.Right, null, 0, null, 0, null, 0, out UiMeshInfo right) == Status.BufferTooSmall
                && right.VertexCount > 0, "right pane mesh");
            CheckGameplay(handle);
        }
        finally
        {
            Check(Destroy(handle));
        }
    }

    private static void OpenExternal(uint handle, byte[] source, bool verifySavedState)
    {
        byte[] catalog = Utf8(Catalog);
        Check(SyncCatalog(handle, catalog, (uint)catalog.Length));
        byte[] file = Utf8("sample.scriptsaber");
        Check(SelectSource(handle, file, (uint)file.Length));
        byte[] settings = TakeAction(handle, ActionKind.SaveState, out uint save);
        if (verifySavedState)
        {
            using var saved = JsonDocument.Parse(settings);
            Require(!saved.RootElement.GetProperty("enabled").GetBoolean()
                && saved.RootElement.GetProperty("language").GetString() == "ja"
                && saved.RootElement.GetProperty("selected").GetString() == "sample.scriptsaber", "SaveState round trip");
        }
        Check(Complete(handle, save, 0, null, 0));
        byte[] read = TakeAction(handle, ActionKind.ReadSource, out uint request);
        Require(read.SequenceEqual(file), "ReadSource payload");
        Check(Complete(handle, request, 0, source, (uint)source.Length));
    }

    private static void CheckUi(uint handle)
    {
        UiVertex marker = new UiVertex { Color = 0xaabbccdd };
        Require(UiMesh(handle, Pane.Main, null, 0, &marker, 1, null, 0, out UiMeshInfo counts) == Status.BufferTooSmall
            && counts.BatchCount > 1 && counts.VertexCount > 1 && marker.Color == 0xaabbccdd, "short UI buffer is untouched");
        var batches = new UiBatch[counts.BatchCount];
        var vertices = new UiVertex[counts.VertexCount];
        var indices = new uint[counts.IndexCount];
        fixed (UiBatch* batch = batches)
        fixed (UiVertex* vertex = vertices)
        fixed (uint* index = indices)
            Check(UiMesh(handle, Pane.Main, batch, counts.BatchCount, vertex, counts.VertexCount, index, counts.IndexCount, out _));
        Require(batches.Any(batch => batch.AtlasPage == 0) && vertices.Any(vertex => vertex.Kind == 1)
            && indices.All(index => index < vertices.Length), "clipped vector UI");
        Require(UiAtlas(handle, 0, null, 0, out AtlasInfo atlas) == Status.BufferTooSmall
            && atlas.Width == 1024 && atlas.Height == 1024, "Japanese SDF atlas");
        var pixels = new byte[atlas.ByteCount];
        Check(UiAtlas(handle, 0, pixels, atlas.ByteCount, out _));
        Require(pixels.Any(pixel => pixel > 127), "SDF atlas pixels");
    }

    private static void CheckBox(uint handle)
    {
        Require(ActiveMesh(handle, RightHand, 0, null, 0, null, 0, out MeshInfo mesh) == Status.BufferTooSmall
            && mesh.VertexCount == 24 && mesh.IndexCount == 36 && mesh.Part == 0, "blade box topology");
        var right = new MeshVertex[mesh.VertexCount];
        var left = new MeshVertex[mesh.VertexCount];
        var indices = new uint[mesh.IndexCount];
        fixed (MeshVertex* r = right, l = left)
        fixed (uint* i = indices)
        {
            Check(ActiveMesh(handle, RightHand, 0, r, mesh.VertexCount, i, mesh.IndexCount, out _));
            Check(ActiveMesh(handle, LeftHand, 0, l, mesh.VertexCount, i, mesh.IndexCount, out _));
        }
        Require(Near(right.Max(v => v.X) - right.Min(v => v.X), 0.052f)
            && Near(right.Max(v => v.Y) - right.Min(v => v.Y), 0.032f)
            && Near(right.Min(v => v.Z), 0) && Near(right.Max(v => v.Z), 0.7f)
            && right.Zip(left, (r, l) => Math.Abs(r.X + l.X) < 0.00001f).All(value => value), "box dimensions and hand reflection");
        CheckName(handle, 0, "body");
        Check(ActiveMaterial(handle, RightHand, 0, out MaterialInfo material));
        Require(material.ColorSource == 1 && material.Bloom == 1, "surface material");
        Require(PreviewMesh(handle, 0, null, 0, null, 0, out MeshInfo leftPreview) == Status.BufferTooSmall
            && PreviewMesh(handle, 1, null, 0, null, 0, out MeshInfo rightPreview) == Status.BufferTooSmall
            && leftPreview.Color == 0xff030201 && rightPreview.Color == 0xff060504, "independent preview colors");
    }

    private static void CheckName(uint handle, uint target, string expected)
    {
        var bytes = new byte[32];
        Check(ActiveName(handle, RightHand, target, 0, bytes, (uint)bytes.Length, out uint length));
        Require(Encoding.UTF8.GetString(bytes, 0, (int)length) == expected, "named mesh or trail");
    }

    private static void CheckGameplay(uint handle)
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
        "), verifySavedState: false);
        CheckName(handle, 1, "ribbon");
        Check(NotifyGame(handle, new GameNotification { Time = 1, Kind = 1, Hand = LeftHand }));
        var sample = new FrameSample { Hand = LeftHand, Time = 1.25 };
        Check(ReadSongContext(handle, sample, out SongContext context));
        Require(context.Latest == 1 && context.NoteCut.Count == 1 && context.NoteCut.Elapsed == 0.25, "ordered song notification");
        Check(EvaluateFrame(handle, sample, out EvaluatedPaint left, 1, out uint paintCount));
        sample.Hand = RightHand;
        Check(EvaluateFrame(handle, sample, out EvaluatedPaint right, 1, out _));
        Require(paintCount == 1 && left.Paint.First.Color == 0xffaa6600 && right.Paint.First.Color == 0xff332211,
            "frame paints use independent hand histories");

        var sections = new TrailSection[64];
        var pose = new TrailFrame { Time = 1, TipZ = 1 };
        Check(TrailGeometry(handle, RightHand, 0, pose, IntPtr.Zero, sections, (uint)sections.Length, out uint count));
        Require(count == 0, "first trail pose has no geometry");
        pose.Time = 1.05f;
        pose.BottomX = pose.TipX = 0.15f;
        Check(TrailGeometry(handle, RightHand, 0, pose, IntPtr.Zero, sections, (uint)sections.Length, out count));
        Check(TrailPoseCount(handle, RightHand, 0, out uint poses));
        Require(count >= 2 && poses == 2, "trail sections");
        var colors = new TrailColorSample[2];
        Check(TrailColors(handle, 0, sample, 0xff0000ff, new[] { 0f, 1f }, 2, colors, 2, out count));
        Require(count == 2 && colors[0].Color == 0xff0000ff && colors[0].BloomAlpha == 1
            && colors[1].Color == 0xffff0000 && colors[1].BloomAlpha == 0, "trail colors and Bloom");
        Check(ResetSong(handle));
        Check(SongTime(handle, out double time));
        Check(TrailPoseCount(handle, RightHand, 0, out poses));
        Require(time == 0 && poses == 0, "song and trail reset");
    }

    private static void Click(uint handle, float x, float y)
    {
        var input = new InputEvent { Kind = 1, Pane = Pane.Main, X = x / 960, Y = y / 600 };
        Check(PushInput(handle, input, null, 0));
        input.Kind = 2;
        Check(PushInput(handle, input, null, 0));
        Check(Step(handle, 0, out _));
    }

    private static bool ReadAdjusted(uint handle)
    {
        using var state = ReadState(handle);
        return state.RootElement.GetProperty("adjusted").GetBoolean();
    }

    private static JsonDocument ReadState(uint handle)
    {
        Require(ViewerState(handle, null, 0, out uint count) == Status.BufferTooSmall, "viewer state size");
        byte[] json = new byte[count];
        Check(ViewerState(handle, json, count, out _));
        return JsonDocument.Parse(json);
    }

    private static JsonDocument SourceCommand(uint handle, string command, byte[]? source = null)
    {
        byte[] name = Utf8(command);
        uint sourceLength = (uint)(source?.Length ?? 0);
        Require(StudioCommand(handle, name, (uint)name.Length, source, sourceLength, null, 0, out uint count)
            == Status.BufferTooSmall, $"Source command size: {command}");
        byte[] json = new byte[count];
        Check(StudioCommand(handle, name, (uint)name.Length, source, sourceLength, json, count, out _));
        var reply = JsonDocument.Parse(json);
        Require(reply.RootElement.GetProperty("ok").GetBoolean(), reply.RootElement.ToString());
        return reply;
    }

    private static byte[] TakeAction(uint handle, ActionKind kind, out uint action)
    {
        Status status = PollAction(handle, null, 0, out ActionInfo info);
        Require(status == Status.BufferTooSmall || status == Status.Ok, $"expected {kind} action, got {status}");
        byte[] bytes = new byte[info.ByteCount];
        if (status == Status.BufferTooSmall) Check(PollAction(handle, bytes, (uint)bytes.Length, out info));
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
