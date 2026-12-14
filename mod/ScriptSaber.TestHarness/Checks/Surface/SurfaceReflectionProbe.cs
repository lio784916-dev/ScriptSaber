using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Checks.Surface
{
    internal sealed class SurfaceReflectionProbe
    {
        private const int Size = 256;
        private const string SurfaceShader = "ScriptSaber/Surface";
        private readonly Action<string, byte[]> write;

        internal const string MenuModel = "menu-model", MenuHandheld = "menu-handheld", Gameplay = "gameplay";
        private readonly string[] required;

        internal SurfaceReflectionProbe(Action<string, byte[]> write, bool includeMenu)
        {
            this.write = write;
            required = includeMenu ? new[] { MenuModel, MenuHandheld, Gameplay } : new[] { Gameplay };
        }

        internal Dictionary<string, Observation> Stages { get; } = new Dictionary<string, Observation>();

        internal void AddAssertions(Dictionary<string, bool> assertions)
        {
            assertions.Add("surfaceNotesReflectionBound", required.All(stage =>
                Stages.TryGetValue(stage, out var sample) && sample.NotesReflectionBound));
            assertions.Add("surfaceReflectionPattern", QualitySettings.activeColorSpace == ColorSpace.Linear
                && required.All(stage => Stages.TryGetValue(stage, out var sample) && sample.PatternVisible));
        }

        internal sealed class Observation
        {
            public string?[] Cubes { get; set; } = Array.Empty<string?>();
            public bool NotesReflectionBound { get; set; }
            public string? SamplePart { get; set; }
            public int Pixels { get; set; }
            public double MeanAbsoluteLuminanceDelta { get; set; }
            public double LuminanceDeltaStdDev { get; set; }
            public bool PatternVisible { get; set; }
            public string? WithCubeImage { get; set; }
            public string? HemisphereImage { get; set; }
        }

        internal static IEnumerable<MeshRenderer> GameplayRenderers(SaberManager sabers) =>
            new[] { sabers.leftSaber, sabers.rightSaber }.SelectMany(saber =>
                SaberFeature.GetGameplayBlade(saber)?.Parts.Select(part => part.Renderer) ?? Enumerable.Empty<MeshRenderer>());

        private static bool HasReflectionSlot(Material material) => material != null
            && material.shader.name == SurfaceShader && material.HasProperty(SaberShaders.ReflectionParams);

        internal sealed class Hemisphere : IDisposable
        {
            private readonly (Material Material, Texture Cube, Vector4 Params)[] bindings;

            internal Hemisphere(SaberManager sabers)
            {
                bindings = GameplayRenderers(sabers).Select(renderer => renderer.sharedMaterial).Distinct()
                    .Where(HasReflectionSlot)
                    .Select(material => (material, material.GetTexture(SaberShaders.ReflectionCube),
                        material.GetVector(SaberShaders.ReflectionParams))).ToArray();
                foreach (var binding in bindings)
                    RemoveReflection(binding.Material);
            }

            public void Dispose()
            {
                foreach (var binding in bindings)
                {
                    if (binding.Material == null) continue;
                    binding.Material.SetTexture(SaberShaders.ReflectionCube, binding.Cube);
                    binding.Material.SetVector(SaberShaders.ReflectionParams, binding.Params);
                }
            }
        }

        private static void RemoveReflection(Material material)
        {
            material.SetTexture(SaberShaders.ReflectionCube, null);
            material.SetVector(SaberShaders.ReflectionParams, Vector4.zero);
        }

        internal void Capture(string stage, IEnumerable<MeshRenderer> renderers)
        {
            var parts = renderers.Select(renderer => (Renderer: renderer, Material: renderer.sharedMaterial)).ToArray();
            bool UsesNotesReflection(Material material) => HasReflectionSlot(material)
                && material.GetTexture(SaberShaders.ReflectionCube) is Cubemap cube && cube.name == "NotesReflection"
                && material.GetVector(SaberShaders.ReflectionParams).y > 0f;

            var result = new Observation
            {
                Cubes = parts.Select(part => HasReflectionSlot(part.Material)
                    ? part.Material.GetTexture(SaberShaders.ReflectionCube)?.name : null).ToArray(),
                NotesReflectionBound = parts.Length > 0 && parts.All(part => UsesNotesReflection(part.Material)),
            };
            Stages.Add(stage, result);
            foreach (var part in parts)
            {
                if (!UsesNotesReflection(part.Material) || part.Material.IsKeywordEnabled("SS_UNLIT"))
                    continue;
                Vector4 optics = part.Material.GetVector("_Optics");
                if (optics.x < 0.9f || optics.y > 0.15f)
                    continue;
                result.SamplePart = part.Renderer.name;
                Compare(stage, result, part.Renderer.GetComponent<MeshFilter>().sharedMesh, part.Material);
                break;
            }
        }

        private void Compare(string stage, Observation result, Mesh mesh, Material original)
        {
            // Frame an actual part at a fixed pose. Both renders use the same geometry, material and camera.
            Vector3[] vertices = mesh.vertices;
            int[] triangles = mesh.triangles;
            Vector3 face = Vector3.zero;
            for (int i = 0; i < triangles.Length; i += 3)
            {
                Vector3 a = vertices[triangles[i]];
                Vector3 cross = Vector3.Cross(vertices[triangles[i + 1]] - a, vertices[triangles[i + 2]] - a);
                if (cross.sqrMagnitude > face.sqrMagnitude)
                    face = cross;
            }
            float diameter = mesh.bounds.size.magnitude;
            if (face == Vector3.zero || diameter <= 0f)
                return;

            var rotation = Quaternion.FromToRotation(face.normalized, Vector3.back);
            Matrix4x4 pose = Matrix4x4.TRS(-(rotation * mesh.bounds.center) / diameter,
                rotation, Vector3.one / diameter);
            var cameraObject = new GameObject("ScriptSaber Surface reflection check");
            var camera = cameraObject.AddComponent<Camera>();
            var material = new Material(original);
            var target = RenderTexture.GetTemporary(Size, Size, 24, RenderTextureFormat.ARGBFloat, RenderTextureReadWrite.Linear);
            var readback = new Texture2D(Size, Size, TextureFormat.RGBAFloat, false, true);
            var readbackTarget = RenderTextureReadback.SaveActive();
            using var commands = new CommandBuffer();
            try
            {
                camera.enabled = false;
                camera.cullingMask = 0;
                camera.stereoTargetEye = StereoTargetEyeMask.None;
                camera.renderingPath = RenderingPath.Forward;
                camera.clearFlags = CameraClearFlags.SolidColor;
                camera.backgroundColor = Color.clear;
                camera.allowHDR = true;
                camera.allowMSAA = false;
                camera.targetTexture = target;
                camera.fieldOfView = 46f;
                camera.transform.position = new Vector3(0f, 0f, -1.4f);
                camera.AddCommandBuffer(CameraEvent.AfterForwardOpaque, commands);
                // Use the Surface alpha output as an interior coverage mask in this isolated capture.
                material.SetFloat("_Bloom", 1f);
                Color[] withCube = Read();
                RemoveReflection(material);
                Color[] hemisphere = Read();

                double absolute = 0, mean = 0, squared = 0;
                for (int index = 0; index < withCube.Length; index++)
                {
                    if (withCube[index].a < 0.99f || hemisphere[index].a < 0.99f)
                        continue;
                    Color delta = withCube[index] - hemisphere[index];
                    double luminance = 0.2126 * delta.r + 0.7152 * delta.g + 0.0722 * delta.b;
                    absolute += Math.Abs(luminance);
                    double fromMean = luminance - mean;
                    mean += fromMean / ++result.Pixels;
                    squared += fromMean * (luminance - mean);
                }
                if (result.Pixels > 0)
                {
                    result.MeanAbsoluteLuminanceDelta = absolute / result.Pixels;
                    result.LuminanceDeltaStdDev = Math.Sqrt(Math.Max(0, squared / result.Pixels));
                    result.PatternVisible = result.Pixels >= 256 && result.MeanAbsoluteLuminanceDelta >= 0.01
                        && result.LuminanceDeltaStdDev >= 0.005;
                }
                result.WithCubeImage = WriteImage($"surface-reflection-{stage}-cube.png", withCube);
                result.HemisphereImage = WriteImage($"surface-reflection-{stage}-hemisphere.png", hemisphere);
            }
            finally
            {
                camera.RemoveCommandBuffer(CameraEvent.AfterForwardOpaque, commands);
                camera.targetTexture = null;
                readbackTarget.RestoreActive();
                RenderTexture.ReleaseTemporary(target);
                Object.Destroy(readback);
                Object.Destroy(material);
                Object.Destroy(cameraObject);
            }

            Color[] Read()
            {
                commands.Clear();
                commands.DrawMesh(mesh, pose, material, 0, 0);
                camera.Render();
                RenderTextureReadback.ReadPixels(target, readback, recalculateMipMaps: false);
                return readback.GetPixels();
            }
        }

        private string WriteImage(string name, Color[] linear)
        {
            var display = linear.Select(pixel => (Color32)pixel.gamma).ToArray();
            write(name, DisplayCapture.EncodeDisplayPng(display, Size, Size));
            return name;
        }
    }
}
