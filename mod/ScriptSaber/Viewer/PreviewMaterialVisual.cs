using System;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.UI;
using Object = UnityEngine.Object;

namespace ScriptSaber.Viewer
{
    internal sealed class PreviewMaterialVisual : IDisposable
    {
        private readonly GameObject pane;
        private readonly Camera camera;
        private readonly GameObject cameraObject;
        private readonly CommandBuffer commands;
        private readonly RenderTexture texture;
        private readonly Mesh sphere, surface;
        private readonly Material shading, image;
        private readonly UnityMeshAdapter writer = new UnityMeshAdapter();
        private MeshBuffer? source;

        internal PreviewMaterialVisual(Transform parent, SaberShaders shaders)
        {
            try
            {
                commands = new CommandBuffer();
                commands.name = "ScriptSaber material sample";
                texture = new RenderTexture(512, 512, 24, RenderTextureFormat.ARGB32);
                sphere = new Mesh();
                sphere.name = "ScriptSaber material sphere";
                surface = new Mesh();
                surface.name = "ScriptSaber pane material";
                pane = new GameObject(surface.name);
                pane.layer = parent.gameObject.layer;
                pane.transform.SetParent(parent, false);
                pane.AddComponent<MeshFilter>().sharedMesh = surface;
                var renderer = pane.AddComponent<MeshRenderer>();
                renderer.shadowCastingMode = ShadowCastingMode.Off;
                renderer.receiveShadows = false;
                image = new Material(Graphic.defaultGraphicMaterial);
                image.renderQueue = 3900;
                image.mainTexture = texture;
                renderer.sharedMaterial = image;

                shading = shaders.CreateSurfaceMaterial();
                cameraObject = new GameObject("ScriptSaber material camera");
                cameraObject.transform.SetParent(parent, false);
                camera = cameraObject.AddComponent<Camera>();
                camera.enabled = false;
                camera.stereoTargetEye = StereoTargetEyeMask.None;
                camera.cullingMask = 0;
                camera.renderingPath = RenderingPath.Forward;
                camera.clearFlags = CameraClearFlags.SolidColor;
                camera.backgroundColor = Color.clear;
                camera.allowHDR = false;
                camera.allowMSAA = false;
                camera.targetTexture = texture;
                camera.aspect = 1f;
                camera.AddCommandBuffer(CameraEvent.AfterForwardOpaque, commands);
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal void Draw(RuntimeSession runtime, PreviewScene scene, ViewerSurface curve, Rect rect, Vector2 logicalSize)
        {
            source = runtime.PreviewMesh(0, source);
            writer.Populate(sphere, source);
            MeshMaterial material = runtime.PreviewMaterial(0);
            SaberShaders.Configure(shading, material);
            SaberShaders.SetBaseColor(shading, SaberShaders.ColorFromSrgb(material.Color));
            // The pane uses alpha as coverage for the rendered sample.
            shading.SetFloat("_Bloom", 1f);

            var eye = new Vector3(scene.EyeXM, scene.EyeYM, scene.EyeZM);
            var target = new Vector3(scene.TargetXM, scene.TargetYM, scene.TargetZM);
            var rotation = Quaternion.LookRotation(target - eye, new Vector3(scene.UpX, scene.UpY, scene.UpZ));
            camera.transform.SetPositionAndRotation(eye, rotation);
            camera.fieldOfView = scene.Fov * Mathf.Rad2Deg;
            camera.nearClipPlane = scene.NearM;
            camera.farClipPlane = scene.FarM;
            commands.Clear();
            commands.DrawMesh(sphere, Matrix4x4.identity, shading);
            camera.Render();

            float xScale = rect.width / logicalSize.x, yScale = rect.height / logicalSize.y;
            float x = rect.xMin + (scene.Left + scene.Right) * 0.5f * xScale;
            float y = rect.yMax - (scene.Top + scene.Bottom) * 0.5f * yScale;
            float size = Mathf.Min((scene.Right - scene.Left) * xScale, (scene.Bottom - scene.Top) * yScale);
            int strips = Mathf.Max(1, Mathf.CeilToInt(size / 4f));
            var vertices = new Vector3[2 * (strips + 1)];
            var uv = new Vector2[vertices.Length];
            var colors = new Color32[vertices.Length];
            var indices = new int[6 * strips];
            for (int i = 0; i <= strips; i++)
            {
                float t = (float)i / strips, px = x + size * (t - 0.5f);
                int j = 2 * i;
                vertices[j] = curve.Bend(px, y - size * 0.5f) - Vector3.forward * 0.1f;
                vertices[j + 1] = curve.Bend(px, y + size * 0.5f) - Vector3.forward * 0.1f;
                uv[j] = new Vector2(t, 0f);
                uv[j + 1] = new Vector2(t, 1f);
                colors[j] = colors[j + 1] = new Color32(255, 255, 255, 255);
                if (i == strips) break;
                int k = 6 * i;
                indices[k] = j;
                indices[k + 1] = j + 1;
                indices[k + 2] = j + 2;
                indices[k + 3] = j + 2;
                indices[k + 4] = j + 1;
                indices[k + 5] = j + 3;
            }
            surface.Clear();
            surface.vertices = vertices;
            surface.uv = uv;
            surface.colors32 = colors;
            surface.triangles = indices;
            pane.SetActive(true);
        }

        internal void Hide() => pane.SetActive(false);

        public void Dispose()
        {
            if (camera != null)
            {
                camera.RemoveCommandBuffer(CameraEvent.AfterForwardOpaque, commands);
                camera.targetTexture = null;
            }
            Object.Destroy(cameraObject);
            commands?.Dispose();
            if (texture != null) texture.Release();
            Object.Destroy(texture);
            Object.Destroy(shading);
            Object.Destroy(sphere);
            Object.Destroy(surface);
            Object.Destroy(image);
            Object.Destroy(pane);
        }
    }
}
