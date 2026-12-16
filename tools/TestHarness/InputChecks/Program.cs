using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using Newtonsoft.Json.Linq;
using ScriptSaber.Host;
using ScriptSaber.Interop;
using ScriptSaber.Viewer;

// Only the clipboard endpoint is replaced. Never read or alter the user's clipboard in this test.
namespace UnityEngine
{
    internal static class GUIUtility
    {
        internal static string systemCopyBuffer = "";
    }
}

namespace ScriptSaber.Interop
{
    internal sealed unsafe partial class RuntimeSession
    {
        internal void Select(string id)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(id);
            fixed (byte* data = bytes)
                Check(native.SelectSource(handle, data, (uint)bytes.Length));
        }
    }
}

internal static class Program
{
    private const string Source = "blade { let body = box(1mm,2mm,3mm) } grip {} trail {}";
    private const int SourceLimit = (int)AbiConstants.MAX_SOURCE_BYTES;
    private const int IoLimit = (int)AbiConstants.MAX_IO_BYTES;

    private static int Main()
    {
        try
        {
            Run();
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }

    private static void CheckExhibit()
    {
        var clip = new PreviewScene { Left = 10, Right = 410, Top = 80, Bottom = 380 };
        var frame = ExhibitFit.Frame(clip, -42, 24, 0.1f, 0.1f);
        Require(frame == (-21f, 1f, 40f, 30f), "off-center Solo frame");
        clip.Right = 830;
        clip.Top = 120;
        var source = ExhibitFit.Frame(clip, -42, 24, 0.1f, 0.1f);
        Require(source == (0f, -1f, 82f, 26f), "source strip changes center and height");
        foreach (float zoom in new[] { 0.5f, 1f, 4f })
        {
            float wide = ExhibitFit.Scale(0.4f, 0.3f, 1f, 0.1f, zoom);
            float tall = ExhibitFit.Scale(0.4f, 0.3f, 0.1f, 1f, zoom);
            Require(Math.Abs(wide - 0.168f * zoom) < 1e-6f && Math.Abs(tall - 0.126f * zoom) < 1e-6f,
                "uniform fit uses the limiting axis before zoom");
        }
        Require(ExhibitFit.Inset(0f, 0.6f, 1f) == 0f
            && Math.Abs(ExhibitFit.Inset(1f, 0.6f, 1f) - 0.2f) < 1e-6f
            && Math.Abs(ExhibitFit.Inset(1f, 2f, 0.5f) - (1 - Math.Cos(0.5))) < 1e-6,
            "curved panel clearance stops at the panel edge");
    }

    private static void Run()
    {
        CheckExhibit();
        using var native = NativeMethods.Load(Path.Combine(AppContext.BaseDirectory, "scriptsaber.dll"));
        foreach (var host in new[] { HostKind.Vr, HostKind.VrSolo })
            foreach (bool viewer in new[] { true, false })
                foreach (bool selected in new[] { false, true })
                    CheckSources(native, host, viewer, selected);
        foreach (int size in new[] { IoLimit, IoLimit + 1 })
            CheckSettings(native, size);
        foreach (string mode in new[] { "new", "replace", "move-new", "write-temp" })
            CheckSettingsSave(native, mode);
        foreach (int size in new[] { 35, IoLimit, IoLimit + 1 })
            CheckPaste(native, size);
        Console.WriteLine("Input isolation passed.");
    }

    private static void Require(bool condition, string message)
    {
        if (!condition) throw new InvalidDataException(message);
    }

    private static string NewDirectory() =>
        Directory.CreateDirectory(Path.Combine(AppContext.BaseDirectory, "cases", Guid.NewGuid().ToString("N"))).FullName;

    private static byte[] Bytes(string text, int length = 0) => Encoding.UTF8.GetBytes(text.PadRight(length));

    private static JObject State(RuntimeSession runtime) => JObject.Parse(Encoding.UTF8.GetString(runtime.State()));

    private static void CheckSources(NativeMethods native, HostKind host, bool viewer, bool selected)
    {
        Console.WriteLine($"{host} viewer={viewer} initiallyOversized={selected}");
        string dir = NewDirectory();
        const string over = "a-over.scriptsaber", limit = "b-limit.scriptsaber", good = "c-good.scriptsaber";
        File.WriteAllBytes(Path.Combine(dir, over), Bytes(Source, SourceLimit + 1));
        File.WriteAllBytes(Path.Combine(dir, limit), Bytes(Source, SourceLimit));
        File.WriteAllBytes(Path.Combine(dir, good), Bytes(Source));
        if (selected)
            File.WriteAllBytes(Path.Combine(dir, "runtime-state.json"), Bytes("{\"version\":1,\"selected\":\"" + over + "\"}"));

        using var runtime = new RuntimeSession(native, host);
        var warnings = new List<string>();
        var reads = new List<byte[]>();
        var files = new SourceFiles(dir, warnings.Add);
        var registered = viewer ? new HashSet<string>() : null;
        if (registered != null) files.RefreshViewer(runtime, registered);
        else files.RefreshGameplay(runtime);
        Require(warnings.Count == (viewer ? 1 : 0) && warnings.All(w => w.Contains(over)), "catalog warning");
        void Drain()
        {
            files.Drain(runtime, ViewerIo.Respond, registered, reads.Add);
            Require(!runtime.TryAction(out _, out _), "unfinished input");
            runtime.Step(0);
        }
        Drain();
        Require(warnings.Count == (viewer ? 1 : 0) + (selected ? 1 : 0) && reads.Count == 0, "initial selection");
        var catalog = JArray.Parse(Encoding.UTF8.GetString(runtime.Catalog()));
        foreach (string id in new[] { over, limit, good })
            Require(catalog.Any(item => (string?)item["id"] == id), $"catalog missing {id}");

        foreach (string id in new[] { limit, over, good, over, limit })
        {
            warnings.Clear();
            reads.Clear();
            runtime.Select(id);
            // State persistence is independent of whether the following source read succeeds.
            Require(runtime.TryAction(out var save, out _) && save.Kind == ActionKind.SaveState, "selection not saved");
            RuntimeSession.Check(runtime.Complete(save, AbiConstants.IO_SUCCESS));
            Drain();
            var state = State(runtime);
            Require((string?)state["settings"]?["selected"] == id, "wrong selected work");
            if (id == over)
                Require(reads.Count == 0 && warnings.Count == 1 && ((string?)state["status"])?.Contains(
                    SourceLimit.ToString()) == true, "oversized work escaped the read boundary");
            else
                Require(warnings.Count == 0 && reads.Count == 1 && reads[0].SequenceEqual(
                    Bytes(Source, id == limit ? SourceLimit : 0)), "valid source did not recover");
        }
    }

    private static void CheckSettings(NativeMethods native, int size)
    {
        Console.WriteLine($"Settings {size}, adjusted sources {SourceLimit}/{SourceLimit + 1}");
        string dir = NewDirectory();
        string adjusted = Directory.CreateDirectory(Path.Combine(dir, "adjusted")).FullName;
        string valid = new string('a', 64), invalid = new string('b', 64);
        foreach (string id in new[] { valid, invalid })
        {
            string text = "meta {\"adjustedFrom\":\"" + id + "\"}\n" + Source;
            File.WriteAllBytes(Path.Combine(adjusted, id + ".scriptsaber"), Bytes(text, id == valid ? SourceLimit : SourceLimit + 1));
        }
        string settings = Path.Combine(dir, "runtime-state.json");
        var original = Bytes("{\"version\":1,\"enabled\":false}", size);
        File.WriteAllBytes(settings, original);
        File.WriteAllBytes(Path.Combine(dir, "valid.scriptsaber"), Bytes(Source));
        var warnings = new List<string>();
        var files = new SourceFiles(dir, warnings.Add);
        var registered = new HashSet<string>();
        using var runtime = new RuntimeSession(native, HostKind.Vr);
        files.RefreshViewer(runtime, registered);
        Require(registered.SetEquals(new[] { valid }), "unexpected adjusted sources");
        Require(warnings.Count == (size > IoLimit ? 2 : 1) && warnings[0].Contains(invalid), "warning target");
        Require((bool?)State(runtime)["settings"]?["enabled"] == (size > IoLimit), "settings fallback");
        Require(File.ReadAllBytes(settings).SequenceEqual(original), "settings overwritten during load");
        runtime.Select("valid.scriptsaber");
        int reads = 0;
        files.Drain(runtime, ViewerIo.Respond, registered, bytes => reads++);
        Require(reads == 1 && !runtime.TryAction(out _, out _), "normal read after settings load");
    }

    private static void CheckSettingsSave(NativeMethods native, string mode)
    {
        Console.WriteLine($"Settings save {mode}");
        string dir = NewDirectory();
        if (mode == "write-temp") dir = Path.Combine(dir, "missing");
        string path = Path.Combine(dir, "runtime-state.json");
        byte[] original = Bytes("{\"version\":1,\"enabled\":false}");
        if (mode == "replace") File.WriteAllBytes(path, original);
        if (mode == "move-new") Directory.CreateDirectory(path);

        using var runtime = new RuntimeSession(native, HostKind.Vr);
        string? selected = (string?)State(runtime)["settings"]?["selected"];
        string id = JArray.Parse(Encoding.UTF8.GetString(runtime.Catalog()))
            .Select(item => (string)item["id"]!).First(key => key.StartsWith("builtin/", StringComparison.Ordinal)
                && key != selected);
        runtime.Select(id);
        var warnings = new List<string>();
        using (mode == "replace" ? File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read) : null)
            new SourceFiles(dir, warnings.Add).Drain(runtime, ViewerIo.Respond);
        Require(!runtime.TryAction(out _, out _), "unexpected settings retry");
        Require(!Directory.Exists(dir) || !Directory.EnumerateFiles(dir, "*.tmp").Any(), "settings temp left behind");
        if (mode == "new")
        {
            Require(warnings.Count == 0 && (string?)JObject.Parse(File.ReadAllText(path))["selected"] == id,
                "new settings");
            return;
        }
        string warning = warnings.Single();
        string? status = (string?)State(runtime)["status"];
        Require(warning.StartsWith($"ScriptSaber settings save failed: {mode} HRESULT=0x", StringComparison.Ordinal)
            && !warning.Contains(id) && !warning.Contains("enabled") && !string.IsNullOrEmpty(status)
            && warning.TrimEnd().EndsWith(". " + status, StringComparison.Ordinal), "settings warning or app notification");
        if (mode == "replace")
            Require(warning.Contains("HRESULT=0x80070020") && File.ReadAllBytes(path).SequenceEqual(original),
                "locked settings replaced or wrong error");
    }

    private static void CheckPaste(NativeMethods native, int size)
    {
        Console.WriteLine($"UTF-8 paste {size}");
        var files = new SourceFiles(NewDirectory(), message => throw new InvalidDataException(message));
        using var runtime = new RuntimeSession(native, HostKind.Vr);
        runtime.SetViewport(Pane.Main, 960, 600);
        runtime.SetViewport(Pane.Left, 512, 600);
        runtime.SetViewport(Pane.Right, 680, 600);
        runtime.Step(0);
        void Key(uint code) => runtime.Push(new InputEvent { Kind = InputKind.Key, Pane = Pane.Right, Code = code });
        string? Text() => (string?)State(runtime)["source"]?["source"];
        foreach (var kind in new[] { InputKind.Press, InputKind.Release })
            runtime.Push(new InputEvent { Kind = kind, Pane = Pane.Right, X = 0.86f, Y = 0.06f });
        runtime.Step(0);
        string? original = Text();
        Key(AbiConstants.KEY_SELECT_ALL);
        runtime.Push(new InputEvent { Kind = InputKind.Text, Pane = Pane.Right }, Source);
        runtime.Step(0);
        Require(Text() == Source, "draft");
        Key(AbiConstants.KEY_SELECT_ALL);
        runtime.Step(0);

        void Paste(string input)
        {
            UnityEngine.GUIUtility.systemCopyBuffer = input;
            Key(AbiConstants.KEY_PASTE);
            runtime.Step(0);
            int reads = 0;
            files.Drain(runtime, (kind, payload) =>
            {
                var result = ViewerIo.Respond(kind, payload);
                uint expected = Encoding.UTF8.GetByteCount(input) > IoLimit ? AbiConstants.IO_FAILED : AbiConstants.IO_SUCCESS;
                Require(kind == ActionKind.ReadClipboard && result.Result == expected && result.Response?.Length <= IoLimit,
                    "clipboard response");
                reads++;
                return result;
            });
            runtime.Step(0);
            Require(reads == 1 && !runtime.TryAction(out _, out _), "clipboard completion");
        }

        const string prefix = "日本語🟦";
        string clipboard = prefix + new string('x', size - Encoding.UTF8.GetByteCount(prefix));
        Paste(clipboard);
        if (size > SourceLimit)
        {
            Require(Text() == Source && (bool?)State(runtime)["source"]?["dirty"] == true, "draft lost");
            Paste("ok");
            Require(Text() == "ok", "selection or next paste lost");
        }
        else Require(Text() == clipboard, "ordinary paste");
        Key(AbiConstants.KEY_UNDO);
        runtime.Step(0);
        Require(Text() == Source, "undo paste");
        Key(AbiConstants.KEY_UNDO);
        runtime.Step(0);
        Require(Text() == original, "undo edit");
    }
}
