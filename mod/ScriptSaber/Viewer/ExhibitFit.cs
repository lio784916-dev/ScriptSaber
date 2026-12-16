using System;
using ScriptSaber.Interop;

namespace ScriptSaber.Viewer
{
    internal static class ExhibitFit
    {
        internal static (float X, float Y, float Width, float Height) Frame(PreviewScene scene,
            float left, float top, float dx, float dy) =>
            (left + (scene.Left + scene.Right) * 0.5f * dx,
             top - (scene.Top + scene.Bottom) * 0.5f * dy,
             (scene.Right - scene.Left) * dx, (scene.Bottom - scene.Top) * dy);

        internal static float Scale(float width, float height, float halfWidth, float halfHeight, float zoom)
        {
            float extent = Math.Max(halfWidth / width, halfHeight / height);
            return extent > 0f ? 0.42f / extent * zoom : zoom;
        }

        // Sagitta at the outermost occupied tangent coordinate, limited to the panel arc.
        internal static float Inset(float radius, float halfWidth, float edgeArc)
        {
            if (radius <= 0f) return 0f;
            double edge = edgeArc / radius;
            double angle = Math.Min(edge, Math.Asin(Math.Min(1.0, halfWidth / radius)));
            return (float)(radius * (1.0 - Math.Cos(angle)));
        }
    }
}
