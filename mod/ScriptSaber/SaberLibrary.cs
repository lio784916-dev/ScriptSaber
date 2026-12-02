using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Security;
using System.Security.Cryptography;
using System.Xml;
using System.Text;
using ScriptSaber.Interop;

namespace ScriptSaber
{
    internal sealed class SaberOptions
    {
        internal SaberOptions(string fileName, byte[] source, IReadOnlyList<SaberParameter> parameters,
            double[] values, SaberDefinitionBuffer definition, string contentId)
        {
            FileName = fileName;
            Source = source;
            Parameters = parameters;
            Values = values;
            Definition = definition;
            ContentId = contentId;
        }

        internal string FileName { get; }
        internal byte[] Source { get; }
        internal IReadOnlyList<SaberParameter> Parameters { get; }
        internal double[] Values { get; }
        internal SaberDefinitionBuffer Definition { get; }
        internal string ContentId { get; }
    }

    internal sealed class SaberSourceException : Exception
    {
        internal SaberSourceException(SourceDiagnostic diagnostic) : base(diagnostic.Message) { Diagnostic = diagnostic; }
        internal SourceDiagnostic Diagnostic { get; }
    }

    internal sealed class SaberLibrary
    {
        private const int MaximumSourceBytes = 65_536;
        private const string DefaultFile = "active.scriptsaber";
        private readonly string directory;
        private readonly string settingsPath;
        private readonly Action<string>? log;
        private Settings settings;

        [DataContract]
        private sealed class Settings
        {
            [DataMember(Name = "selected")] public string Selected = DefaultFile;
            [DataMember(Name = "overrides")] public List<OverrideEntry> Overrides = new List<OverrideEntry>();
        }

        [DataContract]
        private sealed class OverrideEntry
        {
            [DataMember(Name = "contentId")] public string ContentId = "";
            [DataMember(Name = "values")] public double[] Values = Array.Empty<double>();
        }

        internal SaberLibrary(string directory, Action<string>? log = null)
        {
            this.directory = directory ?? throw new ArgumentNullException(nameof(directory));
            settingsPath = Path.Combine(directory, "settings.json");
            this.log = log;
            settings = LoadSettings();
        }

        internal string SelectedFile => settings.Selected;

        internal IReadOnlyList<string> ListFiles()
        {
            if (!Directory.Exists(directory)) return Array.Empty<string>();
            return Directory.GetFiles(directory).Select(Path.GetFileName)
                .Where(name => name != null && IsSafeFileName(name))
                .OrderBy(name => name, StringComparer.OrdinalIgnoreCase)
                .ThenBy(name => name, StringComparer.Ordinal).ToArray()!;
        }

        internal SaberOptions Read(string file) => Read(file, null);

        internal SaberOptions Read(string file, Action<byte[]>? sourceRead)
        {
            if (!IsSafeFileName(file)) throw new ArgumentException("Invalid saber file name.", nameof(file));
            byte[] source;
            using (var reader = new BinaryReader(File.OpenRead(Path.Combine(directory, file))))
            {
                long length = reader.BaseStream.Length;
                if (length > MaximumSourceBytes) throw new InvalidDataException($"The saber file exceeds the {MaximumSourceBytes}-byte limit.");
                source = reader.ReadBytes((int)length);
                if (source.Length != length) throw new EndOfStreamException("The saber file changed while it was being read.");
            }
            sourceRead?.Invoke(source);
            var definition = new SaberDefinitionBuffer();
            if (definition.Open(source) is SourceDiagnostic diagnostic) throw new SaberSourceException(diagnostic);
            IReadOnlyList<SaberParameter> parameters = definition.ReadParameters();
            string contentId = GetContentId(source);
            double[] values = parameters.Select(parameter => parameter.Default).ToArray();
            OverrideEntry? saved = settings.Overrides.FirstOrDefault(entry => entry.ContentId == contentId);
            if (saved != null)
            {
                if (saved.Values.Length != values.Length)
                    log?.Invoke($"Saved parameter values for {file} have the wrong count; using defaults.");
                else if (definition.Open(source, saved.Values) is SourceDiagnostic invalid)
                    log?.Invoke($"Saved parameter values for {file} are invalid; using defaults. {invalid.Message}");
                else
                    values = (double[])saved.Values.Clone();
            }
            return new SaberOptions(file, source, parameters, values, definition, contentId);
        }

        internal void Save(SaberOptions options, double[] values)
        {
            if (options == null) throw new ArgumentNullException(nameof(options));
            if (values == null) throw new ArgumentNullException(nameof(values));
            SaberOptions current = Read(options.FileName);
            if (!current.Source.SequenceEqual(options.Source)) throw new InvalidOperationException("The saber file changed while editing.");
            if (values.Length != current.Parameters.Count) throw new ArgumentException("Incorrect parameter count.", nameof(values));
            var definition = new SaberDefinitionBuffer();
            if (definition.Open(current.Source, values) is SourceDiagnostic diagnostic) throw new SaberSourceException(diagnostic);
            var next = CopySettings();
            next.Selected = options.FileName;
            next.Overrides.RemoveAll(entry => entry.ContentId == current.ContentId);
            if (!values.SequenceEqual(current.Parameters.Select(parameter => parameter.Default)))
                next.Overrides.Add(new OverrideEntry { ContentId = current.ContentId, Values = (double[])values.Clone() });
            Persist(next);
        }

        internal void SelectStock()
        {
            var next = CopySettings();
            next.Selected = "";
            Persist(next);
        }

        private Settings CopySettings() => new Settings { Selected = settings.Selected,
            Overrides = new List<OverrideEntry>(settings.Overrides) };

        private Settings LoadSettings()
        {
            try
            {
                using var stream = File.OpenRead(settingsPath);
                var result = (Settings?)new DataContractJsonSerializer(typeof(Settings)).ReadObject(stream);
                if (result == null || result.Selected == null || (result.Selected.Length != 0 && !IsSafeFileName(result.Selected))
                    || result.Overrides == null || result.Overrides.Any(entry => entry == null || entry.ContentId == null || entry.Values == null))
                    throw new InvalidDataException("Invalid ScriptSaber settings.");
                return result;
            }
            catch (Exception error) when (error is FileNotFoundException || error is DirectoryNotFoundException)
            {
                return new Settings();
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException
                || error is SecurityException || error is SerializationException || error is XmlException
                || error is FormatException || error is ArgumentException)
            {
                log?.Invoke($"Could not read ScriptSaber settings; using defaults. {error.Message}");
                return new Settings();
            }
        }

        private void Persist(Settings next)
        {
            Directory.CreateDirectory(directory);
            string temporary = Path.Combine(directory, ".settings-" + Guid.NewGuid().ToString("N") + ".tmp");
            try
            {
                using (var stream = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                {
                    new DataContractJsonSerializer(typeof(Settings)).WriteObject(stream, next);
                    stream.Flush(true);
                }
                if (File.Exists(settingsPath)) File.Replace(temporary, settingsPath, null);
                else File.Move(temporary, settingsPath);
                settings = next;
            }
            finally { if (File.Exists(temporary)) File.Delete(temporary); }
        }

        private static bool IsSafeFileName(string file) => !string.IsNullOrEmpty(file)
            && file != "." && file != ".." && file.IndexOfAny(Path.GetInvalidFileNameChars()) < 0
            && file.IndexOf('/') < 0 && file.IndexOf('\\') < 0 && file.IndexOf(':') < 0
            && file.EndsWith(".scriptsaber", StringComparison.OrdinalIgnoreCase);

        private static string GetContentId(byte[] source)
        {
            string text = new UTF8Encoding(false, true).GetString(source);
            if (text.Length > 0 && text[0] == '\uFEFF') text = text.Substring(1);
            text = text.Replace("\r\n", "\n").Replace('\r', '\n').TrimEnd('\n') + "\n";
            using var sha = SHA256.Create();
            return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(text))).Replace("-", "").ToLowerInvariant();
        }
    }
}
