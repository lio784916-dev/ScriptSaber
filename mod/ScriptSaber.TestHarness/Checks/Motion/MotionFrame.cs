using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.TestHarness.Checks.Sabers;
using ScriptSaber.TestHarness.Checks.Surface;
using ScriptSaber.TestHarness.Checks.Trails;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using UnityEngine;

namespace ScriptSaber.TestHarness.Checks.Motion
{
    internal sealed class MotionFrame
    {
        internal MotionFrame(string image, string view, int sample, float phase, int frame,
            double unscaledFrameMilliseconds, double elapsedMilliseconds, double captureWorkMilliseconds,
            int width, int height, CameraSnapshot camera, MotionSaberObservation left, MotionSaberObservation right)
        {
            Image = image;
            View = view;
            Sample = sample;
            Phase = phase;
            Frame = frame;
            UnscaledFrameMilliseconds = unscaledFrameMilliseconds;
            ElapsedMilliseconds = elapsedMilliseconds;
            CaptureWorkMilliseconds = captureWorkMilliseconds;
            Width = width;
            Height = height;
            Camera = camera;
            Vector3 position = camera.Position;
            Quaternion rotation = camera.Rotation;
            CameraPositionWorld = new[] { position.x, position.y, position.z };
            CameraRotationWorld = new[] { rotation.x, rotation.y, rotation.z, rotation.w };
            LeftCapture = left;
            RightCapture = right;
        }

        public string Image { get; }
        public string View { get; }
        public int Sample { get; }
        public float Phase { get; }
        public int Frame { get; }
        public double UnscaledFrameMilliseconds { get; }
        public double ElapsedMilliseconds { get; }
        public double CaptureWorkMilliseconds { get; }
        public int Width { get; }
        public int Height { get; }
        public float[] CameraPositionWorld { get; }
        public float[] CameraRotationWorld { get; }
        public object Left => LeftCapture.ToJson();
        public object Right => RightCapture.ToJson();
        public object[]? SurfacePixels { get; internal set; }
        public float[]? SurfaceWinding { get; internal set; }
        public TrailOverlap[] TrailOverlapPixels { get; internal set; } = Array.Empty<TrailOverlap>();
        internal CameraSnapshot Camera { get; }
        internal MotionSaberObservation LeftCapture { get; }
        internal MotionSaberObservation RightCapture { get; }
        internal SaberObservation LeftSaber => LeftCapture.Trails.Saber;
        internal SaberObservation RightSaber => RightCapture.Trails.Saber;

        internal void AttachStripes()
        {
            var occluders = new List<Triangle>();
            int[] leftTriangles = PartSurfaceObservation.AppendTriangles(LeftCapture.Surfaces, occluders);
            int[] rightTriangles = PartSurfaceObservation.AppendTriangles(RightCapture.Surfaces, occluders);
            LeftCapture.AttachStripes(Camera, Width, Height, occluders, leftTriangles);
            RightCapture.AttachStripes(Camera, Width, Height, occluders, rightTriangles);
        }
    }

    internal sealed class MotionSaberObservation
    {
        internal MotionSaberObservation(SaberTrailObservation trails, PartSurfaceObservation[] surfaces)
        {
            Trails = trails;
            Surfaces = surfaces;
        }

        internal SaberTrailObservation Trails { get; }
        internal PartSurfaceObservation[] Surfaces { get; }

        internal void AttachStripes(CameraSnapshot camera, int width, int height, IReadOnlyList<Triangle> occluders,
            int[] firstTriangles)
        {
            for (int index = 0; index < Surfaces.Length; index++)
                Surfaces[index].AttachStripes(camera, width, height, occluders, firstTriangles[index]);
        }

        internal void MeasureDisplayPixels(Color32[] pixels, int width, int height)
        {
            foreach (PartSurfaceObservation part in Surfaces)
                part.MeasureDisplayPixels(pixels, width, height);
        }

        internal object ToJson() => Trails.ToJson(Surfaces.Select(part => part.ToJson()).ToArray());
    }
}
