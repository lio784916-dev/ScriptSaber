using System;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.Rendering;
using Object = UnityEngine.Object;

namespace ScriptSaber.Unity
{
    internal sealed class SaberPartVisual : IDisposable
    {
        private SaberPartVisual(string name, MeshKind kind, MeshRenderer renderer, Material material, Mesh mesh,
            MeshMaterial settings)
        {
            Name = name;
            Kind = kind;
            Renderer = renderer;
            Material = material;
            Mesh = mesh;
            Settings = settings;
        }

        internal string Name { get; }
        internal MeshKind Kind { get; }
        internal MeshRenderer Renderer { get; }
        internal Material Material { get; }
        internal Mesh Mesh { get; }
        internal MeshMaterial Settings { get; }

        internal static SaberPartVisual Create(GameObject root, string objectName, string name, MeshBuffer source,
            MeshMaterial settings, Color color, SaberShaders shaders)
        {
            var mesh = UnityMeshAdapter.Create(source);
            Material? material = null;
            GameObject? part = null;
            try
            {
                material = shaders.CreateSurfaceMaterial();
                material.name = $"{objectName} material";
                SaberShaders.Configure(material, settings);
                SaberShaders.SetBaseColor(material, color);
                part = new GameObject(objectName) { layer = root.layer };
                part.transform.SetParent(root.transform, false);
                part.AddComponent<MeshFilter>().sharedMesh = mesh;
                var renderer = part.AddComponent<MeshRenderer>();
                renderer.sharedMaterial = material;
                renderer.shadowCastingMode = ShadowCastingMode.Off;
                renderer.receiveShadows = false;
                return new SaberPartVisual(name, source.Info.Part, renderer, material, mesh, settings);
            }
            catch
            {
                Object.Destroy(part);
                Object.Destroy(material);
                Object.Destroy(mesh);
                throw;
            }
        }

        public void Dispose()
        {
            if (Renderer != null) Object.Destroy(Renderer.gameObject);
            Object.Destroy(Mesh);
            Object.Destroy(Material);
        }
    }
}
