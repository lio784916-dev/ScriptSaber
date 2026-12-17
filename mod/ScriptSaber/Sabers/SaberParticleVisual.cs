using System;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber.Sabers
{
    // One mesh per pair. Each saber callback replaces only its own hand's snapshot.
    internal sealed class SaberParticleVisual : IDisposable
    {
        internal const string ObjectName = "ScriptSaber particles";
        private const int Capacity = 256;
        private sealed class Hand
        {
            internal readonly ParticleVertex[] Vertices = new ParticleVertex[Capacity * 4];
            internal readonly int[] Indices = new int[Capacity * 6];
            internal ParticleCounts Counts;
            internal int Cursor;
            internal int Total => (int)(Counts.Additive + Counts.Alpha);

            internal float Distance(Vector3 eye)
            {
                if (Cursor == Total) return -1f;
                return ((Point(Cursor * 4) + Point(Cursor * 4 + 2)) * 0.5f - eye).sqrMagnitude;
            }

            internal Vector3 Point(int i)
            {
                ref var v = ref Vertices[i];
                return new Vector3(v.PositionX, v.PositionY, v.PositionZ);
            }
        }

        private readonly Hand left = new Hand(), right = new Hand();
        private readonly Vector3[] positions = new Vector3[Capacity * 8];
        private readonly Vector2[] uv = new Vector2[Capacity * 8];
        private readonly Vector3[] data = new Vector3[Capacity * 8];
        private readonly Color[] colors = new Color[Capacity * 8];
        private readonly int[] triangles = new int[Capacity * 12];
        private readonly GameObject root;
        private readonly Mesh mesh;
        private readonly MeshRenderer renderer;
        private readonly Material accumulation, overlay;

        internal SaberParticleVisual(SaberShaders shaders, int layer, Transform? parent = null)
        {
            try
            {
                root = new GameObject(ObjectName) { layer = layer };
                if (parent != null) root.transform.SetParent(parent, false);
                mesh = new Mesh { name = root.name };
                mesh.MarkDynamic();
                mesh.vertices = positions;
                mesh.subMeshCount = 2;
                root.AddComponent<MeshFilter>().sharedMesh = mesh;
                renderer = root.AddComponent<MeshRenderer>();
                renderer.enabled = false;
                renderer.shadowCastingMode = ShadowCastingMode.Off;
                renderer.receiveShadows = false;
                accumulation = shaders.CreateParticleMaterial(false);
                overlay = shaders.CreateParticleMaterial(true);
                renderer.sharedMaterials = new[] { accumulation, overlay };
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal void Clear()
        {
            left.Counts = right.Counts = default;
            if (renderer != null) renderer.enabled = false;
        }

        internal void Update(RuntimeSession runtime, ContentKind content, uint hand, TrailFrame frame,
            Camera camera, float speed, Color player)
        {
            var basis = Basis(camera, out var eye);
            Hand target = hand == RuntimeSession.Left ? left : right;
            target.Counts = runtime.Particles(content, hand, frame, basis, speed, SaberShaders.Rgba(player),
                target.Vertices, target.Indices);
            Upload(eye);
        }

        internal void Exhibit(RuntimeSession runtime, Camera camera)
        {
            var basis = Basis(camera, out var eye);
            left.Counts = runtime.Particles(ContentKind.Preview, RuntimeSession.Left, null, basis, 0, 0,
                left.Vertices, left.Indices);
            right.Counts = runtime.Particles(ContentKind.Preview, RuntimeSession.Right, null, basis, 0, 0,
                right.Vertices, right.Indices);
            Upload(eye);
        }

        private ParticleCamera Basis(Camera camera, out Vector3 eye)
        {
            Transform view = camera.transform, space = root.transform;
            eye = space.InverseTransformPoint(view.position);
            Quaternion rotation = Quaternion.Inverse(space.rotation) * view.rotation;
            Vector3 r = rotation * Vector3.right, u = rotation * Vector3.up, f = rotation * Vector3.forward;
            return new ParticleCamera
            {
                PositionX = eye.x, PositionY = eye.y, PositionZ = eye.z,
                RightX = r.x, RightY = r.y, RightZ = r.z,
                UpX = u.x, UpY = u.y, UpZ = u.z,
                ForwardX = f.x, ForwardY = f.y, ForwardZ = f.z,
            };
        }

        private void Upload(Vector3 eye)
        {
            int count = left.Total + right.Total;
            if (count == 0)
            {
                renderer.enabled = false;
                return;
            }
            int n = 0;
            left.Cursor = right.Cursor = 0;
            while (left.Cursor < left.Counts.Additive) Copy(left, n++, true);
            while (right.Cursor < right.Counts.Additive) Copy(right, n++, true);
            int firstAlpha = n;
            // Merge the two already sorted alpha runs without allocating a comparer.
            while (n < count)
                Copy(left.Distance(eye) >= right.Distance(eye) ? left : right, n++, false);

            mesh.vertices = positions;
            mesh.colors = colors;
            mesh.uv = uv;
            mesh.SetUVs(1, data);
            mesh.SetTriangles(triangles, 0, count * 6, 0, false);
            mesh.SetTriangles(triangles, firstAlpha * 6, (count - firstAlpha) * 6, 1, false);
            var bounds = new Bounds(positions[0], Vector3.zero);
            for (int i = 1; i < count * 4; i++) bounds.Encapsulate(positions[i]);
            mesh.bounds = bounds;
            renderer.enabled = true;
        }

        private void Copy(Hand hand, int slot, bool additive)
        {
            int source = hand.Cursor++;
            for (int i = 0; i < 4; i++)
            {
                int index = slot * 4 + i;
                ref var v = ref hand.Vertices[source * 4 + i];
                positions[index] = hand.Point(source * 4 + i);
                colors[index] = new Color(v.R, v.G, v.B, v.Intensity);
                uv[index] = new Vector2(v.U, v.V);
                data[index] = new Vector3(v.Bloom, v.Shape, additive ? 1f : 0f);
            }
            for (int i = 0; i < 6; i++)
                triangles[slot * 6 + i] = hand.Indices[source * 6 + i] + (slot - source) * 4;
        }

        public void Dispose()
        {
            Object.Destroy(root);
            Object.Destroy(mesh);
            Object.Destroy(accumulation);
            Object.Destroy(overlay);
        }
    }
}
