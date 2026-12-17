using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Rendering;
using UnityEngine;
using UnityEngine.Rendering;

internal static class ShaderBundleBuild
{
    internal sealed class ShaderSpec
    {
        internal readonly string ShaderName, ShaderPath, ShaderAddress;
        internal readonly string[] Passes;
        internal readonly string[][] Features;

        internal ShaderSpec(string name, string[] passes, params string[][] features)
        {
            ShaderName = "ScriptSaber/" + name;
            ShaderPath = "Assets/" + name + ".shader";
            ShaderAddress = "scriptsaber/" + name.ToLowerInvariant() + ".shader";
            Passes = passes;
            Features = features;
        }
    }

    internal static readonly ShaderSpec[] Shaders =
    {
        new ShaderSpec("Surface", new[] { "Surface" },
            new[] { "SS_COLOR_NOISE" }, new[] { "SS_NORMAL_NOISE", "SS_UNLIT" }),
        new ShaderSpec("Trail", new[] { "Color", "Bloom" }, new[] { "EXHIBIT_RIBBON" }),
        new ShaderSpec("Particle", new[] { "Particle" }),
        new ShaderSpec("Ui", new[] { "UI" }),
    };
    internal const string BundleName = "scriptsaber-shaders.bundle";

    public static void BuildWindows()
    {
        string[] args = Environment.GetCommandLineArgs();
        int outputArg = Array.IndexOf(args, "-scriptsaberOutput");
        if (outputArg < 0 || outputArg + 1 >= args.Length || !Directory.Exists(args[outputArg + 1]))
            throw new ArgumentException("Pass the existing bundle output directory using -scriptsaberOutput.");
        string output = args[outputArg + 1];
        int sourcesArg = Array.IndexOf(args, "-scriptsaberSources");
        if (sourcesArg < 0 || sourcesArg + 1 >= args.Length ||
            !new HashSet<string>(args[sourcesArg + 1].Split(',')).SetEquals(Shaders.Select(s => Path.GetFileName(s.ShaderPath))))
            throw new InvalidOperationException("Shader sources and bundle registry differ.");

        const BuildTarget target = BuildTarget.StandaloneWindows64;
        if (!BuildPipeline.IsBuildTargetSupported(BuildTargetGroup.Standalone, target))
            throw new InvalidOperationException("Unity is missing Windows Build Support (StandaloneWindows64).");
        if (SystemInfo.graphicsDeviceType != GraphicsDeviceType.Direct3D11)
            throw new InvalidOperationException("The shader build requires a Direct3D 11 Editor.");
        PlayerSettings.SetUseDefaultGraphicsAPIs(target, false);
        PlayerSettings.SetGraphicsAPIs(target, new[] { GraphicsDeviceType.Direct3D11 });
        // Retain the built-in stereo shader variant in this generated project.
        PlayerSettings.stereoRenderingPath = StereoRenderingPath.Instancing;
#pragma warning disable CS0618
        PlayerSettings.virtualRealitySupported = true;
#pragma warning restore CS0618

        var assetNames = new string[Shaders.Length];
        var assetAddresses = new string[Shaders.Length];
        for (int index = 0; index < Shaders.Length; index++)
        {
            ShaderSpec spec = Shaders[index];
            Shader shader = AssetDatabase.LoadAssetAtPath<Shader>(spec.ShaderPath);
            if (!shader || shader.name != spec.ShaderName)
                throw new InvalidOperationException("The project did not import " + spec.ShaderPath + " as " + spec.ShaderName + ".");
            AssertShaderCompiled(spec, shader);
            assetNames[index] = spec.ShaderPath;
            assetAddresses[index] = spec.ShaderAddress;
        }

        var build = new AssetBundleBuild
        {
            assetBundleName = BundleName,
            assetNames = assetNames,
            addressableNames = assetAddresses,
        };
        const BuildAssetBundleOptions options =
            BuildAssetBundleOptions.StrictMode | BuildAssetBundleOptions.ChunkBasedCompression
            | BuildAssetBundleOptions.ForceRebuildAssetBundle;
        AssetBundleManifest manifest = BuildPipeline.BuildAssetBundles(output, new[] { build }, options, target);
        if (!manifest)
            throw new InvalidOperationException("Unity could not build the ScriptSaber shader bundle.");
        ShaderVariants.AssertWindowsVariants();
        AssertBundle(output);

        Debug.Log("Verified ScriptSaber shader bundle (StandaloneWindows64, Direct3D11)");
    }

    private static void AssertBundle(string output)
    {
        AssetBundle built = AssetBundle.LoadFromFile(Path.Combine(output, BundleName));
        if (!built)
            throw new InvalidOperationException("Unity could not open the generated " + BundleName + ".");
        try
        {
            var assets = new HashSet<string>(built.GetAllAssetNames());
            if (assets.Count != Shaders.Length)
                throw new InvalidOperationException("The shader bundle did not expose exactly the expected assets.");
            foreach (ShaderSpec spec in Shaders)
            {
                Shader bundled = built.LoadAsset<Shader>(spec.ShaderAddress);
                if (!assets.Contains(spec.ShaderAddress) || !bundled
                    || bundled.name != spec.ShaderName || !bundled.isSupported
                    || bundled.passCount != spec.Passes.Length)
                {
                    throw new InvalidOperationException(
                        "The bundle did not expose the expected Direct3D 11 shader at " + spec.ShaderAddress + ".");
                }
            }
        }
        finally
        {
            built.Unload(true);
        }
    }

    private static void AssertShaderCompiled(ShaderSpec spec, Shader shader)
    {
        foreach (ShaderMessage message in ShaderUtil.GetShaderMessages(shader))
        {
            string diagnostic = $"{spec.ShaderName} {message.platform} {message.file}:{message.line}: {message.message} {message.messageDetails}";
            if (message.severity == ShaderCompilerMessageSeverity.Error)
                Debug.LogError(diagnostic);
            else
                Debug.LogWarning(diagnostic);
        }
        if (ShaderUtil.ShaderHasError(shader))
            throw new InvalidOperationException(spec.ShaderName + " has shader compile errors. See the Editor log.");
    }
}

internal sealed class ShaderVariants : IPreprocessShaders
{
    private static readonly HashSet<string> Found = new HashSet<string>();

    public int callbackOrder => int.MaxValue;

    public void OnProcessShader(Shader shader, ShaderSnippetData snippet, IList<ShaderCompilerData> variants)
    {
        var spec = Array.Find(ShaderBundleBuild.Shaders, s => s.ShaderName == shader.name);
        if (spec == null) return;
        foreach (ShaderCompilerData variant in variants)
        {
            if (variant.shaderCompilerPlatform != ShaderCompilerPlatform.D3D) continue;
            var keywords = variant.shaderKeywordSet;
            var active = spec.Features.SelectMany(group => group)
                .Where(name => keywords.IsEnabled(new ShaderKeyword(name)));
            bool stereo = keywords.IsEnabled(new ShaderKeyword("STEREO_INSTANCING_ON"));
            Found.Add(Key(spec, snippet.passName, snippet.shaderType, stereo, string.Join(" ", active)));
        }
    }

    private static string Key(ShaderBundleBuild.ShaderSpec spec, string pass, ShaderType stage, bool stereo, string features)
        => $"{spec.ShaderName} {pass} {stage} {(stereo ? "stereo" : "regular")} {features}";

    internal static void AssertWindowsVariants()
    {
        foreach (var spec in ShaderBundleBuild.Shaders)
        {
            IEnumerable<string> combinations = new[] { "" };
            foreach (var group in spec.Features)
                combinations = combinations.SelectMany(prefix => new[] { "" }.Concat(group)
                    .Select(name => (prefix + " " + name).Trim())).ToArray();

            foreach (var pass in spec.Passes)
            foreach (var stage in new[] { ShaderType.Vertex, ShaderType.Fragment })
            foreach (var stereo in new[] { false, true })
            foreach (var features in combinations)
            {
                var key = Key(spec, pass, stage, stereo, features);
                if (!Found.Contains(key))
                    throw new InvalidOperationException("Missing D3D11 shader variant: " + key);
            }
        }
    }
}
