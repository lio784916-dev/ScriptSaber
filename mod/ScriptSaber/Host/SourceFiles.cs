using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using Newtonsoft.Json;
using ScriptSaber.Interop;

namespace ScriptSaber.Host
{
    internal sealed class SourceFiles
    {
        private const string StateName = "runtime-state.json";
        private const string SourceExtension = ".scriptsaber";
        private const int MaxStateBytes = (int)AbiConstants.MAX_IO_BYTES;
        private const int MaxSourceBytes = (int)AbiConstants.MAX_SOURCE_BYTES;
        private readonly string directory;
        private readonly string adjustedDirectory;
        private readonly Action<string> warn;
        private readonly Dictionary<string, string> paths = new Dictionary<string, string>(StringComparer.Ordinal);

        internal SourceFiles(string directory, Action<string> warn)
        {
            this.directory = directory;
            adjustedDirectory = Path.Combine(directory, "adjusted");
            this.warn = warn;
        }

        internal void RefreshGameplay(RuntimeSession runtime)
        {
            SyncCatalog(runtime);
            SyncAdjusted(runtime, null);
            LoadState(runtime);
        }

        internal void RefreshViewer(RuntimeSession runtime, HashSet<string> registeredAdjusted)
        {
            SyncViewerCatalog(runtime, registeredAdjusted);
            LoadState(runtime);
        }

        private bool SyncViewerCatalog(RuntimeSession runtime, HashSet<string>? registeredAdjusted)
        {
            SyncCatalog(runtime);
            bool needsNewSession = SyncAdjusted(runtime, registeredAdjusted);
            DescribeCatalog(runtime);
            return needsNewSession;
        }

        private void LoadState(RuntimeSession runtime)
        {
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
        }

        private void SyncCatalog(RuntimeSession runtime)
        {
            EnsureRegularDirectory(directory);
            paths.Clear();
            foreach (string path in Directory.GetFiles(directory).OrderBy(Path.GetFileName, StringComparer.OrdinalIgnoreCase))
            {
                if (paths.Count == AbiConstants.MAX_CATALOG_ENTRIES) break;
                if (Path.GetExtension(path).Equals(SourceExtension, StringComparison.OrdinalIgnoreCase)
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
                        RuntimeSession.Check(status, nameof(runtime.Register));
                }
                catch (Exception error) when (IsIoError(error))
                {
                    warn($"Could not read {entry.Key}. {error.Message}");
                }
            }
        }

        private bool SyncAdjusted(RuntimeSession runtime, HashSet<string>? registered)
        {
            EnsureRegularDirectory(adjustedDirectory);
            var loaded = new HashSet<string>(StringComparer.Ordinal);
            foreach (string path in Directory.EnumerateFiles(adjustedDirectory))
            {
                if (!Path.GetExtension(path).Equals(SourceExtension, StringComparison.OrdinalIgnoreCase))
                    continue;
                string id = Path.GetFileNameWithoutExtension(path);
                if (!ValidParentId(id))
                    continue;
                try
                {
                    Status status = runtime.RegisterAdjustedSource(id, Read(path, MaxSourceBytes));
                    if (status == Status.InvalidSource)
                        warn($"Invalid adjusted ScriptSaber source {id}.");
                    else
                    {
                        RuntimeSession.Check(status, nameof(runtime.RegisterAdjustedSource));
                        loaded.Add(id);
                    }
                }
                catch (Exception error) when (IsIoError(error))
                {
                    warn($"Could not read adjusted ScriptSaber source {id}. {error.Message}");
                }
            }

            if (registered == null) return false;
            // The ABI can add or replace a derivative, but removing an entry needs a fresh session.
            bool needsNewSession = !registered.IsSubsetOf(loaded);
            registered.UnionWith(loaded);
            return needsNewSession;
        }

        internal bool Drain(RuntimeSession runtime, Func<ActionKind, byte[], (uint Result, byte[]? Response)> respond,
            HashSet<string>? registeredAdjusted = null, Action<byte[]>? onRead = null)
        {
            bool needsNewSession = false;
            while (runtime.TryAction(out ActionInfo action, out byte[] payload))
            {
                byte[]? response = null;
                string? settingsFailure = null;
                uint result = AbiConstants.IO_SUCCESS;
                try
                {
                    switch (action.Kind)
                    {
                        case ActionKind.ChooseFolder:
                            needsNewSession |= SyncViewerCatalog(runtime, registeredAdjusted);
                            break;
                        case ActionKind.ReadSource:
                            string id = Encoding.UTF8.GetString(payload);
                            if (!paths.TryGetValue(id, out string path))
                                throw new FileNotFoundException("The selected work is missing from UserData/ScriptSaber.");
                            response = Read(path, MaxSourceBytes);
                            break;
                        case ActionKind.SaveState:
                            Save(Path.Combine(directory, StateName), payload, out settingsFailure);
                            break;
                        case ActionKind.SaveSource:
                            var work = JsonConvert.DeserializeObject<SourceSave>(Encoding.UTF8.GetString(payload));
                            if (work?.Id == null || work.Source == null || work.Id != Path.GetFileName(work.Id)
                                || work.Id.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0
                                || !SourceExtension.Equals(Path.GetExtension(work.Id), StringComparison.OrdinalIgnoreCase))
                                throw new IOException("The work needs a .scriptsaber file name in UserData/ScriptSaber.");
                            string destination = Path.Combine(directory, work.Id);
                            Save(destination, Encoding.UTF8.GetBytes(work.Source), out _);
                            paths[work.Id] = destination;
                            break;
                        case ActionKind.SaveAdjusted:
                            SaveAdjusted(payload, registeredAdjusted);
                            break;
                        case ActionKind.ReadClipboard:
                        case ActionKind.WriteClipboard:
                        case ActionKind.CapturePreview:
                            (result, response) = respond(action.Kind, payload);
                            break;
                        default:
                            result = AbiConstants.IO_CANCELED;
                            break;
                    }
                }
                catch (Exception error) when (IsIoError(error) || error is JsonException)
                {
                    if (action.Kind == ActionKind.SaveState)
                    {
                        settingsFailure ??= $"prepare HRESULT=0x{error.HResult:X8}";
                        warn($"ScriptSaber settings save failed: {settingsFailure}. {error.Message}");
                    }
                    else
                        warn(error.Message);
                    response = Encoding.UTF8.GetBytes(error.Message);
                    result = AbiConstants.IO_FAILED;
                }

                Status status = runtime.Complete(action, result, response);
                if (status == Status.InvalidSource && action.Kind == ActionKind.ReadSource)
                    warn("The selected ScriptSaber source is invalid.");
                else
                    RuntimeSession.Check(status, nameof(runtime.Complete));

                if (status == Status.Ok && action.Kind == ActionKind.ReadSource && result == AbiConstants.IO_SUCCESS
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
            }
            return needsNewSession;
        }

        private void SaveAdjusted(byte[] payload, HashSet<string>? registered)
        {
            var work = JsonConvert.DeserializeObject<AdjustedSave>(Encoding.UTF8.GetString(payload));
            if (work?.ParentContentId == null || !ValidParentId(work.ParentContentId) || work.Source == null)
                throw new IOException("An adjusted work needs a 64-digit lowercase hexadecimal parent Content ID and a source.");

            string id = work.ParentContentId;
            string path = Path.Combine(adjustedDirectory, id + SourceExtension);
            EnsureRegularDirectory(directory);
            EnsureRegularDirectory(adjustedDirectory);
            if (work.Source.Length == 0)
            {
                registered?.Remove(id);
                if (File.Exists(path)) EnsureRegularFile(path);
                File.Delete(path);
                return;
            }

            registered?.Add(id);
            byte[] source = Encoding.UTF8.GetBytes(work.Source);
            if (source.Length > MaxSourceBytes)
                throw new InvalidDataException($"The file exceeds {MaxSourceBytes} bytes.");
            Save(path, source, out _);
        }

        private static bool ValidParentId(string id) =>
            id.Length == 64 && id.All(c => (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'));

        private static void EnsureRegularDirectory(string path)
        {
            Directory.CreateDirectory(path);
            if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
                throw new IOException("The ScriptSaber directory must not be a symbolic link or junction.");
        }

        private static void EnsureRegularFile(string path)
        {
            if ((File.GetAttributes(path) & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0)
                throw new IOException("The ScriptSaber path must refer to a regular file.");
        }

        private static byte[] JsonBytes(object value) => Encoding.UTF8.GetBytes(JsonConvert.SerializeObject(value));

        private static byte[] Read(string path, int maximum)
        {
            EnsureRegularFile(path);
            using FileStream stream = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete);
            long length = stream.Length;
            if (length > maximum)
                throw new IOException($"The file exceeds {maximum} bytes.");
            using var reader = new BinaryReader(stream);
            return reader.ReadBytes((int)length);
        }

        private static void Save(string path, byte[] payload, out string? failure)
        {
            failure = null;
            string temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            string operation = "write-temp";
            try
            {
                File.WriteAllBytes(temporary, payload);
                if (File.Exists(path))
                {
                    operation = "check-destination";
                    EnsureRegularFile(path);
                    operation = "replace";
                    File.Replace(temporary, path, null);
                }
                else
                {
                    operation = "move-new";
                    File.Move(temporary, path);
                }
            }
            catch (Exception error) when (IsIoError(error))
            {
                failure = $"{operation} HRESULT=0x{error.HResult:X8}";
                throw;
            }
            finally
            {
                try
                {
                    File.Delete(temporary);
                }
                catch (Exception error) when (IsIoError(error))
                {
                    failure = (failure == null ? "" : failure + ", ") + $"cleanup HRESULT=0x{error.HResult:X8}";
                    throw;
                }
            }
        }

        private static bool IsIoError(Exception error) => error is IOException || error is UnauthorizedAccessException
            || error is System.Security.SecurityException || error is ArgumentException;

        private sealed class SourceSave
        {
            [JsonProperty("id")] public string? Id { get; set; }
            [JsonProperty("source")] public string? Source { get; set; }
        }

        private sealed class AdjustedSave
        {
            [JsonProperty("parentContentId")] public string? ParentContentId { get; set; }
            [JsonProperty("source")] public string? Source { get; set; }
        }
    }
}
