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
        private Color color;
        private readonly List<Sample> samples = new List<Sample>();
        private readonly List<Vector3> positions = new List<Vector3>();
        private readonly List<Color> colors = new List<Color>();
        private readonly List<int> triangles = new List<int>();
        private readonly GameObject root;
        private readonly Mesh mesh;
        private readonly MeshRenderer renderer;
        private readonly Material material;

        internal SaberTrailVisual(TrailDefinition trail, Color playerColor, int layer)
        {
            definition = trail;
            BladeMaterial settings = trail.Material;
            bool usePlayerColor = settings.ColorSource == BladeColorSource.PlayerColor;
            Color baseColor = usePlayerColor
                ? playerColor
                : (Color)new Color32(settings.Red, settings.Green, settings.Blue, 255);
            emission = settings.Emission;
            color = SaberVisual.ApplyEmission(baseColor, emission, usePlayerColor);

            Shader shader = Shader.Find("Hidden/Internal-Colored");
            if (!shader || !shader.isSupported)
                shader = Shader.Find("Sprites/Default");
            if (!shader || !shader.isSupported)
                throw new InvalidOperationException("No supported shader for the saber trail is loaded.");

            material = new Material(shader) { name = $"{trail.Name} trail material" };
            material.SetInt("_SrcBlend", (int)BlendMode.One);
            material.SetInt("_DstBlend", (int)BlendMode.One);
            material.SetInt("_ZWrite", 0);
            material.SetInt("_Cull", (int)CullMode.Off);
            material.SetInt("_ZTest", (int)CompareFunction.LessEqual);
            material.SetColor("_Color", color);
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
        internal Color Color => color;

        internal void SetFrameColor(uint colorSrgb)
        {
            Color fixedColor = SaberSurfaceShader.ColorFromSrgb(colorSrgb);
            color = SaberVisual.ApplyEmission(fixedColor, emission, usePlayerColor: false);
            material.SetColor("_Color", color);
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
            triangles.Clear();
            if (samples.Count >= 2 && definition.Kind == TrailKind.Plane)
                BuildPlane(time);
            else if (samples.Count >= 2 && definition.Kind == TrailKind.Line)
                BuildLine(time, camera);
            mesh.Clear();
            if (positions.Count != 0)
            {
                mesh.SetVertices(positions);
                mesh.SetColors(colors);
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
                AddFadedColor(first.Time, time);
                AddFadedColor(first.Time, time);
                AddFadedColor(second.Time, time);
                AddFadedColor(second.Time, time);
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
                AddFadedColor(samples[index].Time, time);
                AddFadedColor(samples[index].Time, time);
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

        private void AddFadedColor(float sampleTime, float now)
        {
            float age = definition.Duration > 0f ? (sampleTime - (now - definition.Duration)) / definition.Duration : 1f;
            float intensity = Mathf.Clamp01(age) * definition.Opacity;
            colors.Add(new Color(intensity, intensity, intensity, intensity));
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
