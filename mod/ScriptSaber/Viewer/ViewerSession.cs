using System;
using System.Collections.Generic;
using ScriptSaber.Host;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.Unity;
using UnityEngine;
using Logger = IPA.Logging.Logger;

namespace ScriptSaber.Viewer
{
    internal sealed class ViewerSession : MonoBehaviour
    {
        private const uint DefaultLeft = AbiConstants.VIEWER_LEFT_RGBA;
        private const uint DefaultRight = AbiConstants.VIEWER_RIGHT_RGBA;

        private readonly List<(uint Generation, Texture2D Texture)> atlas = new List<(uint, Texture2D)>();
        private readonly HashSet<string> registeredAdjusted = new HashSet<string>(StringComparer.Ordinal);
        private NativeMethods native = null!;
        private SourceFiles files = null!;
        private Logger logger = null!;
        private ViewerPanel[] panels = Array.Empty<ViewerPanel>();
        private MenuHandheldSabers? handheld;
        private HostKind host;
        private PlayerDataModel? player;
        private RuntimeSession? runtime;
        private (uint Left, uint Right)? colors;
        private uint atlasGeneration;
        private bool presented, textFocused;
        private bool previewHandheld;

        internal RuntimeSession? Runtime => runtime;
        internal Texture2D? AtlasTexture(uint page) => page < atlas.Count ? atlas[(int)page].Texture : null;

        internal void Initialize(NativeMethods methods, SourceFiles store, SaberShaders shaders, Logger log, HostKind kind)
        {
            native = methods;
            files = store;
            logger = log;
            host = kind;
            if (host == HostKind.Vr) handheld = new MenuHandheldSabers(shaders, log);
        }

        internal void Attach(params ViewerPanel[] views) => panels = views;

        internal void SetPresented(bool visible)
        {
            presented = visible;
            if (!visible) Close();
        }

        private void LateUpdate()
        {
            if (panels.Length == 0) return;
            try
            {
                if ((host == HostKind.Vr && !presented) || !panels[0].IsVisible)
                {
                    Close();
                    return;
                }
                if (!panels[0].PrepareLayout()) return;
                if (runtime == null)
                {
                    runtime = new RuntimeSession(native, host);
                    files.RefreshViewer(runtime, registeredAdjusted);
                }

                for (int index = 0; index < panels.Length; index++)
                {
                    var panel = panels[index];
                    if (index == 0 || panel.PrepareLayout())
                        panel.PrepareFrame(runtime, textFocused);
                }
                UpdatePlayerColors(runtime);
                StepInfo step = runtime.Step(Time.unscaledDeltaTime);
                if (step.PendingActions != 0 && files.Drain(runtime, ViewerIo.Respond, registeredAdjusted))
                {
                    Close();
                    return;
                }

                textFocused = step.TextFocused != 0;
                if (step.AtlasGeneration != atlasGeneration)
                    UpdateAtlas(runtime, step);
                bool nextHandheld = step.PreviewHandheld != 0;
                if (previewHandheld != nextHandheld)
                {
                    // Both renderers share the native Preview history.
                    runtime.ResetTrails(ContentKind.Preview);
                    previewHandheld = nextHandheld;
                }
                foreach (var panel in panels)
                    panel.Draw(step);
                if (handheld != null && colors is (uint left, uint right))
                    handheld.Update(runtime, step, SaberShaders.ColorFromSrgb(left), SaberShaders.ColorFromSrgb(right),
                        player?.playerData?.playerSpecificSettings?.saberTrailIntensity ?? 1f);
            }
            catch (Exception error)
            {
                Close();
                logger.Error(error);
                enabled = false;
            }
        }

        private void UpdatePlayerColors(RuntimeSession session)
        {
            if (player == null) player = FindObjectOfType<PlayerDataModel>();
            ColorScheme? scheme = player?.playerData?.colorSchemesSettings?.GetOverrideColorScheme();
            var current = scheme == null
                ? (DefaultLeft, DefaultRight)
                : (SaberShaders.Rgba(scheme.saberAColor), SaberShaders.Rgba(scheme.saberBColor));
            if (colors == current) return;
            session.SetPreviewPlayerColors(current.Item1, current.Item2);
            colors = current;
        }

        private void UpdateAtlas(RuntimeSession session, StepInfo step)
        {
            for (uint page = 0; page < step.AtlasPages; page++)
            {
                var (generation, texture) = page < atlas.Count ? atlas[(int)page] : (0u, (Texture2D)null!);
                var data = session.Atlas(page, generation);
                if (data.Pixels == null) continue;
                if (texture == null)
                    texture = new Texture2D((int)data.Info.Width, (int)data.Info.Height, TextureFormat.R8, false, true)
                    {
                        name = $"ScriptSaber Noto SDF {page}",
                        filterMode = FilterMode.Bilinear,
                        wrapMode = TextureWrapMode.Clamp,
                    };
                texture.LoadRawTextureData(data.Pixels);
                texture.Apply(false, false);
                if (page == atlas.Count) atlas.Add((data.Info.Generation, texture));
                else atlas[(int)page] = (data.Info.Generation, texture);
            }
            atlasGeneration = step.AtlasGeneration;
        }

        private void OnDisable() => Close();

        internal void Close()
        {
            handheld?.Dispose();
            if (runtime == null) return;
            runtime.Dispose();
            runtime = null;
            foreach (var panel in panels)
                if (panel != null) panel.ResetSession();
            foreach (var page in atlas) Destroy(page.Texture);
            atlas.Clear();
            registeredAdjusted.Clear();
            atlasGeneration = 0;
            textFocused = false;
            previewHandheld = false;
            colors = null;
        }
    }
}
