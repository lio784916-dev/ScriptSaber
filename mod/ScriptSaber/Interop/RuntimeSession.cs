using System;
using System.Runtime.CompilerServices;
using System.Text;

namespace ScriptSaber.Interop
{
    internal sealed unsafe partial class RuntimeSession : IDisposable
    {
        internal const uint Left = AbiConstants.HAND_LEFT, Right = AbiConstants.HAND_RIGHT, Song = AbiConstants.HAND_SONG;
        private uint handle;
        private readonly NativeMethods native;

        internal RuntimeSession(NativeMethods native, HostKind host)
        {
            this.native = native;
            Check(native.Create(host, out handle), nameof(native.Create));
        }

        internal void SetViewport(Pane pane, float width, float height) =>
            Check(native.SetViewport(handle, pane, width, height, 1f));

        internal void SetPreviewPlayerColors(uint left, uint right) =>
            Check(native.SetPreviewPlayerColors(handle, left, right));

        internal void SyncCatalog(byte[] json)
        {
            fixed (byte* data = json)
                Check(native.SyncCatalog(handle, data, (uint)json.Length));
        }

        internal void LoadState(byte[] json)
        {
            fixed (byte* data = json)
                Check(native.LoadState(handle, data, (uint)json.Length));
        }

        internal Status Register(string id, byte[] source) => RegisterSource(id, source, adjusted: false);

        internal Status RegisterAdjustedSource(string parentContentId, byte[] source) =>
            RegisterSource(parentContentId, source, adjusted: true);

        private Status RegisterSource(string id, byte[] source, bool adjusted)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(id);
            fixed (byte* name = bytes)
            fixed (byte* data = source)
                return adjusted
                    ? native.RegisterAdjustedSource(handle, name, (uint)bytes.Length, data, (uint)source.Length)
                    : native.RegisterCatalogSource(handle, name, (uint)bytes.Length, data, (uint)source.Length);
        }

        internal void Push(InputEvent input, string? text = null)
        {
            byte[]? bytes = text == null ? null : Encoding.UTF8.GetBytes(text);
            fixed (byte* data = bytes)
                Check(native.PushInput(handle, in input, data, (uint)(bytes?.Length ?? 0)));
        }

        internal StepInfo Step(float dt)
        {
            Check(native.Step(handle, dt, out StepInfo info));
            return info;
        }

        internal (UiBatch[] Batches, UiVertex[] Vertices, uint[] Indices) UiMesh(Pane pane)
        {
            CheckSize(native.UiMesh(handle, pane, null, 0, null, 0, null, 0, out UiMeshInfo info));
            var batches = new UiBatch[info.BatchCount];
            var vertices = new UiVertex[info.VertexCount];
            var indices = new uint[info.IndexCount];
            fixed (UiBatch* batch = batches)
            fixed (UiVertex* vertex = vertices)
            fixed (uint* index = indices)
                Check(native.UiMesh(handle, pane, batch, info.BatchCount, vertex, info.VertexCount, index, info.IndexCount, out _));
            return (batches, vertices, indices);
        }

        internal (AtlasInfo Info, byte[]? Pixels) Atlas(uint page, uint previousGeneration)
        {
            CheckSize(native.UiAtlas(handle, page, null, 0, out AtlasInfo info));
            if (info.Generation == previousGeneration)
                return (info, null);
            var bytes = new byte[info.ByteCount];
            fixed (byte* pixels = bytes)
                Check(native.UiAtlas(handle, page, pixels, (uint)bytes.Length, out _));
            return (info, bytes);
        }

        internal bool TryAction(out ActionInfo info, out byte[] payload)
        {
            Status status = native.PollAction(handle, null, 0, out info);
            payload = Array.Empty<byte>();
            if (status == Status.NotFound)
                return false;
            if (status == Status.BufferTooSmall)
            {
                payload = new byte[info.ByteCount];
                fixed (byte* bytes = payload)
                    status = native.PollAction(handle, bytes, (uint)payload.Length, out info);
            }
            Check(status, nameof(native.PollAction));
            return true;
        }

        internal Status Complete(ActionInfo action, uint result, byte[]? data = null)
        {
            fixed (byte* bytes = data)
                return native.CompleteIo(handle, action.Id, result, bytes, (uint)(data?.Length ?? 0));
        }

        internal byte[] State() => ReadJson(native.ViewerState.Invoke);
        internal byte[] Catalog() => ReadJson(native.CatalogList.Invoke);

        private delegate Status ReadBytes(uint handle, byte* bytes, uint capacity, out uint count);

        private byte[] ReadJson(ReadBytes read)
        {
            CheckSize(read(handle, null, 0, out uint count));
            var bytes = new byte[count];
            fixed (byte* data = bytes)
                Check(read(handle, data, count, out _));
            return bytes;
        }

        internal SaberInfo Saber(uint hand, ContentKind content = ContentKind.Active)
        {
            Check(native.Saber(handle, content, hand, out SaberInfo info));
            return info;
        }

        private delegate Status ReadMesh(MeshVertex* vertices, uint vertexCount, uint* indices, uint indexCount, out MeshInfo info);

        internal MeshBuffer Mesh(uint hand, uint index, ContentKind content = ContentKind.Active) =>
            ReadMeshBuffer((MeshVertex* vertices, uint vertexCount, uint* indices, uint indexCount, out MeshInfo info) =>
                native.SaberMesh(handle, content, hand, index, vertices, vertexCount, indices, indexCount, out info), null);

        internal MeshBuffer PreviewMesh(uint index, MeshBuffer? reuse) =>
            ReadMeshBuffer((MeshVertex* vertices, uint vertexCount, uint* indices, uint indexCount, out MeshInfo info) =>
                native.PreviewMesh(handle, index, vertices, vertexCount, indices, indexCount, out info), reuse);

        private static MeshBuffer ReadMeshBuffer(ReadMesh query, MeshBuffer? reuse)
        {
            CheckSize(query(null, 0, null, 0, out MeshInfo info));
            if (reuse != null && reuse.Vertices.Count == info.VertexCount && reuse.Indices.Count == info.IndexCount)
            {
                fixed (MeshVertex* vp = reuse.Vertices.Array!)
                fixed (uint* ip = reuse.Indices.Array!)
                    Check(query(vp, info.VertexCount, ip, info.IndexCount, out _));
                reuse.Info = info;
                return reuse;
            }
            var vertices = new MeshVertex[info.VertexCount];
            var indices = new uint[info.IndexCount];
            fixed (MeshVertex* vp = vertices)
            fixed (uint* ip = indices)
                Check(query(vp, info.VertexCount, ip, info.IndexCount, out _));
            return new MeshBuffer(info, vertices, indices);
        }

        internal PreviewScene Preview()
        {
            Check(native.PreviewScene(handle, out PreviewScene info));
            return info;
        }

        internal void PreviewGrid(uint count, ref PreviewGridLine[] lines)
        {
            if (lines.Length != count) lines = new PreviewGridLine[count];
            fixed (PreviewGridLine* pointer = lines)
            {
                Check(native.PreviewGrid(handle, pointer, count, out uint written));
                if (written != count) throw new InvalidOperationException("Preview grid changed after reading the scene.");
            }
        }

        internal PreviewRigidTransform PreviewMeshInverse(uint index)
        {
            Check(native.PreviewMeshInverse(handle, index, out PreviewRigidTransform inverse));
            return inverse;
        }

        internal MeshMaterial PreviewMaterial(uint index)
        {
            Check(native.PreviewMaterial(handle, index, out MeshMaterial info));
            return info;
        }

        internal PreviewTrailInfo PreviewTrail(uint index, ref PreviewTrailVertex[] vertices, ref uint[] indices)
        {
            CheckSize(native.PreviewTrail(handle, index, null, 0, null, 0, out PreviewTrailInfo info));
            if (vertices.Length != info.VertexCount) vertices = new PreviewTrailVertex[info.VertexCount];
            if (indices.Length != info.IndexCount) indices = new uint[info.IndexCount];
            fixed (PreviewTrailVertex* vertexPtr = vertices)
            fixed (uint* indexPtr = indices)
                Check(native.PreviewTrail(handle, index, vertexPtr, info.VertexCount, indexPtr, info.IndexCount, out info));
            return info;
        }

        internal MeshMaterial Material(uint hand, uint index, ContentKind content = ContentKind.Active)
        {
            Check(native.SaberMaterial(handle, content, hand, index, out MeshMaterial info));
            return info;
        }

        internal TrailInfo Trail(uint hand, uint index, ContentKind content = ContentKind.Active)
        {
            Check(native.SaberTrail(handle, content, hand, index, out TrailInfo trail));
            return trail;
        }

        internal string Name(uint hand, uint target, uint index, ContentKind content = ContentKind.Active)
        {
            CheckSize(native.SaberName(handle, content, hand, target, index, null, 0, out uint count));
            var bytes = new byte[count];
            fixed (byte* data = bytes)
                Check(native.SaberName(handle, content, hand, target, index, data, count, out _));
            return Encoding.UTF8.GetString(bytes);
        }

        internal void Notify(GameNotification notification) => Check(native.NotifyGame(handle, in notification));
        internal void ResetSong() => Check(native.ResetSong(handle));
        internal void ResetTrails(ContentKind content = ContentKind.Active) => Check(native.ResetTrails(handle, content));

        internal FrameContext SongContext(FrameSample frame)
        {
            Check(native.SongContext(handle, in frame, out FrameContext context));
            return context;
        }

        internal int Evaluate(FrameSample frame, ref EvaluatedPaint[] paints, ContentKind content = ContentKind.Active)
        {
            Check(Evaluate(frame, ref paints, content, out int count));
            return count;
        }

        internal Status Evaluate(FrameSample frame, ref EvaluatedPaint[] paints, ContentKind content, out int count)
        {
            fixed (EvaluatedPaint* output = paints)
            {
                Status status = native.EvaluateFrame(handle, content, in frame, output, (uint)paints.Length, out uint required);
                if (status != Status.BufferTooSmall)
                {
                    count = (int)required;
                    return status;
                }
                Array.Resize(ref paints, (int)required);
            }
            fixed (EvaluatedPaint* output = paints)
            {
                Status status = native.EvaluateFrame(handle, content, in frame, output, (uint)paints.Length, out uint written);
                count = (int)written;
                return status;
            }
        }

        internal ParticleCounts Particles(ContentKind content, uint hand, TrailFrame? pose,
            in ParticleCamera camera, float speed, uint player, ParticleVertex[] vertices, int[] indices)
        {
            TrailFrame frame = pose.GetValueOrDefault();
            fixed (ParticleVertex* v = vertices)
            fixed (int* i = indices)
            {
                Check(native.ParticleGeometry(handle, content, hand, pose.HasValue ? &frame : null,
                    in camera, speed, player, v, (uint)vertices.Length, (uint*)i, (uint)indices.Length, out var counts));
                return counts;
            }
        }

        internal int Geometry(ContentKind content, uint hand, uint index, TrailFrame frame, TrailProjection* projection, TrailSection[] sections)
        {
            // The non-null buffer commits an initial pose even when there is no section yet.
            fixed (TrailSection* output = sections)
            {
                Check(native.TrailGeometry(handle, content, hand, index, in frame, projection, output, (uint)sections.Length, out uint count));
                return (int)count;
            }
        }

        internal int PoseCount(uint hand, uint index, ContentKind content = ContentKind.Active)
        {
            Check(native.TrailPoseCount(handle, content, hand, index, out uint count));
            return (int)count;
        }

        internal void TrailColors(uint index, FrameSample? frame, uint player, float[] ages, TrailColorSample[] colors, int count,
            ContentKind content = ContentKind.Active)
        {
            FrameSample sample = frame.GetValueOrDefault();
            fixed (float* input = ages)
            fixed (TrailColorSample* output = colors)
                Check(native.TrailColors(handle, content, index, frame.HasValue ? &sample : null,
                    player, input, (uint)count, output, (uint)colors.Length, out _));
        }

        internal static bool ValidSpeed(float speed) => speed >= 0f && !float.IsInfinity(speed);
        private static void CheckSize(Status status, [CallerMemberName] string operation = "") =>
            Check(status == Status.BufferTooSmall ? Status.Ok : status, operation);

        internal static void Check(Status status, [CallerMemberName] string operation = "")
        {
            if (status != Status.Ok)
                throw new InvalidOperationException($"ScriptSaber {operation} returned {status}.");
        }

        public void Dispose()
        {
            if (handle == 0) return;
            native.Destroy(handle);
            handle = 0;
        }
    }

    internal sealed class MeshBuffer
    {
        internal MeshBuffer(MeshInfo info, MeshVertex[] vertices, uint[] indices)
        {
            Info = info;
            Vertices = new ArraySegment<MeshVertex>(vertices);
            Indices = new ArraySegment<uint>(indices);
        }

        internal MeshInfo Info { get; set; }
        internal ArraySegment<MeshVertex> Vertices { get; }
        internal ArraySegment<uint> Indices { get; }
    }
}
