using System;
using System.Collections.Generic;
using System.Linq;
using ScriptSaber.Sabers;
using ScriptSaber.TestHarness.Observation;
using ScriptSaber.TestHarness.Observation.Probes;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.SceneManagement;
using Object = UnityEngine.Object;

namespace ScriptSaber.TestHarness.Checks.Surface
{
    internal sealed class ReflectionProbeCheck
    {
        private const int MaterialLimit = 50;
        private const int GameCubeLimit = 5;
        private static readonly string[] GlobalNames =
        {
            "_EnvironmentReflectionCube", "_ReflectionTex", "_ReflectionCube", "_Cube", "_Cubemap",
            "unity_SpecCube0", "unity_SpecCube1",
        };

        private readonly Action<string, byte[]> write;
        private readonly List<string> images = new List<string>();

        internal ReflectionProbeCheck(Action<string, byte[]> write) => this.write = write;

        public object? Menu { get; private set; }
        public object? Gameplay { get; private set; }
        internal IEnumerable<string> Images => images;

        internal void Capture(SaberManager? sabers)
        {
            string stage = sabers == null ? "menu" : "gameplay";
            int frame = Time.frameCount;
            var custom = RenderSettings.customReflectionTexture;
            var fallback = ReflectionProbe.defaultTexture;
            var settings = new
            {
                defaultReflectionMode = RenderSettings.defaultReflectionMode.ToString(),
                customReflection = Describe(custom),
                defaultTexture = Describe(fallback),
                reflectionIntensity = RenderSettings.reflectionIntensity,
                ambientMode = RenderSettings.ambientMode.ToString(),
                ambientSkyColor = UnityValues.Rgba(RenderSettings.ambientSkyColor),
                ambientEquatorColor = UnityValues.Rgba(RenderSettings.ambientEquatorColor),
                ambientGroundColor = UnityValues.Rgba(RenderSettings.ambientGroundColor),
                ambientIntensity = RenderSettings.ambientIntensity,
            };

            var cubes = new List<Texture?> { custom, fallback };
            var probes = Resources.FindObjectsOfTypeAll<ReflectionProbe>()
                .Where(probe => probe.gameObject.scene.IsValid() && probe.gameObject.scene.isLoaded)
                .OrderBy(probe => probe.gameObject.scene.name, StringComparer.Ordinal)
                .ThenBy(probe => probe.name, StringComparer.Ordinal)
                .Select(probe =>
                {
                    var texture = probe.texture;
                    var baked = probe.bakedTexture;
                    var customBaked = probe.customBakedTexture;
                    cubes.AddRange(new[] { texture, baked, customBaked });
                    Bounds bounds = probe.bounds;
                    return new
                    {
                        probe.name,
                        instanceId = probe.GetInstanceID(),
                        scene = probe.gameObject.scene.name,
                        active = probe.isActiveAndEnabled,
                        mode = probe.mode.ToString(),
                        refreshMode = probe.refreshMode.ToString(),
                        texture = Describe(texture),
                        textureHdrDecode = Components(probe.textureHDRDecodeValues),
                        bakedTexture = Describe(baked),
                        customBakedTexture = Describe(customBaked),
                        bounds = new { center = UnityValues.Components(bounds.center), size = UnityValues.Components(bounds.size) },
                        probe.importance,
                        probe.intensity,
                    };
                }).ToArray();

            var renderers = DescribeSaberRenderers(sabers).ToArray();
            var materialCubes = FindMaterialCubes();
            var globals = GlobalNames.Concat(materialCubes.Select(cube => cube.PropertyName).OrderBy(name => name, StringComparer.Ordinal))
                .Distinct(StringComparer.Ordinal)
                .Select(name => (name, texture: Shader.GetGlobalTexture(name)))
                .ToArray();
            var knownCubes = new HashSet<Texture>(cubes.OfType<Texture>());
            cubes.AddRange(globals.Select(global => global.texture).Concat(materialCubes.Select(cube => cube.Texture))
                .OfType<Texture>().Where(IsCube).Distinct().Where(texture => !knownCubes.Contains(texture)).Take(GameCubeLimit));

            var samples = cubes.OfType<Texture>().Where(IsCube).Distinct()
                .Select((cube, index) => new
                {
                    texture = Describe(cube),
                    mips = CubeFaceReadback.Measure(cube, $"reflection-{stage}-{index + 1}", WriteImage),
                }).ToArray();
            var snapshot = new
            {
                scene = SceneManager.GetActiveScene().name,
                frame,
                activeColorSpace = QualitySettings.activeColorSpace.ToString(),
                renderSettings = settings,
                reflectionProbes = probes,
                saberRenderers = renderers,
                materialCubeProperties = materialCubes.Take(MaterialLimit).Select(cube => new
                {
                    cube.PropertyName,
                    cube.Shaders,
                    texture = Describe(cube.Texture),
                }).ToArray(),
                globalTextures = globals.Select(global => new
                {
                    global.name,
                    present = global.texture != null,
                    texture = Describe(global.texture),
                }).ToArray(),
                cubemaps = samples,
            };
            if (sabers == null)
                Menu = snapshot;
            else
                Gameplay = snapshot;
        }

        private void WriteImage(string name, byte[] bytes)
        {
            write(name, bytes);
            images.Add(name);
        }

        private static IEnumerable<object> DescribeSaberRenderers(SaberManager? sabers)
        {
            if (sabers == null)
            {
                foreach (var renderer in Object.FindObjectsOfType<MeshRenderer>(true).Where(SaberVisual.IsReplacementRenderer))
                    yield return DescribeRenderer(renderer, null, null);
                yield break;
            }

            foreach (var saber in new[] { sabers.leftSaber, sabers.rightSaber })
            {
                var visual = SaberFeature.GetGameplayBlade(saber);
                if (visual == null)
                    continue;
                string hand = saber == sabers.leftSaber ? "left" : "right";
                foreach (var part in visual.Parts)
                    yield return DescribeRenderer(part.Renderer, hand, part.Name);
            }
        }

        private static object DescribeRenderer(Renderer renderer, string? hand, string? part)
        {
            var closest = new List<ReflectionProbeBlendInfo>();
            renderer.GetClosestReflectionProbes(closest);
            return new
            {
                hand,
                part,
                renderer.name,
                instanceId = renderer.GetInstanceID(),
                reflectionProbeUsage = renderer.reflectionProbeUsage.ToString(),
                closestReflectionProbes = closest.Select(info => new
                {
                    name = info.probe == null ? null : info.probe.name,
                    instanceId = info.probe == null ? (int?)null : info.probe.GetInstanceID(),
                    info.weight,
                }).ToArray(),
            };
        }

        private static MaterialCube[] FindMaterialCubes()
        {
            var properties = new Dictionary<(string Name, int TextureId), MaterialCube>();
            var cubePropertiesByShader = new Dictionary<Shader, string[]>();
            foreach (var material in Resources.FindObjectsOfTypeAll<Material>())
            {
                Shader shader = material.shader;
                if (shader == null)
                    continue;
                if (!cubePropertiesByShader.TryGetValue(shader, out string[] names))
                {
                    names = Enumerable.Range(0, shader.GetPropertyCount())
                        .Where(index => shader.GetPropertyType(index) == ShaderPropertyType.Texture
                            && shader.GetPropertyTextureDimension(index) == TextureDimension.Cube)
                        .Select(shader.GetPropertyName).ToArray();
                    cubePropertiesByShader.Add(shader, names);
                }
                foreach (string name in names)
                {
                    Texture? texture = material.GetTexture(name);
                    var key = (name, texture == null ? 0 : texture.GetInstanceID());
                    if (!properties.TryGetValue(key, out MaterialCube cube))
                        properties.Add(key, cube = new MaterialCube(name, texture));
                    cube.Shaders.Add(shader.name);
                }
            }

            return properties.Values.OrderByDescending(cube => cube.Texture != null && IsCube(cube.Texture))
                .ThenByDescending(cube => cube.Texture == null ? 0 : cube.Texture.width)
                .ThenBy(cube => cube.PropertyName, StringComparer.Ordinal)
                .ThenBy(cube => cube.Texture == null ? null : cube.Texture.name, StringComparer.Ordinal).ToArray();
        }

        private static bool IsCube(Texture texture) => texture != null && texture.dimension == TextureDimension.Cube;

        private static float[] Components(Vector4 value) => new[] { value.x, value.y, value.z, value.w };

        private static object? Describe(Texture? texture) => texture == null ? null : new
        {
            texture.name,
            instanceId = texture.GetInstanceID(),
            texture.width,
            texture.height,
            mipCount = texture.mipmapCount,
            format = texture.graphicsFormat.ToString(),
            dimension = texture.dimension.ToString(),
        };

        private sealed class MaterialCube
        {
            internal MaterialCube(string propertyName, Texture? texture)
            {
                PropertyName = propertyName;
                Texture = texture;
            }

            internal string PropertyName { get; }
            internal Texture? Texture { get; }
            internal SortedSet<string> Shaders { get; } = new SortedSet<string>(StringComparer.Ordinal);
        }
    }
}
