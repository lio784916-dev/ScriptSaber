using System.Linq;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using UnityEngine;
using UnityEngine.Profiling;

namespace ScriptSaber.TestHarness.Checks.Smoke
{
    // Exercise both storage sizes on the real Unity objects before installing gameplay clock hooks.
    internal sealed class TrailCapacity
    {
        private readonly Mesh mesh;
        private readonly Material material;
        private readonly Texture small;
        private readonly Texture large;

        internal TrailCapacity()
        {
            using var trial = SmokeHandheld.OpenTrial();
            var runtime = trial.Runtime;
            uint index = trial.Trails.Single(t => t.Name == "ribbon").Index;
            using var trail = new SaberTrailVisual(runtime, ContentKind.Active, RuntimeSession.Left, index, "capacity",
                runtime.Trail(RuntimeSession.Left, index), Color.white, 0, SmokeHandheld.Shaders, new SaberTrailVisual.Scratch());
            mesh = trail.Mesh;
            material = trail.Material;
            small = material.GetTexture("_Sections");
            var rotations = new[] { Quaternion.identity, Quaternion.AngleAxis(90f, Vector3.up),
                Quaternion.AngleAxis(180f, Vector3.up), Quaternion.AngleAxis(270f, Vector3.up) };
            long? start = TrailTiming.Allocated?.Invoke();
            for (int i = 0; i < 256; i++)
                trail.Update(Vector3.zero, rotations[i % 4], i * 0.0001f, null, null);
            ManagedBytes = TrailTiming.Allocated?.Invoke() - start;
            large = material.GetTexture("_Sections");
            PeakSections = trail.SampleCount;
            MeshBytes = Profiler.GetRuntimeMemorySizeLong(mesh);
            ShortBytes = Profiler.GetRuntimeMemorySizeLong(small);
            FullBytes = Profiler.GetRuntimeMemorySizeLong(large);
            var full = new TrailBuffer(trail.Renderer);
            Complete = full.Vertices.Length == PeakSections * 2 && full.Triangles.Length == (PeakSections - 1) * 6;
            trail.Update(Vector3.zero, rotations[0], 0.14f, null, null);
            trail.Update(Vector3.zero, rotations[1], 0.141f, null, null);
            var split = new TrailBuffer(trail.Renderer);
            Split = split.Triangles.Length == (trail.SampleCount - 2) * 6;
            trail.Clear();
            Cleared = !trail.Renderer.enabled && trail.SampleCount == 0;
            runtime.ResetTrails();
            trail.Update(Vector3.zero, rotations[0], 0f, null, null);
            trail.Update(Vector3.zero, rotations[0], 0.01f, null, null);
            Reused = trail.Mesh == mesh && material.GetTexture("_Sections") == small
                && new TrailBuffer(trail.Renderer).Triangles.Length == 6;
        }

        public int PeakSections { get; }
        public long? ManagedBytes { get; }
        public long MeshBytes { get; }
        public long ShortBytes { get; }
        public long FullBytes { get; }
        public bool Complete { get; }
        public bool Split { get; }
        public bool Cleared { get; }
        public bool Reused { get; }
        public bool Released => mesh == null && material == null && small == null && large == null;
        internal bool Matches => PeakSections == AbiConstants.MAX_TRAIL_SECTIONS && Complete && Split
            && Cleared && Reused && Released && (ManagedBytes ?? 0) == 0;
    }
}
