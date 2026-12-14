using System;
using System.Diagnostics;
using ScriptSaber.Sabers;
using UnityEngine;
using UnityEngine.Profiling;

namespace ScriptSaber.TestHarness.Checks.Smoke
{
    internal sealed class TrailTiming
    {
        internal static readonly Func<long>? Allocated = typeof(GC).GetMethod("GetAllocatedBytesForCurrentThread",
            Type.EmptyTypes)?.CreateDelegate(typeof(Func<long>)) as Func<long>;
        private readonly FrameTiming[] timings = new FrameTiming[1];
        private int frame = -1;
        private int calls;
        public int PeakSections { get; private set; }
        public long MeshBytes { get; private set; }
        public long TextureBytes { get; private set; }
        public int GpuFrames { get; private set; }
        public double GpuMilliseconds { get; private set; }
        public Totals Small { get; } = new Totals();
        public Totals Large { get; } = new Totals();

        internal readonly struct Start
        {
            internal Start(long bytes, long ticks) { Bytes = bytes; Ticks = ticks; }
            internal long Bytes { get; }
            internal long Ticks { get; }
        }

        internal sealed class Totals
        {
            public int Calls { get; internal set; }
            public long? ManagedBytes { get; internal set; } = Allocated == null ? (long?)null : 0;
            public long Ticks { get; internal set; }
            public double? MeanMicroseconds => Calls == 0 ? (double?)null : Ticks * 1e6 / Stopwatch.Frequency / Calls;
        }

        internal static Start Begin() => new Start(Allocated?.Invoke() ?? 0, Stopwatch.GetTimestamp());

        internal void End(SaberTrailVisual trail, Start start)
        {
            long ticks = Stopwatch.GetTimestamp() - start.Ticks;
            long bytes = (Allocated?.Invoke() ?? 0) - start.Bytes;
            if (++calls <= 16) return;
            var totals = trail.SampleCount <= 96 ? Small : Large;
            totals.Calls++;
            totals.Ticks += ticks;
            totals.ManagedBytes += bytes;
            if (trail.SampleCount > PeakSections)
            {
                PeakSections = trail.SampleCount;
                MeshBytes = Profiler.GetRuntimeMemorySizeLong(trail.Mesh);
                var material = trail.Renderer.sharedMaterial;
                if (material.HasProperty("_Sections") && material.GetTexture("_Sections") is Texture texture)
                    TextureBytes = Profiler.GetRuntimeMemorySizeLong(texture);
            }
            if (frame == Time.frameCount) return;
            frame = Time.frameCount;
            FrameTimingManager.CaptureFrameTimings();
            if (FrameTimingManager.GetLatestTimings(1, timings) != 0 && timings[0].gpuFrameTime > 0)
            {
                GpuFrames++;
                GpuMilliseconds += timings[0].gpuFrameTime;
            }
        }
    }
}
