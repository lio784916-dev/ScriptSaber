using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using BeatSaberMarkupLanguage.Attributes;
using BeatSaberMarkupLanguage.GameplaySetup;
using BeatSaberMarkupLanguage.Util;
using ScriptSaber.Interop;
using UnityEngine;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber
{
    internal sealed class SaberSettingsMenu : INotifyPropertyChanged, IDisposable
    {
        private const string TabName = "ScriptSaber";
        private readonly SaberLibrary library;
        private readonly Logger logger;
        private readonly SaberShaders shaders;
        [UIObject("saber-menu-content")]
        private GameObject? tabContent = null;
        private MenuSaberPreview? preview;
        private readonly List<string> files = new List<string>();
        private SaberOptions? options;
        private double[] values = Array.Empty<double>();
        private int fileIndex;
        private int parameterIndex;
        private GameplaySetup? registeredSetup;
        private string status = "";

        internal SaberSettingsMenu(SaberLibrary library, SaberShaders shaders, Logger logger)
        {
            this.library = library;
            this.shaders = shaders;
            this.logger = logger;
        }

        public event PropertyChangedEventHandler? PropertyChanged;
        public string FileLabel => fileIndex == 0 ? "Standard saber" : files[fileIndex - 1];
        public string ParameterLabel => options == null || options.Parameters.Count == 0
            ? "No parameters" : options.Parameters[parameterIndex].Label;
        public string ValueLabel
        {
            get
            {
                if (options == null || options.Parameters.Count == 0) return "";
                SaberParameter parameter = options.Parameters[parameterIndex];
                return FormatValue(values[parameterIndex], parameter.Dimension)
                    + "  (" + FormatValue(parameter.Min, parameter.Dimension)
                    + " to " + FormatValue(parameter.Max, parameter.Dimension) + ")";
            }
        }
        public string Status => status;

        internal void Start()
        {
            MainMenuAwaiter.MainMenuInitializing += Register;
        }

        private void Register()
        {
            try
            {
                GameplaySetup setup = GameplaySetup.Instance;
                Refresh();
                setup.AddTab(TabName, "ScriptSaber.SaberSettings.bsml", this, MenuType.Solo);
                registeredSetup = setup;
            }
            catch (Exception error)
            {
                logger.Error("ScriptSaber could not register its Solo gameplay setup tab.");
                logger.Error(error);
            }
        }

        [UIAction("#post-parse")]
        private void AttachPreview()
        {
            if (preview != null)
                preview.enabled = false;
            if (tabContent == null)
                return;
            preview = tabContent.AddComponent<MenuSaberPreview>();
            preview.Initialize(shaders, logger);
            UpdatePreview();
        }

        private void UpdatePreview()
        {
            if (preview != null)
                preview.Select(options, values);
        }

        public void Refresh()
        {
            try
            {
                IReadOnlyList<string> available = library.ListFiles();
                files.Clear();
                files.AddRange(available);
                int selected = files.FindIndex(file => string.Equals(file, library.SelectedFile, StringComparison.OrdinalIgnoreCase));
                fileIndex = selected + 1;
                ShowFile(selected < 0 && library.SelectedFile.Length != 0
                    ? "Selected file is missing. Choose a saber and apply."
                    : "Choose a saber and apply.");
            }
            catch (Exception error)
            {
                SetError(error);
                Notify();
            }
        }

        public void PreviousFile() => MoveFile(-1);
        public void NextFile() => MoveFile(1);
        private void MoveFile(int offset)
        {
            fileIndex = (fileIndex + offset + files.Count + 1) % (files.Count + 1);
            ShowFile("Press Apply to save.");
        }

        private void ShowFile(string message)
        {
            options = null;
            values = Array.Empty<double>();
            parameterIndex = 0;
            try
            {
                if (fileIndex != 0)
                {
                    options = library.Read(files[fileIndex - 1]);
                    values = (double[])options.Values.Clone();
                }
                status = message;
            }
            catch (Exception error)
            {
                SetError(error);
            }
            UpdatePreview();
            Notify();
        }

        public void PreviousParameter() => MoveParameter(-1);
        public void NextParameter() => MoveParameter(1);
        private void MoveParameter(int offset)
        {
            if (options == null || options.Parameters.Count == 0) return;
            parameterIndex = (parameterIndex + offset + options.Parameters.Count) % options.Parameters.Count;
            Notify();
        }

        public void Decrease() => ChangeValue(-1);
        public void Increase() => ChangeValue(1);
        private void ChangeValue(int direction)
        {
            if (options == null || options.Parameters.Count == 0) return;
            SaberParameter parameter = options.Parameters[parameterIndex];
            values[parameterIndex] = Math.Max(parameter.Min, Math.Min(parameter.Max,
                values[parameterIndex] + direction * parameter.Step));
            status = "Press Apply to save.";
            UpdatePreview();
            Notify();
        }

        public void Reset()
        {
            if (options == null || options.Parameters.Count == 0) return;
            values[parameterIndex] = options.Parameters[parameterIndex].Default;
            status = "Press Apply to save.";
            UpdatePreview();
            Notify();
        }

        public void Apply()
        {
            try
            {
                if (fileIndex == 0)
                    library.SelectStock();
                else if (options != null)
                    library.Save(options, values);
                else
                    return;
                status = "Saved. Applies to the next song.";
            }
            catch (Exception error) { SetError(error); }
            Notify();
        }

        private void SetError(Exception error)
        {
            status = error is SaberSourceException source
                ? $"Line {source.Diagnostic.Line}, column {source.Diagnostic.Column}: {source.Message}"
                : error.Message;
            logger.Warn("ScriptSaber settings: " + status);
        }

        private void Notify()
        {
            foreach (string name in new[] { nameof(FileLabel), nameof(ParameterLabel), nameof(ValueLabel), nameof(Status) })
                PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
        }

        private static string FormatValue(double value, SaberParameterDimension dimension)
        {
            string unit;
            switch (dimension)
            {
                case SaberParameterDimension.Length:
                    unit = " mm";
                    value *= 1000d;
                    break;
                case SaberParameterDimension.Time:
                    unit = " ms";
                    value *= 1000d;
                    break;
                case SaberParameterDimension.Angle:
                    unit = " deg";
                    break;
                case SaberParameterDimension.Speed:
                    unit = " m/s";
                    break;
                default:
                    unit = "";
                    break;
            }
            return value.ToString("G9", CultureInfo.InvariantCulture) + unit;
        }

        public void Dispose()
        {
            MainMenuAwaiter.MainMenuInitializing -= Register;
            if (preview != null)
                preview.enabled = false;
            registeredSetup?.RemoveTab(TabName);
            registeredSetup = null;
        }
    }
}
