using UnityEngine;

namespace ScriptSaber.TestHarness.Observation.Probes
{
    /// <summary>
    /// Immutable copy of the capture camera's pose and projection, so deferred measurements use the
    /// values from the captured frame even after the camera moves to the next view.
    /// </summary>
    internal readonly struct CameraSnapshot
    {
        private readonly Vector3 position;
        private readonly Quaternion rotation;
        private readonly Rect rect;
        private readonly Matrix4x4 worldToCamera;
        private readonly Matrix4x4 projection;
        private readonly Matrix4x4 inverseProjection;

        internal CameraSnapshot(Camera camera)
        {
            position = camera.transform.position;
            rotation = camera.transform.rotation;
            rect = camera.rect;
            worldToCamera = camera.worldToCameraMatrix;
            projection = camera.projectionMatrix;
            inverseProjection = projection.inverse;
        }

        internal Vector3 Position => position;
        internal Quaternion Rotation => rotation;
        internal Rect Rect => rect;

        internal Vector3 ViewNormal(Vector3 worldNormal) => worldToCamera.MultiplyVector(worldNormal).normalized;

        internal Vector3 PixelDirection(int x, int y, int width, int height)
        {
            var clip = new Vector3(2f * ((x + 0.5f) / width - rect.x) / rect.width - 1f,
                2f * ((y + 0.5f) / height - rect.y) / rect.height - 1f, 0f);
            Vector3 view = inverseProjection.MultiplyPoint(clip);
            return rotation * new Vector3(view.x, view.y, -view.z).normalized;
        }

        /// <summary>Matches <see cref="Camera.WorldToViewportPoint"/>; only x and y are measured later.</summary>
        internal Vector3 WorldToViewportPoint(Vector3 point)
        {
            Vector3 view = worldToCamera.MultiplyPoint(point);
            Vector3 clip = projection.MultiplyPoint(view);
            return new Vector3(clip.x * 0.5f + 0.5f, clip.y * 0.5f + 0.5f, -view.z);
        }
    }
}
