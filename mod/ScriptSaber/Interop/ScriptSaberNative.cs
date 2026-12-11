using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

namespace ScriptSaber.Interop
{
    internal enum Status : uint { Ok, BufferTooSmall, InvalidSource, InvalidState, InvalidArgument, InternalError, NotFound }
    internal enum HostKind : uint { Vr = 0, Desktop = 1, Web = 2, VrSolo = 3 }
    internal enum Pane : uint { Main = 0, Left = 1, Right = 2 }
    internal enum InputKind : uint { Move, Press, Release, Scroll, Key, Text, Preedit, FocusLost, RotationAxis, ZoomAxis = 9 }
    internal enum ActionKind : uint { ChooseFolder = 1, ReadSource, SaveState, ReadClipboard, WriteClipboard, SaveSource, SaveAdjusted = 7, CapturePreview = 8 }
    [Flags]
    internal enum StepFlags : uint { MainUi = 1, Scene = 2, LeftUi = 4, RightUi = 8 }
    internal enum MeshKind : uint { Blade, Grip }
    internal enum BladeColorSource : uint { FixedSrgb, PlayerColor }
    internal enum ColorTextureKind : uint { None, Stripes, Noise }
    internal enum TrailKind : uint { Stock, Plane, Line }
    internal enum TrailBlend : uint { Additive, Alpha }
    internal enum FrameEvent : uint { None, NoteCut, WrongDirection, WrongHand, BombCut, FullCombo }

    [StructLayout(LayoutKind.Sequential)]
    internal struct InputEvent
    {
        internal InputKind Kind;
        internal uint Code;
        internal float X, Y, Value;
        internal Pane Pane;
    }

    internal enum ContentKind : uint
    {
        Active = 0,
        Preview = 1,
    }

    [StructLayout(LayoutKind.Sequential)]
    internal unsafe struct StepInfo
    {
        internal StepFlags Flags;
        internal fixed uint MeshGenerations[3];
        internal uint AtlasGeneration, SceneGeneration, AtlasPages, PendingActions, TextFocused, PreviewContentGeneration;
        internal uint PreviewHandheld;
        internal double PreviewTime;

        internal uint MeshGeneration(Pane pane) => MeshGenerations[(int)pane];

        internal bool UiChanged(Pane pane)
        {
            StepFlags flag = pane switch
            {
                Pane.Main => StepFlags.MainUi,
                Pane.Left => StepFlags.LeftUi,
                Pane.Right => StepFlags.RightUi,
                _ => throw new ArgumentOutOfRangeException(nameof(pane)),
            };
            return (Flags & flag) != 0;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct ActionInfo
    {
        internal uint Id;
        internal ActionKind Kind;
        internal uint ByteCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct UiBatch
    {
        internal uint IndexOffset, IndexCount, AtlasPage, Reserved;
        internal float Left, Top, Right, Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct UiVertex
    {
        internal float X, Y, U, V;
        internal uint Color, Kind;
        internal float SdfRange, SdfEdge;
        internal uint BorderColor;
        internal float CornerRadius, BorderWidth;
        internal uint Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct UiMeshInfo
    {
        internal uint BatchCount, VertexCount, IndexCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct AtlasInfo
    {
        internal uint Generation, Width, Height, ByteCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PreviewScene
    {
        internal float Left, Top, Right, Bottom;
        internal float EyeXM, EyeYM, EyeZM, TargetXM, TargetYM, TargetZM, UpX, UpY, UpZ;
        internal float Fov, NearM, FarM;
        internal float FitCenterXM, FitCenterYM, FitCenterZM;
        internal float FitHalfSizeXM, FitHalfSizeYM, FitHalfSizeZM;
        internal float ModelScale, ModelZoomMin, ModelZoomMax;
        internal uint MeshCount, Visible;
        internal float Speed;
        internal uint Studio, TrailCount;
        internal uint GridCount, Hand;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PreviewGridLine
    {
        internal float StartX, StartY, StartZ, EndX, EndY, EndZ;
        internal uint Color, Mark;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PreviewTrailVertex
    {
        internal float X, Y, Z;
        internal uint Color;
        internal float BloomAlpha;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PreviewTrailInfo
    {
        internal uint VertexCount, IndexCount;
        internal TrailBlend Blend;
        internal float Emission;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MeshVertex
    {
        internal float X, Y, Z, NormalX, NormalY, NormalZ, U, V;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MeshInfo
    {
        internal uint VertexCount, IndexCount;
        internal MeshKind Part;
        internal uint Color;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MeshMaterial
    {
        internal BladeColorSource ColorSource;
        internal uint Color;
        internal float Emission, Metallic, Roughness, Fresnel, Bloom;
        internal uint Unlit;
        internal ColorTextureKind TextureKind;
        internal uint StripeAxis, StripeRepeat, StripeColorA, StripeColorB;
        internal float ColorNoiseScale;
        internal uint ColorNoiseSeed;
        internal float NoiseRangeMin, NoiseRangeMax;
        internal uint NormalKind;
        internal float NormalNoiseScale;
        internal uint NormalNoiseSeed;
        internal float NormalHeight;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct ColorStop
    {
        internal float Age;
        internal BladeColorSource Source;
        internal uint Color;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PaintInfo
    {
        internal uint StopCount;
        internal ColorStop First, Second, Third, Fourth;

        internal ColorStop Stop(int index) => index switch
        {
            0 => First, 1 => Second, 2 => Third, 3 => Fourth,
            _ => throw new ArgumentOutOfRangeException(nameof(index)),
        };
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct SaberInfo
    {
        internal uint MeshCount, TrailCount, Enabled, StockTrail, EventMask, Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct TrailInfo
    {
        internal TrailKind Kind;
        internal TrailBlend Blend;
        internal uint Visible;
        internal float Bottom, Top, Z, Width, Duration, Opacity, Emission;
        internal float LengthScale, DurationScale, OpacityScale;
        internal uint HasColorOverride;
        internal PaintInfo Paint;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct EvaluatedPaint
    {
        internal uint Target, Index;
        internal PaintInfo Paint;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct GameNotification
    {
        internal double Time;
        internal FrameEvent Kind;
        internal uint Hand, Value, Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct FrameSample
    {
        internal double Time;
        internal float Speed;
        internal uint Hand;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct FrameEventState
    {
        internal double Elapsed;
        internal uint Count, Reserved;

        internal static FrameEventState Missing => new FrameEventState { Elapsed = double.PositiveInfinity };
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct FrameContext
    {
        internal float Speed;
        internal FrameEvent Latest;
        internal uint Combo, Reserved;
        internal FrameEventState NoteCut, WrongDirection, WrongHand, BombCut, FullCombo;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct TrailFrame
    {
        internal float Time, BottomX, BottomY, BottomZ, TipX, TipY, TipZ;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal unsafe struct TrailProjection
    {
        internal fixed float Matrix[16];
        internal float Width, Height;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct TrailSection
    {
        internal float Time, FirstX, FirstY, FirstZ, SecondX, SecondY, SecondZ;
        internal float DirectionX, DirectionY, DirectionZ, Age, Intensity;
        internal uint JoinsPrevious;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct TrailColorSample
    {
        internal uint Color;
        internal float BloomAlpha;
    }

    internal sealed unsafe class NativeMethods : IDisposable
    {
        private IntPtr library;

        internal static NativeMethods Load(string path) => new NativeMethods(path);

        private NativeMethods(string path)
        {
            // The managed plugin and native library have the same case-insensitive basename.
            // Bind every export to the explicit native module, independent of Mono's search path.
            library = LoadLibrary(Path.GetFullPath(path));
            if (library == IntPtr.Zero)
                throw new Win32Exception(Marshal.GetLastWin32Error(), $"Could not load {path}.");
            try
            {
                Create = Bind<CreateFn>("scriptsaber_create_v1");
                Destroy = Bind<DestroyFn>("scriptsaber_destroy_v1");
                SetViewport = Bind<SetViewportFn>("scriptsaber_set_viewport_v1");
                SyncCatalog = Bind<SyncCatalogFn>("scriptsaber_sync_catalog_v1");
                LoadState = Bind<LoadStateFn>("scriptsaber_load_state_v1");
                SelectSource = Bind<SelectSourceFn>("scriptsaber_select_source_v1");
                RegisterCatalogSource = Bind<RegisterSourceFn>("scriptsaber_register_catalog_source_v1");
                RegisterAdjustedSource = Bind<RegisterSourceFn>("scriptsaber_register_adjusted_source_v1");
                CatalogList = Bind<CatalogListFn>("scriptsaber_catalog_list_v1");
                ViewerState = Bind<ViewerStateFn>("scriptsaber_viewer_state_v1");
                StudioCommand = Bind<StudioCommandFn>("scriptsaber_studio_command_v1");
                PollAction = Bind<PollActionFn>("scriptsaber_poll_action_v1");
                CompleteIo = Bind<CompleteIoFn>("scriptsaber_complete_io_v1");
                PushInput = Bind<PushInputFn>("scriptsaber_push_input_v1");
                Step = Bind<StepFn>("scriptsaber_step_v1");
                UiMesh = Bind<UiMeshFn>("scriptsaber_ui_mesh_v1");
                UiAtlas = Bind<UiAtlasFn>("scriptsaber_ui_atlas_v1");
                SetPreviewPlayerColors = Bind<SetPreviewPlayerColorsFn>("scriptsaber_set_preview_player_colors_v1");
                PreviewScene = Bind<PreviewSceneFn>("scriptsaber_preview_scene_v1");
                PreviewGrid = Bind<PreviewGridFn>("scriptsaber_preview_grid_v1");
                PreviewMesh = Bind<PreviewMeshFn>("scriptsaber_preview_mesh_v1");
                PreviewMaterial = Bind<PreviewMaterialFn>("scriptsaber_preview_material_v1");
                PreviewTrail = Bind<PreviewTrailFn>("scriptsaber_preview_trail_v1");
                Saber = Bind<SaberFn>("scriptsaber_saber_v1");
                SaberMesh = Bind<SaberMeshFn>("scriptsaber_saber_mesh_v1");
                SaberMaterial = Bind<SaberMaterialFn>("scriptsaber_saber_material_v1");
                SaberTrail = Bind<SaberTrailFn>("scriptsaber_saber_trail_v1");
                SaberName = Bind<SaberNameFn>("scriptsaber_saber_name_v1");
                NotifyGame = Bind<NotifyGameFn>("scriptsaber_notify_game_v1");
                ResetSong = Bind<ResetSongFn>("scriptsaber_reset_song_v1");
                SongTime = Bind<SongTimeFn>("scriptsaber_song_time_v1");
                SongContext = Bind<SongContextFn>("scriptsaber_song_context_v1");
                EvaluateFrame = Bind<EvaluateFrameFn>("scriptsaber_evaluate_frame_v1");
                ResetTrails = Bind<ResetTrailsFn>("scriptsaber_reset_trails_v1");
                TrailGeometry = Bind<TrailGeometryFn>("scriptsaber_trail_geometry_v1");
                TrailPoseCount = Bind<TrailPoseCountFn>("scriptsaber_trail_pose_count_v1");
                TrailColors = Bind<TrailColorsFn>("scriptsaber_trail_colors_v1");
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        private T Bind<T>(string name) where T : Delegate
        {
            IntPtr address = GetProcAddress(library, name);
            if (address == IntPtr.Zero)
                throw new EntryPointNotFoundException(name);
            return Marshal.GetDelegateForFunctionPointer<T>(address);
        }

        public void Dispose()
        {
            if (library == IntPtr.Zero)
                return;
            FreeLibrary(library);
            library = IntPtr.Zero;
        }

        [DllImport("kernel32.dll", EntryPoint = "LoadLibraryW", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
        private static extern IntPtr LoadLibrary(string path);

        [DllImport("kernel32.dll", CharSet = CharSet.Ansi, ExactSpelling = true)]
        private static extern IntPtr GetProcAddress(IntPtr library, string name);

        [DllImport("kernel32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool FreeLibrary(IntPtr library);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status CreateFn(HostKind host, out uint handle);
        internal readonly CreateFn Create;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status DestroyFn(uint handle);
        internal readonly DestroyFn Destroy;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SetViewportFn(uint handle, Pane pane, float width, float height, float dpi);
        internal readonly SetViewportFn SetViewport;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SyncCatalogFn(uint handle, byte* bytes, uint length);
        internal readonly SyncCatalogFn SyncCatalog;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status LoadStateFn(uint handle, byte* bytes, uint length);
        internal readonly LoadStateFn LoadState;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SelectSourceFn(uint handle, byte* id, uint length);
        internal readonly SelectSourceFn SelectSource;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status RegisterSourceFn(uint handle, byte* id, uint idLength, byte* source, uint length);
        internal readonly RegisterSourceFn RegisterCatalogSource;
        internal readonly RegisterSourceFn RegisterAdjustedSource;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status CatalogListFn(uint handle, byte* bytes, uint capacity, out uint count);
        internal readonly CatalogListFn CatalogList;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status ViewerStateFn(uint handle, byte* bytes, uint capacity, out uint count);
        internal readonly ViewerStateFn ViewerState;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status StudioCommandFn(uint handle, byte* command, uint commandLength,
            byte* source, uint sourceLength, byte* json, uint capacity, out uint count);
        internal readonly StudioCommandFn StudioCommand;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status PollActionFn(uint handle, byte* bytes, uint capacity, out ActionInfo info);
        internal readonly PollActionFn PollAction;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status CompleteIoFn(uint handle, uint id, uint result, byte* data, uint length);
        internal readonly CompleteIoFn CompleteIo;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status PushInputFn(uint handle, in InputEvent input, byte* text, uint length);
        internal readonly PushInputFn PushInput;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status StepFn(uint handle, float dt, out StepInfo info);
        internal readonly StepFn Step;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status UiMeshFn(uint handle, Pane pane, UiBatch* batches, uint batchCapacity, UiVertex* vertices, uint vertexCapacity, uint* indices, uint indexCapacity, out UiMeshInfo info);
        internal readonly UiMeshFn UiMesh;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status UiAtlasFn(uint handle, uint page, byte* bytes, uint capacity, out AtlasInfo info);
        internal readonly UiAtlasFn UiAtlas;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SetPreviewPlayerColorsFn(uint handle, uint left, uint right);
        internal readonly SetPreviewPlayerColorsFn SetPreviewPlayerColors;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status PreviewSceneFn(uint handle, out PreviewScene info);
        internal readonly PreviewSceneFn PreviewScene;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status PreviewGridFn(uint handle, PreviewGridLine* lines, uint capacity);
        internal readonly PreviewGridFn PreviewGrid;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status PreviewMeshFn(uint handle, uint index, MeshVertex* vertices, uint vertexCapacity, uint* indices, uint indexCapacity, out MeshInfo info);
        internal readonly PreviewMeshFn PreviewMesh;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status PreviewMaterialFn(uint handle, uint index, out MeshMaterial info);
        internal readonly PreviewMaterialFn PreviewMaterial;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status PreviewTrailFn(uint handle, uint index, PreviewTrailVertex* vertices,
            uint vertexCapacity, uint* indices, uint indexCapacity, out PreviewTrailInfo info);
        internal readonly PreviewTrailFn PreviewTrail;


        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SaberFn(uint handle, ContentKind content, uint hand, out SaberInfo info);
        internal readonly SaberFn Saber;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SaberMeshFn(uint handle, ContentKind content, uint hand, uint index, MeshVertex* vertices, uint vertexCapacity, uint* indices, uint indexCapacity, out MeshInfo info);
        internal readonly SaberMeshFn SaberMesh;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SaberMaterialFn(uint handle, ContentKind content, uint hand, uint index, out MeshMaterial info);
        internal readonly SaberMaterialFn SaberMaterial;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SaberTrailFn(uint handle, ContentKind content, uint hand, uint index, out TrailInfo info);
        internal readonly SaberTrailFn SaberTrail;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SaberNameFn(uint handle, ContentKind content, uint hand, uint target, uint index, byte* bytes, uint capacity, out uint count);
        internal readonly SaberNameFn SaberName;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status NotifyGameFn(uint handle, in GameNotification notification);
        internal readonly NotifyGameFn NotifyGame;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status ResetSongFn(uint handle);
        internal readonly ResetSongFn ResetSong;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SongTimeFn(uint handle, out double time);
        internal readonly SongTimeFn SongTime;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status SongContextFn(uint handle, in FrameSample frame, out FrameContext context);
        internal readonly SongContextFn SongContext;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status EvaluateFrameFn(uint handle, ContentKind content, in FrameSample frame, EvaluatedPaint* paints, uint capacity, out uint count);
        internal readonly EvaluateFrameFn EvaluateFrame;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status ResetTrailsFn(uint handle, ContentKind content);
        internal readonly ResetTrailsFn ResetTrails;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status TrailGeometryFn(uint handle, ContentKind content, uint hand, uint index, in TrailFrame frame, TrailProjection* projection, TrailSection* sections, uint capacity, out uint count);
        internal readonly TrailGeometryFn TrailGeometry;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status TrailPoseCountFn(uint handle, ContentKind content, uint hand, uint index, out uint count);
        internal readonly TrailPoseCountFn TrailPoseCount;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        internal delegate Status TrailColorsFn(uint handle, ContentKind content, uint index, FrameSample* frame, uint playerColor, float* ages, uint ageCount, TrailColorSample* colors, uint capacity, out uint count);
        internal readonly TrailColorsFn TrailColors;
    }
}
