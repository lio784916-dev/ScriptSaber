using System;
using System.Collections.Generic;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber
{
    internal sealed class SaberTrailVisual : IDisposable
    {
        private const int MaximumSamples = 240;
        private const string ObjectName = "ScriptSaber trail";

        private struct Sample
        {
            internal float Time;
            internal Vector3 Bottom;
            internal Vector3 Tip;
        }

        private readonly TrailDefinition definition;
        private readonly float emission;
        private readonly uint playerColorSrgb;
        private readonly bool alphaBlend;
        private readonly float[] gradientAges = new float[MaximumSamples];
        private readonly NativeMethods.TrailColorSample[] gradientSamples =
            new NativeMethods.TrailColorSample[MaximumSamples];
        private readonly NativeMethods.TrailGradientStop[] gradientStops =
            new NativeMethods.TrailGradientStop[4];
        private int gradientStopCount;
        private bool gradientMaterial;
        private Color color;
        private readonly List<Sample> samples = new List<Sample>();
        private float now;
        private readonly List<Vector3> positions = new List<Vector3>();
        private readonly List<Color> colors = new List<Color>();
        private readonly List<Vector2> uvs = new List<Vector2>();
        private readonly List<int> triangles = new List<int>();
        private readonly GameObject root;
        private readonly Mesh mesh;
        private readonly MeshRenderer renderer;
        private readonly Material material;

        internal SaberTrailVisual(TrailDefinition trail, Color playerColor, int layer, SaberShaders shaders)
        {
            definition = trail;
            alphaBlend = trail.Blend == TrailBlend.Alpha;
            BladeMaterial settings = trail.Material;
            bool usePlayerColor = settings.ColorSource == BladeColorSource.PlayerColor;
            Color baseColor = usePlayerColor
                ? playerColor
                : (Color)new Color32(settings.Red, settings.Green, settings.Blue, 255);
            emission = settings.Emission;
            Color32 playerBytes = playerColor;
            playerColorSrgb = ((uint)playerBytes.r << 16) | ((uint)playerBytes.g << 8) | playerBytes.b;
            IReadOnlyList<TrailStop>? staticGradient = trail.Gradient;
            if (staticGradient != null && staticGradient.Count >= 2 && staticGradient.Count <= 4)
            {
                for (int index = 0; index < staticGradient.Count; index++)
                    gradientStops[index] = ToNativeStop(staticGradient[index]);
                gradientStopCount = staticGradient.Count;
            }
            gradientMaterial = gradientStopCount > 0;
            color = SaberVisual.ApplyEmission(baseColor, emission, usePlayerColor);

            Shader shader;
            if (alphaBlend)
            {
                shader = shaders.TrailShader();
            }
            else
            {
                shader = Shader.Find("Hidden/Internal-Colored");
                if (!shader || !shader.isSupported)
                    shader = Shader.Find("Sprites/Default");
                if (!shader || !shader.isSupported)
                    throw new InvalidOperationException("No supported shader for the saber trail is loaded.");
            }

            material = new Material(shader) { name = $"{trail.Name} trail material" };
            if (!alphaBlend)
            {
                material.SetInt("_SrcBlend", (int)BlendMode.One);
                material.SetInt("_DstBlend", (int)BlendMode.One);
            }
            material.SetInt("_ZWrite", 0);
            material.SetInt("_Cull", (int)CullMode.Off);
            material.SetInt("_ZTest", (int)CompareFunction.LessEqual);
            material.SetColor("_Color", gradientStopCount == 0 ? color : GradientMaterialColor());
            material.renderQueue = (int)RenderQueue.Transparent;

            mesh = new Mesh { name = $"ScriptSaber trail {trail.Name}" };
            mesh.MarkDynamic();
            root = new GameObject($"{ObjectName} {trail.Name}") { layer = layer };
            root.SetActive(false);
            try
            {
                var filter = root.AddComponent<MeshFilter>();
                filter.sharedMesh = mesh;
                renderer = root.AddComponent<MeshRenderer>();
                renderer.sharedMaterial = material;
                renderer.shadowCastingMode = ShadowCastingMode.Off;
                renderer.receiveShadows = false;
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal TrailDefinition Definition => definition;
        internal Mesh Mesh => mesh;
        internal MeshRenderer Renderer => renderer;
        internal Material Material => material;
        internal int SampleCount => samples.Count;
        internal float SampleTime(int index) => samples[index].Time;
        internal float Now => now;
        internal Color Color => color;

        internal void SetSortingOrder(int order)
        {
            if (renderer != null)
                renderer.sortingOrder = order;
        }

        internal float DistanceSquaredTo(Vector3 point)
        {
            if (renderer == null || mesh == null || mesh.vertexCount == 0)
                return float.PositiveInfinity;
            return (mesh.bounds.center - point).sqrMagnitude;
        }

        internal void SetFrameColor(uint colorSrgb)
        {
            gradientStopCount = 0;
            gradientMaterial = false;
            Color fixedColor = SaberShaders.ColorFromSrgb(colorSrgb);
            color = SaberVisual.ApplyEmission(fixedColor, emission, usePlayerColor: false);
            material.SetColor("_Color", color);
        }

        internal void SetFrameGradient(FrameUpdate update)
        {
            int count = (int)update.StopCount;
            for (int index = 0; index < count; index++)
            {
                uint color = index switch
                {
                    0 => update.Color0,
                    1 => update.Color1,
                    2 => update.Color2,
                    _ => update.Color3,
                };
                float position = index switch
                {
                    0 => update.Position0,
                    1 => update.Position1,
                    2 => update.Position2,
                    _ => update.Position3,
                };
                if (color > 0x01000000
                    || (color > 0x00FFFFFF && color != 0x01000000)
                    || !(position >= 0f && position <= 1f))
                    throw new InvalidOperationException("Native EvaluateFrame returned an invalid trail gradient.");
                gradientStops[index] = new NativeMethods.TrailGradientStop
                {
                    Position = position,
                    ColorSrgb = color,
                };
            }
            gradientStopCount = count;
            if (!gradientMaterial)
            {
                gradientMaterial = true;
                material.SetColor("_Color", GradientMaterialColor());
            }
        }

        private Color GradientMaterialColor()
        {
            Color value = SaberVisual.ApplyEmission(Color.white, emission, usePlayerColor: false);
            value.a = 1f;
            return value;
        }

        private unsafe void SampleGradient(float now)
        {
            for (int index = 0; index < samples.Count; index++)
            {
                float newness = definition.Duration > 0f
                    ? Mathf.Clamp01((samples[index].Time - (now - definition.Duration)) / definition.Duration)
                    : 1f;
                gradientAges[index] = 1f - newness;
            }
            NativeMethods.Status status;
            UIntPtr count;
            fixed (NativeMethods.TrailGradientStop* stopPtr = gradientStops)
            fixed (float* agePtr = gradientAges)
            fixed (NativeMethods.TrailColorSample* samplePtr = gradientSamples)
            {
                status = NativeMethods.TrailColors(stopPtr, (uint)gradientStopCount,
                    agePtr, new UIntPtr((uint)samples.Count), playerColorSrgb, emission,
                    samplePtr, new UIntPtr((uint)samples.Count), out count);
            }
            if (status != NativeMethods.Status.Ok || count != new UIntPtr((uint)samples.Count))
                throw new InvalidOperationException($"Native TrailColors returned an unexpected result: {status}.");
        }

        private static NativeMethods.TrailGradientStop ToNativeStop(TrailStop stop)
        {
            uint colorSrgb = stop.ColorSource == BladeColorSource.PlayerColor
                ? 0x01000000
                : ((uint)stop.Red << 16) | ((uint)stop.Green << 8) | stop.Blue;
            return new NativeMethods.TrailGradientStop
            {
                Position = stop.Position,
                ColorSrgb = colorSrgb,
            };
        }

        internal void SetVisible(bool visible)
        {
            if (root != null)
                root.SetActive(visible);
        }

        internal void Update(Vector3 bottom, Vector3 tip, float time, Camera? camera)
        {
            if (!Finite(bottom) || !Finite(tip) || (tip - bottom).sqrMagnitude <= 1e-8f)
                return;

            now = time;
            samples.Add(new Sample { Time = time, Bottom = bottom, Tip = tip });
            float oldest = time - definition.Duration;
            int expired = 0;
            while (expired < samples.Count && samples[expired].Time < oldest)
                expired++;
            if (expired > 0)
                samples.RemoveRange(0, expired);
            if (samples.Count > MaximumSamples)
                samples.RemoveRange(0, samples.Count - MaximumSamples);

            Rebuild(time, camera);
        }

        private void Rebuild(float time, Camera? camera)
        {
            positions.Clear();
            colors.Clear();
            uvs.Clear();
            triangles.Clear();
            if (gradientStopCount > 0)
                SampleGradient(time);
            if (samples.Count >= 2 && definition.Kind == TrailKind.Plane)
                BuildPlane(time);
            else if (samples.Count >= 2 && definition.Kind == TrailKind.Line)
                BuildLine(time, camera);
            mesh.Clear();
            if (positions.Count != 0)
            {
                mesh.SetVertices(positions);
                mesh.SetColors(colors);
                if (alphaBlend)
                    mesh.SetUVs(0, uvs);
                mesh.SetTriangles(triangles, 0, true);
                mesh.RecalculateBounds();
            }
        }

        private void BuildPlane(float time)
        {
            for (int index = 0; index < samples.Count - 1; index++)
            {
                Sample first = samples[index];
                Sample second = samples[index + 1];
                int baseIndex = positions.Count;
                positions.Add(PointAt(first, definition.Bottom));
                positions.Add(PointAt(first, definition.Top));
                positions.Add(PointAt(second, definition.Bottom));
                positions.Add(PointAt(second, definition.Top));
                AddSampleColor(first, index, time);
                AddSampleColor(first, index, time);
                AddSampleColor(second, index + 1, time);
                AddSampleColor(second, index + 1, time);
                triangles.Add(baseIndex);
                triangles.Add(baseIndex + 1);
                triangles.Add(baseIndex + 2);
                triangles.Add(baseIndex + 2);
                triangles.Add(baseIndex + 1);
                triangles.Add(baseIndex + 3);
            }
        }

        private void BuildLine(float time, Camera? camera)
        {
            Vector3 eye = camera != null ? camera.transform.position : Vector3.zero;
            float halfWidth = definition.Width * 0.5f;
            for (int index = 0; index < samples.Count; index++)
            {
                Vector3 point = PointAt(samples[index], definition.Z);
                Vector3 before = index > 0 ? PointAt(samples[index - 1], definition.Z) : point;
                Vector3 after = index < samples.Count - 1 ? PointAt(samples[index + 1], definition.Z) : point;
                Vector3 direction = after - before;
                if (direction.sqrMagnitude <= 1e-10f)
                    direction = samples[index].Tip - samples[index].Bottom;
                Vector3 side = Vector3.Cross(direction, eye - point);
                if (side.sqrMagnitude <= 1e-10f)
                    side = Vector3.Cross(direction, Vector3.up);
                if (side.sqrMagnitude <= 1e-10f)
                    side = Vector3.right;
                side = side.normalized * halfWidth;
                positions.Add(point - side);
                positions.Add(point + side);
                AddSampleColor(samples[index], index, time);
                AddSampleColor(samples[index], index, time);
            }
            for (int index = 0; index < samples.Count - 1; index++)
            {
                int baseIndex = index * 2;
                triangles.Add(baseIndex);
                triangles.Add(baseIndex + 1);
                triangles.Add(baseIndex + 2);
                triangles.Add(baseIndex + 2);
                triangles.Add(baseIndex + 1);
                triangles.Add(baseIndex + 3);
            }
        }

        private void AddSampleColor(Sample sample, int index, float now)
        {
            float newness = definition.Duration > 0f
                ? Mathf.Clamp01((sample.Time - (now - definition.Duration)) / definition.Duration)
                : 1f;
            float intensity = newness * definition.Opacity;
            if (gradientStopCount == 0)
            {
                colors.Add(new Color(intensity, intensity, intensity, intensity));
                if (alphaBlend)
                    uvs.Add(new Vector2(color.a, 0f));
                return;
            }
            NativeMethods.TrailColorSample sampled = gradientSamples[index];
            Color value = SaberShaders.ColorFromSrgb(sampled.ColorSrgb).linear;
            value.r *= intensity;
            value.g *= intensity;
            value.b *= intensity;
            if (alphaBlend)
            {
                value.a = intensity;
                uvs.Add(new Vector2(sampled.BloomAlpha, 0f));
            }
            else
            {
                value.a = sampled.BloomAlpha * intensity;
            }
            colors.Add(value);
        }

        private static Vector3 PointAt(Sample sample, float z)
        {
            Vector3 axis = sample.Tip - sample.Bottom;
            float length = axis.magnitude;
            return length > 1e-6f ? sample.Bottom + axis * (z / length) : sample.Bottom;
        }

        private static bool Finite(Vector3 value) => !float.IsNaN(value.x) && !float.IsInfinity(value.x)
            && !float.IsNaN(value.y) && !float.IsInfinity(value.y)
            && !float.IsNaN(value.z) && !float.IsInfinity(value.z);

        public void Dispose()
        {
            Object.Destroy(root);
            Object.Destroy(mesh);
            Object.Destroy(material);
        }
    }
}
