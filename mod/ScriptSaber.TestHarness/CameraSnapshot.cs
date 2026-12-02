using UnityEngine;

namespace ScriptSaber.TestHarness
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

        internal CameraSnapshot(Camera camera)
        {
            position = camera.transform.position;
            rotation = camera.transform.rotation;
            rect = camera.rect;
            worldToCamera = camera.worldToCameraMatrix;
            projection = camera.projectionMatrix;
        }

        internal Vector3 Position => position;
        internal Quaternion Rotation => rotation;
        internal Rect Rect => rect;

        /// <summary>Matches <see cref="Camera.WorldToViewportPoint"/>; only x and y are measured later.</summary>
        internal Vector3 WorldToViewportPoint(Vector3 point)
        {
            Vector3 view = worldToCamera.MultiplyPoint(point);
            Vector3 clip = projection.MultiplyPoint(view);
            return new Vector3(clip.x * 0.5f + 0.5f, clip.y * 0.5f + 0.5f, -view.z);
        }
    }
}
