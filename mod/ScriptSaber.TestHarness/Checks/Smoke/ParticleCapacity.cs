using System;
using System.IO;
using System.Text;
using ScriptSaber.Interop;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Checks.Sabers;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Smoke
{
    internal sealed class ParticleCapacity
    {
        public long? ManagedBytes { get; }
        public uint AccumulationIndices { get; }
        public uint OverlayIndices { get; }
        public bool Cleared { get; }
        public uint BeforeCutIndices { get; }
        public uint CutBurstIndices { get; }
        public uint ExpiredCutIndices { get; }
        public long? CutBurstManagedBytes { get; }
        public bool CutBurstMatches => BeforeCutIndices == 0 && CutBurstIndices == 12 * 6
            && ExpiredCutIndices == 0 && (CutBurstManagedBytes ?? 0) == 0;
        internal bool Matches => AccumulationIndices == 512 * 6 && OverlayIndices == 256 * 6
            && Cleared && (ManagedBytes ?? 0) == 0 && CutBurstMatches;

        internal ParticleCapacity()
        {
            const string source = @"blade { let body=box(2mm,2mm,1m) } grip {} trail {}
                particles {
                    let glow=point(rate=128,lifetime=2s,blend=additive)
                    let dust=point(rate=128,lifetime=2s,blend=alpha)
                }";
            using var trial = SaberExpectation.Open(Encoding.UTF8.GetBytes(source), Array.Empty<RequiredPartPixels>())
                ?? throw new InvalidDataException("Invalid particle fixture.");
            var parent = new GameObject("Particle capacity probe");
            try
            {
                var camera = parent.AddComponent<Camera>();
                camera.enabled = false;
                using var visual = new SaberParticleVisual(SmokeHandheld.Shaders, 0, parent.transform);
                var renderer = parent.GetComponentInChildren<MeshRenderer>();
                var mesh = renderer.GetComponent<MeshFilter>().sharedMesh;
                void Draw(float time)
                {
                    var pose = new TrailFrame { Time = time, RotationW = 1f, BottomZ = 1f };
                    visual.Update(trial.Runtime, ContentKind.Active, RuntimeSession.Left, pose, camera, 1f, Color.red);
                    pose.BottomZ = 2f;
                    visual.Update(trial.Runtime, ContentKind.Active, RuntimeSession.Right, pose, camera, 1f, Color.blue);
                }
                Draw(0f);
                Draw(1f);
                long? start = TrailTiming.Allocated?.Invoke();
                for (int i = 1; i <= 64; i++) Draw(1f + i / 256f);
                ManagedBytes = TrailTiming.Allocated?.Invoke() - start;
                if (renderer.enabled && mesh.subMeshCount == 2 && renderer.sharedMaterials.Length == 2)
                {
                    AccumulationIndices = mesh.GetIndexCount(0);
                    OverlayIndices = mesh.GetIndexCount(1);
                }
                visual.Clear();
                Cleared = !renderer.enabled;

                const string burstSource = @"blade { let body=box(2mm,2mm,1m) } grip {} trail {}
                    particles { let glow=point(rate=0,lifetime=1s,blend=additive).burst(on=events.noteCut,count=12) }";
                using var burst = SaberExpectation.Open(Encoding.UTF8.GetBytes(burstSource), Array.Empty<RequiredPartPixels>())
                    ?? throw new InvalidDataException("Invalid cut burst fixture.");
                var burstPose = new TrailFrame { RotationW = 1f, BottomZ = 1f };
                void DrawBurst() => visual.Update(burst.Runtime, ContentKind.Active, RuntimeSession.Left,
                    burstPose, camera, 1f, Color.red);
                // Upload keeps the previous mesh data while the renderer is disabled.
                uint DrawnIndices() => renderer.enabled ? mesh.GetIndexCount(0) + mesh.GetIndexCount(1) : 0;

                DrawBurst();
                BeforeCutIndices = DrawnIndices();
                burstPose.Time = 0.25f;
                burst.Runtime.Notify(new GameNotification
                {
                    Kind = FrameEvent.NoteCut, Hand = RuntimeSession.Left, Time = burstPose.Time,
                });
                long? burstStart = TrailTiming.Allocated?.Invoke();
                DrawBurst();
                CutBurstManagedBytes = TrailTiming.Allocated?.Invoke() - burstStart;
                CutBurstIndices = DrawnIndices();
                burstPose.Time = 1.5f;
                DrawBurst();
                ExpiredCutIndices = DrawnIndices();
            }
            finally
            {
                UnityEngine.Object.Destroy(parent);
            }
        }
    }
}
