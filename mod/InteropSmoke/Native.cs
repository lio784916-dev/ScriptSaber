using System;
using System.Runtime.InteropServices;

// Bindings for the smoke test follow ffi/include/scriptsaber.h.
internal static unsafe class Native
{
    private const string Library = "scriptsaber.dll";
    private const CallingConvention Cdecl = CallingConvention.Cdecl;

    internal enum Status : uint { Ok, BufferTooSmall, InvalidSource, InvalidState, InvalidArgument, InternalError, NotFound }
    internal enum HostKind : uint { Vr, Desktop, Web, VrSolo }
    internal enum Pane : uint { Main, Left, Right }
    internal enum ActionKind : uint { ChooseFolder = 1, ReadSource, SaveState, ReadClipboard, WriteClipboard, SaveSource, SaveAdjusted, CapturePreview = 8 }

    [StructLayout(LayoutKind.Sequential)]
    internal struct InputEvent
    {
        internal uint Kind, Code;
        internal float X, Y, Value;
        internal Pane Pane;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct StepInfo
    {
        internal uint Flags;
        internal fixed uint MeshGenerations[3];
        internal uint AtlasGeneration, SceneGeneration, AtlasPages, PendingActions, TextFocused, Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct ActionInfo
    {
        internal uint Id;
        internal ActionKind Kind;
        internal uint ByteCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct SaberInfo
    {
        internal uint MeshCount, TrailCount, Enabled, StockTrail, EventMask, Reserved;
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
    internal struct UiBatch
    {
        internal uint IndexOffset, IndexCount, AtlasPage, Reserved;
        internal float Left, Top, Right, Bottom;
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
    internal struct MeshVertex
    {
        internal float X, Y, Z, Nx, Ny, Nz, U, V;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MeshInfo
    {
        internal uint VertexCount, IndexCount, Part, Color;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MaterialInfo
    {
        internal uint ColorSource, Color;
        internal float Emission, Metallic, Roughness, Fresnel, Bloom;
        internal uint Lighting, Texture, StripeAxis, StripeRepeat;
        internal fixed uint StripeColors[2];
        internal float NoiseScale;
        internal uint NoiseSeed;
        internal fixed float NoiseRange[2];
        internal uint NormalMap;
        internal float NormalScale;
        internal uint NormalSeed;
        internal float NormalHeight;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct GameNotification
    {
        internal double Time;
        internal uint Kind, Hand, Value, Reserved;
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
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct SongContext
    {
        internal float Speed;
        internal uint Latest, Combo, Reserved;
        internal FrameEventState NoteCut, WrongDirection, WrongHand, BombCut, FullCombo;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct ColorStop
    {
        internal float Age;
        internal uint ColorSource, Color;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PaintInfo
    {
        internal uint Count;
        internal ColorStop First, Second, Third, Fourth;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct EvaluatedPaint
    {
        internal uint Target, Index;
        internal PaintInfo Paint;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct TrailFrame
    {
        internal float Time, BottomX, BottomY, BottomZ, TipX, TipY, TipZ;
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

    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_create_v1")]
    internal static extern Status Create(HostKind host, out uint handle);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_destroy_v1")]
    internal static extern Status Destroy(uint handle);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_set_viewport_v1")]
    internal static extern Status SetViewport(uint handle, Pane pane, float width, float height, float dpi);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_sync_catalog_v1")]
    internal static extern Status SyncCatalog(uint handle, byte[] json, uint length);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_load_state_v1")]
    internal static extern Status LoadState(uint handle, byte[] json, uint length);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_select_source_v1")]
    internal static extern Status SelectSource(uint handle, byte[] id, uint length);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_register_adjusted_source_v1")]
    internal static extern Status RegisterAdjusted(uint handle, byte[] id, uint idLength, byte[] source, uint sourceLength);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_poll_action_v1")]
    internal static extern Status PollAction(uint handle, [Out] byte[]? bytes, uint capacity, out ActionInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_complete_io_v1")]
    internal static extern Status Complete(uint handle, uint action, uint result, byte[]? data, uint length);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_push_input_v1")]
    internal static extern Status PushInput(uint handle, in InputEvent input, byte[]? text, uint length);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_step_v1")]
    internal static extern Status Step(uint handle, float seconds, out StepInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_ui_mesh_v1")]
    internal static extern Status UiMesh(uint handle, Pane pane, UiBatch* batches, uint batchCapacity,
        UiVertex* vertices, uint vertexCapacity, uint* indices, uint indexCapacity, out UiMeshInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_ui_atlas_v1")]
    internal static extern Status UiAtlas(uint handle, uint page, [Out] byte[]? pixels, uint capacity, out AtlasInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_active_saber_v1")]
    internal static extern Status ActiveSaber(uint handle, uint hand, out SaberInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_active_mesh_v1")]
    internal static extern Status ActiveMesh(uint handle, uint hand, uint index, MeshVertex* vertices, uint vertexCapacity,
        uint* indices, uint indexCapacity, out MeshInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_active_material_v1")]
    internal static extern Status ActiveMaterial(uint handle, uint hand, uint index, out MaterialInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_active_name_v1")]
    internal static extern Status ActiveName(uint handle, uint hand, uint target, uint index,
        [Out] byte[] name, uint capacity, out uint count);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_preview_mesh_v1")]
    internal static extern Status PreviewMesh(uint handle, uint index, MeshVertex* vertices, uint vertexCapacity,
        uint* indices, uint indexCapacity, out MeshInfo info);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_set_preview_player_colors_v1")]
    internal static extern Status SetPreviewPlayerColors(uint handle, uint left, uint right);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_viewer_state_v1")]
    internal static extern Status ViewerState(uint handle, [Out] byte[]? json, uint capacity, out uint count);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_studio_command_v1")]
    internal static extern Status StudioCommand(uint handle, byte[] command, uint commandLength,
        byte[]? source, uint sourceLength, [Out] byte[]? json, uint capacity, out uint count);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_notify_game_v1")]
    internal static extern Status NotifyGame(uint handle, in GameNotification notification);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_song_time_v1")]
    internal static extern Status SongTime(uint handle, out double seconds);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_song_context_v1")]
    internal static extern Status ReadSongContext(uint handle, in FrameSample frame, out SongContext context);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_evaluate_frame_v1")]
    internal static extern Status EvaluateFrame(uint handle, in FrameSample frame, out EvaluatedPaint paint,
        uint capacity, out uint count);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_reset_song_v1")]
    internal static extern Status ResetSong(uint handle);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_trail_pose_count_v1")]
    internal static extern Status TrailPoseCount(uint handle, uint hand, uint index, out uint count);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_trail_geometry_v1")]
    internal static extern Status TrailGeometry(uint handle, uint hand, uint index, in TrailFrame frame,
        IntPtr projection, [Out] TrailSection[] sections, uint capacity, out uint count);
    [DllImport(Library, CallingConvention = Cdecl, EntryPoint = "scriptsaber_trail_colors_v1")]
    internal static extern Status TrailColors(uint handle, uint index, in FrameSample frame, uint playerColor,
        float[] ages, uint ageCount, [Out] TrailColorSample[] colors, uint capacity, out uint count);
}
