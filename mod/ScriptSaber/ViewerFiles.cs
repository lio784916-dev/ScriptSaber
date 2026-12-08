using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using Newtonsoft.Json;
using ScriptSaber.Interop;
using UnityEngine;

namespace ScriptSaber
{
    internal sealed class ViewerFiles
    {
        private const string StateName = "runtime-state.json";
        private const int MaxStateBytes = 2 * 1024 * 1024;
        private const int MaxSourceBytes = 65536;
        private readonly string directory;
        private readonly Action<string> warn;
        private readonly Dictionary<string, string> paths = new Dictionary<string, string>(StringComparer.Ordinal);

        internal ViewerFiles(string directory, Action<string> warn)
        {
            this.directory = directory;
            this.warn = warn;
        }

        internal void Refresh(RuntimeSession runtime, bool describeCatalog, Action<byte[]>? onRead = null)
        {
            SyncCatalog(runtime);
            string state = Path.Combine(directory, StateName);
            byte[] defaults = Encoding.UTF8.GetBytes("{\"version\":1}");
            try
            {
                runtime.LoadState(File.Exists(state) ? Read(state, MaxStateBytes) : defaults);
            }
            catch (Exception error) when (IsIoError(error) || error is InvalidOperationException)
            {
                warn($"Could not load ScriptSaber settings. {error.Message}");
                runtime.LoadState(defaults);
            }

            Drain(runtime, onRead);
            if (describeCatalog) DescribeCatalog(runtime);
        }

        private void SyncCatalog(RuntimeSession runtime)
        {
            Directory.CreateDirectory(directory);
            paths.Clear();
            foreach (string path in Directory.GetFiles(directory).OrderBy(Path.GetFileName, StringComparer.OrdinalIgnoreCase))
            {
                if (paths.Count == 4096) break;
                if (Path.GetExtension(path).Equals(".scriptsaber", StringComparison.OrdinalIgnoreCase)
                    && (File.GetAttributes(path) & FileAttributes.ReparsePoint) == 0)
                    paths.Add(Path.GetFileName(path), path);
            }
            runtime.SyncCatalog(JsonBytes(paths.Keys.Select(id => new { id, name = id })));
        }

        private void DescribeCatalog(RuntimeSession runtime)
        {
            foreach (var entry in paths)
            {
                try
                {
                    Status status = runtime.Register(entry.Key, Read(entry.Value, MaxSourceBytes));
                    if (status != Status.InvalidSource)
                        RuntimeSession.Check(status);
                }
                catch (Exception error) when (IsIoError(error))
                {
                    warn($"Could not read {entry.Key}. {error.Message}");
                }
            }
        }

        internal bool Drain(RuntimeSession runtime, Action<byte[]>? onRead = null)
        {
            bool completed = false;
            while (runtime.TryAction(out ActionInfo action, out byte[] payload))
            {
                byte[]? response = null;
                uint result = 0;
                try
                {
                    switch (action.Kind)
                    {
                        case ActionKind.ChooseFolder:
                            SyncCatalog(runtime);
                            DescribeCatalog(runtime);
                            break;
                        case ActionKind.ReadSource:
                            string id = Encoding.UTF8.GetString(payload);
                            if (!paths.TryGetValue(id, out string path))
                                throw new FileNotFoundException("The selected work is missing from UserData/ScriptSaber.");
                            response = Read(path, MaxSourceBytes);
                            break;
                        case ActionKind.SaveState:
                            Save(Path.Combine(directory, StateName), payload);
                            break;
                        case ActionKind.ReadClipboard:
                            response = Encoding.UTF8.GetBytes(GUIUtility.systemCopyBuffer ?? "");
                            break;
                        case ActionKind.WriteClipboard:
                            GUIUtility.systemCopyBuffer = Encoding.UTF8.GetString(payload);
                            break;
                        case ActionKind.SaveSource:
                            var work = JsonConvert.DeserializeObject<SourceSave>(Encoding.UTF8.GetString(payload));
                            if (work?.Id == null || work.Source == null || work.Id != Path.GetFileName(work.Id)
                                || work.Id.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0
                                || !".scriptsaber".Equals(Path.GetExtension(work.Id), StringComparison.OrdinalIgnoreCase))
                                throw new IOException("The work needs a .scriptsaber file name in UserData/ScriptSaber.");
                            string destination = Path.Combine(directory, work.Id);
                            Save(destination, Encoding.UTF8.GetBytes(work.Source));
                            paths[work.Id] = destination;
                            break;
                        default:
                            result = 1;
                            break;
                    }
                }
                catch (Exception error) when (IsIoError(error) || error is JsonException)
                {
                    warn(error.Message);
                    response = Encoding.UTF8.GetBytes(error.Message);
                    result = 2;
                }

                Status status = runtime.Complete(action, result, response);
                if (status == Status.InvalidSource && action.Kind == ActionKind.ReadSource)
                    warn("The selected ScriptSaber source is invalid.");
                else
                    RuntimeSession.Check(status);

                if (status == Status.Ok && action.Kind == ActionKind.ReadSource && result == 0
                    && response != null && onRead != null)
                {
                    try
                    {
                        onRead(response);
                    }
                    catch (Exception error)
                    {
                        warn($"ScriptSaber source read observer failed. {error.Message}");
                    }
                }
                completed = true;
            }
            return completed;
        }

        private static byte[] JsonBytes(object value) => Encoding.UTF8.GetBytes(JsonConvert.SerializeObject(value));

        private static byte[] Read(string path, int maximum)
        {
            using FileStream stream = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete);
            if (stream.Length > maximum)
                throw new InvalidDataException($"The file exceeds {maximum} bytes.");
            using var reader = new BinaryReader(stream);
            return reader.ReadBytes((int)stream.Length);
        }

        private static void Save(string path, byte[] payload)
        {
            string temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                File.WriteAllBytes(temporary, payload);
                if (File.Exists(path))
                {
                    if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
                        throw new IOException("The save destination must be a regular file.");
                    File.Replace(temporary, path, null);
                }
                else
                    File.Move(temporary, path);
            }
            finally
            {
                File.Delete(temporary);
            }
        }

        private static bool IsIoError(Exception error) => error is IOException || error is UnauthorizedAccessException
            || error is System.Security.SecurityException || error is ArgumentException;

        private sealed class SourceSave
        {
            [JsonProperty("id")] public string? Id { get; set; }
            [JsonProperty("source")] public string? Source { get; set; }
        }
    }
}
