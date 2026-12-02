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
        private const int MaximumSubdivisionDepth = 3;
        internal const int MaximumRenderSections = 1 + (MaximumSamples - 1) * (1 << MaximumSubdivisionDepth);
        private const float MaximumSampleGap = 0.1f;
        private const float MinimumAxisDot = -0.999f;
        private const float PixelToleranceSquared = 0.75f * 0.75f;
        private const float WorldToleranceSquared = 0.001f * 0.001f;
        private const string ObjectName = "ScriptSaber trail";

        private struct Sample
        {
            internal TrailPose Pose;
            internal bool StartsStrip;
        }

        /// <summary>
        /// A plane section spans <see cref="First"/> to <see cref="Second"/>. A line section keeps its
        /// center in both and its unit direction in <see cref="Direction"/>; Trail.shader adds the width.
        /// </summary>
        private readonly struct Section
        {
            internal readonly float Time;
            internal readonly Vector3 First;
            internal readonly Vector3 Second;
            internal readonly Vector3 Direction;

            internal Section(float time, Vector3 first, Vector3 second, Vector3 direction)
            {
                Time = time;
                First = first;
                Second = second;
                Direction = direction;
            }
        }

        private readonly struct View
        {
            private readonly Matrix4x4 viewProjection;
            private readonly Vector2 pixelScale;
            private readonly bool projectsToScreen;

            internal View(Camera? camera)
            {
                viewProjection = default;
                pixelScale = default;
                projectsToScreen = camera != null && camera.pixelWidth > 0 && camera.pixelHeight > 0;
                if (camera != null)
                {
                    viewProjection = camera.projectionMatrix * camera.worldToCameraMatrix;
                    pixelScale = new Vector2(camera.pixelWidth * 0.5f, camera.pixelHeight * 0.5f);
                }
            }

            private bool TryProject(Vector3 point, out Vector3 pixel)
            {
                Vector4 clip = viewProjection * new Vector4(point.x, point.y, point.z, 1f);
                if (clip.w <= 0f || clip.z < -clip.w || clip.z > clip.w)
                {
                    pixel = default;
                    return false;
                }

                pixel = new Vector3(clip.x * pixelScale.x / clip.w, clip.y * pixelScale.y / clip.w, 0f);
                return true;
            }

            internal bool ExceedsTolerance(Vector3 point, Vector3 first, Vector3 last)
            {
                if (projectsToScreen && TryProject(point, out Vector3 pixel)
                    && TryProject(first, out Vector3 firstPixel) && TryProject(last, out Vector3 lastPixel))
                {
                    return DistanceToSegmentSquared(pixel, firstPixel, lastPixel) > PixelToleranceSquared;
                }

                return DistanceToSegmentSquared(point, first, last) > WorldToleranceSquared;
            }

            private static float DistanceToSegmentSquared(Vector3 point, Vector3 first, Vector3 last)
            {
                Vector3 segment = last - first;
                float lengthSquared = segment.sqrMagnitude;
                float along = lengthSquared > 0f
                    ? Mathf.Clamp01(Vector3.Dot(point - first, segment) / lengthSquared)
                    : 0f;
                return (point - first - along * segment).sqrMagnitude;
            }
        }

        private readonly TrailDefinition definition;
        private readonly float emission;
        private readonly uint playerColorSrgb;
        private readonly bool alphaBlend;
        private readonly float[] gradientAges = new float[MaximumRenderSections];
        private readonly NativeMethods.TrailColorSample[] gradientSamples =
            new NativeMethods.TrailColorSample[MaximumRenderSections];
        private readonly NativeMethods.TrailGradientStop[] gradientStops =
            new NativeMethods.TrailGradientStop[4];
        private int gradientStopCount;
        private bool gradientMaterial;
        private Color color;
        private readonly List<Sample> samples = new List<Sample>();
        private readonly List<float> sectionTimes = new List<float>();
        private bool breakBeforeNextSample;
        private float now;
        private readonly List<Vector3> positions = new List<Vector3>();
        private readonly List<Vector4> tangents = new List<Vector4>();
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

            material = new Material(shaders.TrailShader()) { name = $"{trail.Name} trail material" };
            // Additive writes RGBA in one pass; alpha overlays RGB and adds Bloom alpha in the second pass.
            material.SetFloat("_DstBlend", (float)(alphaBlend ? BlendMode.OneMinusSrcAlpha : BlendMode.One));
            material.SetFloat("_ColorMask", (float)(alphaBlend
                ? ColorWriteMask.Red | ColorWriteMask.Green | ColorWriteMask.Blue
                : ColorWriteMask.All));
            material.SetFloat("_BloomMask", alphaBlend ? (float)ColorWriteMask.Alpha : 0f);
            material.SetColor("_Color", gradientStopCount == 0 ? SolidMaterialColor() : GradientMaterialColor());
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
        internal int RawSampleCount => samples.Count;
        internal int SampleCount => sectionTimes.Count;
        internal float SampleTime(int index) => sectionTimes[index];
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
            material.SetColor("_Color", SolidMaterialColor());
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

        private Color SolidMaterialColor()
        {
            Color value = color;
            // The alpha color pass uses vertex coverage. Its Bloom alpha comes from the mesh UV.
            if (alphaBlend)
                value.a = 1f;
            return value;
        }

        private Color GradientMaterialColor()
        {
            Color value = SaberVisual.ApplyEmission(Color.white, emission, usePlayerColor: false);
            value.a = 1f;
            return value;
        }

        private float Newness(float time)
        {
            return Mathf.Clamp01((time - (now - definition.Duration)) / definition.Duration);
        }

        private unsafe void SampleGradient()
        {
            for (int index = 0; index < sectionTimes.Count; index++)
                gradientAges[index] = 1f - Newness(sectionTimes[index]);

            UIntPtr sectionCount = new UIntPtr((uint)sectionTimes.Count);
            NativeMethods.Status status;
            UIntPtr count;
            fixed (NativeMethods.TrailGradientStop* stopPtr = gradientStops)
            fixed (float* agePtr = gradientAges)
            fixed (NativeMethods.TrailColorSample* samplePtr = gradientSamples)
            {
                status = NativeMethods.TrailColors(stopPtr, (uint)gradientStopCount,
                    agePtr, sectionCount, playerColorSrgb, emission, samplePtr, sectionCount, out count);
            }
            if (status != NativeMethods.Status.Ok || count != sectionCount)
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
            if (!visible)
                breakBeforeNextSample = true;
            if (root != null)
                root.SetActive(visible);
        }

        internal void Update(Vector3 bottom, Vector3 tip, float time, Camera? camera)
        {
            if (float.IsNaN(time) || float.IsInfinity(time))
            {
                breakBeforeNextSample = true;
                return;
            }

            if (time < now)
                samples.Clear();
            now = time;
            Vector3 axis = tip - bottom;
            if (Finite(bottom) && Finite(axis) && axis.sqrMagnitude > 1e-8f)
                Record(new TrailPose(time, bottom, axis.normalized));
            else
                breakBeforeNextSample = true;

            float oldest = now - definition.Duration;
            int expired = 0;
            // Keep the sample just before the cutoff so the fading tail ends at the cutoff.
            while (expired + 1 < samples.Count && samples[expired + 1].Pose.Time <= oldest)
                expired++;
            int remove = Math.Max(expired, samples.Count - MaximumSamples);
            if (remove > 0)
                samples.RemoveRange(0, remove);

            Rebuild(oldest, new View(camera));
        }

        private void Record(TrailPose pose)
        {
            bool startsStrip = breakBeforeNextSample;
            breakBeforeNextSample = false;
            int previousIndex = samples.Count - 1;
            if (previousIndex >= 0 && samples[previousIndex].Pose.Time == pose.Time)
            {
                startsStrip |= samples[previousIndex].StartsStrip;
                samples.RemoveAt(previousIndex);
                previousIndex--;
            }

            if (previousIndex >= 0)
            {
                TrailPose previous = samples[previousIndex].Pose;
                startsStrip |= pose.Time - previous.Time >= MaximumSampleGap
                    || Vector3.Dot(previous.Axis, pose.Axis) <= MinimumAxisDot;
            }

            samples.Add(new Sample { Pose = pose, StartsStrip = startsStrip });
        }

        private void Rebuild(float oldest, View view)
        {
            positions.Clear();
            tangents.Clear();
            colors.Clear();
            uvs.Clear();
            triangles.Clear();
            sectionTimes.Clear();
            BuildSections(oldest, view);
            mesh.Clear();
            if (sectionTimes.Count == 0)
                return;

            if (gradientStopCount > 0)
                SampleGradient();
            for (int index = 0; index < sectionTimes.Count; index++)
            {
                AddSampleColor(index);
                AddSampleColor(index);
            }

            mesh.SetVertices(positions);
            mesh.SetTangents(tangents);
            mesh.SetColors(colors);
            if (alphaBlend)
                mesh.SetUVs(0, uvs);
            mesh.SetTriangles(triangles, 0, true);
            if (definition.Kind == TrailKind.Line)
            {
                // The vertices sit on the center line; the shader moves them up to half the width away.
                Bounds bounds = mesh.bounds;
                bounds.Expand(definition.Width);
                mesh.bounds = bounds;
            }
        }

        private void BuildSections(float oldest, View view)
        {
            bool join = false;
            for (int index = 0; index < samples.Count - 1; index++)
            {
                TrailPose first = samples[index].Pose;
                Sample next = samples[index + 1];
                if (next.StartsStrip || next.Pose.Time <= oldest)
                {
                    join = false;
                    continue;
                }

                TrailPose? before = index > 0 && !samples[index].StartsStrip
                    ? samples[index - 1].Pose
                    : (TrailPose?)null;
                TrailPose? after = index + 2 < samples.Count && !samples[index + 2].StartsStrip
                    ? samples[index + 2].Pose
                    : (TrailPose?)null;
                var curve = new TrailCurve(before, first, next.Pose, after);
                float from = Mathf.Max(0f, (oldest - first.Time) / (next.Pose.Time - first.Time));
                if (!join)
                    AddSection(SectionAt(curve, from), join: false);
                Section start = LastSection();
                Section end = SectionAt(curve, 1f);
                Subdivide(curve, view, from, start, 1f, end, 0);
                join = true;
            }
        }

        private Section SectionAt(TrailCurve curve, float u)
        {
            TrailPose pose = curve.Evaluate(u);
            if (definition.Kind == TrailKind.Plane)
                return new Section(pose.Time, pose.PointAt(definition.Bottom), pose.PointAt(definition.Top),
                    Vector3.zero);

            Vector3 point = pose.PointAt(definition.Z);
            Vector3 direction = curve.DirectionAt(u, definition.Z);
            if (direction.sqrMagnitude <= 1e-10f)
                direction = pose.Axis;
            return new Section(pose.Time, point, point, direction.normalized);
        }

        private void Subdivide(TrailCurve curve, View view, float from, Section first,
            float to, Section last, int depth, Section? knownMiddle = null)
        {
            if (depth < MaximumSubdivisionDepth)
            {
                float halfway = (from + to) * 0.5f;
                Section middle = knownMiddle ?? SectionAt(curve, halfway);
                // Also sample the quarter points to catch inflections that pass through the chord midpoint.
                Section quarter = SectionAt(curve, (from + halfway) * 0.5f);
                Section threeQuarters = SectionAt(curve, (halfway + to) * 0.5f);
                if (NeedsSplit(first, last, middle, view) || NeedsSplit(first, last, quarter, view)
                    || NeedsSplit(first, last, threeQuarters, view))
                {
                    Subdivide(curve, view, from, first, halfway, middle, depth + 1, quarter);
                    Subdivide(curve, view, halfway, LastSection(), to, last, depth + 1, threeQuarters);
                    return;
                }
            }

            AddSection(last, join: true);
        }

        private bool NeedsSplit(Section first, Section last, Section sample, View view)
        {
            return view.ExceedsTolerance(sample.First, first.First, last.First)
                || (definition.Kind == TrailKind.Plane
                    && view.ExceedsTolerance(sample.Second, first.Second, last.Second));
        }

        private Section LastSection()
        {
            Vector4 tangent = tangents[tangents.Count - 1];
            return new Section(sectionTimes[sectionTimes.Count - 1],
                positions[positions.Count - 2], positions[positions.Count - 1],
                new Vector3(tangent.x, tangent.y, tangent.z));
        }

        private void AddSection(Section section, bool join)
        {
            int next = positions.Count;
            float halfWidth = definition.Kind == TrailKind.Line ? definition.Width * 0.5f : 0f;
            Vector3 direction = section.Direction;
            sectionTimes.Add(section.Time);
            positions.Add(section.First);
            positions.Add(section.Second);
            tangents.Add(new Vector4(direction.x, direction.y, direction.z, -halfWidth));
            tangents.Add(new Vector4(direction.x, direction.y, direction.z, halfWidth));
            if (join)
            {
                triangles.Add(next - 2);
                triangles.Add(next - 1);
                triangles.Add(next);
                triangles.Add(next);
                triangles.Add(next - 1);
                triangles.Add(next + 1);
            }
        }

        private void AddSampleColor(int index)
        {
            float newness = Newness(sectionTimes[index]);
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
