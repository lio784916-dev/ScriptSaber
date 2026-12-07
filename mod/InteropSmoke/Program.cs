using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using ScriptSaber.Interop;

internal static class Program
{
    private static int Main()
    {
        try
        {
            Run();
            Console.WriteLine("Windows scriptsaber.dll: C# ABI, SDF UI, named meshes, materials, game notifications and trails passed.");
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static unsafe void Run()
    {
        using var native = new NativeMethods(Path.Combine(AppContext.BaseDirectory, "scriptsaber.dll"));
        using var app = new RuntimeSession(native);
        Require(Marshal.SizeOf<UiVertex>() == 32 && Marshal.SizeOf<UiBatch>() == 32
            && Marshal.SizeOf<FrameContext>() == 96 && Marshal.SizeOf<TrailInfo>() == 108, "ABI layout");
        app.SetViewport(960, 600);
        app.SyncCatalog(Utf8("[{\"id\":\"sample.scriptsaber\",\"name\":\"Sample\"}]"));
        app.Select("sample.scriptsaber");
        Require(app.TryAction(out ActionInfo read, out byte[] file) && read.Kind == ActionKind.ReadSource
            && Encoding.UTF8.GetString(file) == "sample.scriptsaber", "source action");
        byte[] box = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "compact-prism-core.scriptsaber"));
        RuntimeSession.Check(app.Complete(read, 0, box));

        SaberInfo saber = app.Saber(RuntimeSession.Right);
        Require(saber.StockBody == 0 && saber.MeshCount == 1, "custom blade");
        MeshBuffer mesh = app.Mesh(RuntimeSession.Right, 0);
        MeshBuffer left = app.Mesh(RuntimeSession.Left, 0);
        Require(app.Name(RuntimeSession.Right, 0, 0) == "body" && mesh.Info.Part == MeshKind.Blade, "named blade");
        Require(mesh.Vertices.Count == 24 && mesh.Indices.Count == 36, "box topology");
        MeshVertex[] vertices = mesh.Vertices.ToArray();
        Require(Near(vertices.Max(v => v.X) - vertices.Min(v => v.X), .052f)
            && Near(vertices.Max(v => v.Y) - vertices.Min(v => v.Y), .032f)
            && Near(vertices.Min(v => v.Z), 0f) && Near(vertices.Max(v => v.Z), .7f), "box dimensions");
        Require(vertices.Zip(left.Vertices, (right, mirrored) => Near(right.X, -mirrored.X)).All(value => value), "left reflection");
        MeshMaterial material = app.Material(RuntimeSession.Right, 0);
        Require(material.ColorSource == BladeColorSource.PlayerColor && material.Bloom == 1f, "surface material");
        Require(app.Register("sample.scriptsaber", Utf8("blade {")) == Status.InvalidSource
            && app.Saber(RuntimeSession.Right).MeshCount == 1, "invalid edit leaves active material and mesh");

        app.LoadState(Utf8("{\"version\":1,\"language\":\"ja\"}"));
        StepInfo step = app.Step(0);
        var ui = app.UiMesh();
        var atlas = app.Atlas(0, 0);
        Require(step.AtlasPages > 0 && atlas.Info.Width == 1024 && atlas.Info.Height == 1024 && atlas.Pixels?.Any(pixel => pixel > 127) == true,
            "Japanese linear atlas");
        Require(ui.Batches.Any(batch => batch.AtlasPage == 0) && ui.Vertices.Any(vertex => vertex.Kind == 1)
            && ui.Indices.All(index => index < ui.Vertices.Length), "clipped vector UI");

        app.Select("sample.scriptsaber");
        Require(app.TryAction(out read, out _), "select source for dynamic smoke");
        RuntimeSession.Check(app.Complete(read, 0, Utf8(@"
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
        ")));
        app.Notify(new GameNotification { Time = 1d, Kind = FrameEvent.NoteCut, Hand = RuntimeSession.Left });
        var sample = new FrameSample { Hand = RuntimeSession.Left, Time = 1.25d };
        FrameContext context = app.SongContext(sample);
        Require(context.Latest == FrameEvent.NoteCut && context.NoteCut.Count == 1 && context.NoteCut.Elapsed == 0.25d,
            "time-ordered notification");
        EvaluatedPaint[] paints = Array.Empty<EvaluatedPaint>();
        Require(app.Evaluate(sample, ref paints) == 1 && paints[0].Paint.First.Color == 0xFFAA6600u, "evaluated paint");
        sample.Hand = RuntimeSession.Right;
        Require(app.Evaluate(sample, ref paints) == 1 && paints[0].Paint.First.Color == 0xFF332211u, "other hand history");
        Require(app.Name(RuntimeSession.Right, 1, 0) == "ribbon", "named trail");
        TrailSection[] sections = new TrailSection[1];
        var pose = new TrailFrame { Time = 1f, TipZ = 1f };
        Require(app.Geometry(sample.Hand, 0, pose, null, ref sections) == 0, "empty first pose");
        pose.Time = 1.05f;
        pose.BottomX = pose.TipX = 0.15f;
        Require(app.Geometry(sample.Hand, 0, pose, null, ref sections) >= 2 && app.PoseCount(sample.Hand, 0) == 2, "trail sections");
        var colors = new TrailColorSample[2];
        app.TrailColors(0, sample, 0xFF0000FFu, new[] { 0f, 1f }, colors, colors.Length);
        Require(colors[0].Color == 0xFF0000FFu && colors[0].BloomAlpha == 1f
            && colors[1].Color == 0xFFFF0000u && colors[1].BloomAlpha == 0f, "trail colors and Bloom");
        app.ResetSong();
        Require(app.SongContext(sample).NoteCut.Count == 0 && app.PoseCount(sample.Hand, 0) == 0, "song reset");

        RuntimeSession.Check(native.Create(0, out uint handle));
        try
        {
            Require(native.SetViewport(handle, 960, 600, 1) == Status.Ok && native.Step(handle, 0, out _) == Status.Ok,
                "direct ABI");
            UiVertex marker = new UiVertex { Color = 0xAABBCCDD };
            Status status = native.UiMesh(handle, null, 0, &marker, 1, null, 0, out UiMeshInfo counts);
            Require(status == Status.BufferTooSmall && counts.BatchCount > 1 && counts.VertexCount > 1
                && marker.Color == 0xAABBCCDD, "short buffers preserve all outputs");
            using var state = JsonDocument.Parse(app.State());
            Require(state.RootElement.GetProperty("settings").GetProperty("language").GetString() == "ja", "state persistence encoding");
        }
        finally
        {
            RuntimeSession.Check(native.Destroy(handle));
        }
    }

    private static bool Near(float left, float right) => Math.Abs(left - right) < 0.00001f;
    private static byte[] Utf8(string value) => Encoding.UTF8.GetBytes(value);

    private static void Require(bool condition, string label)
    {
        if (!condition) throw new InvalidOperationException($"Interop check failed: {label}.");
    }
}
