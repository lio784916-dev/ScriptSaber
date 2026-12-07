using System;
using System.Collections.Generic;
using System.IO;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Rendering;
using UnityEngine;
using UnityEngine.Rendering;

internal static class ShaderBundleBuild
{
    internal sealed class ShaderSpec
    {
        internal string ShaderName;
        internal string ShaderPath;
        internal string ShaderAddress;
        internal int PassCount;
    }

    internal static readonly ShaderSpec Surface = new ShaderSpec
    {
        ShaderName = "ScriptSaber/Surface",
        ShaderPath = "Assets/Surface.shader",
        ShaderAddress = "scriptsaber/surface.shader",
        PassCount = 1,
    };

    internal static readonly ShaderSpec Trail = new ShaderSpec
    {
        ShaderName = "ScriptSaber/Trail",
        ShaderPath = "Assets/Trail.shader",
        ShaderAddress = "scriptsaber/trail.shader",
        PassCount = 2,
    };

    internal static readonly ShaderSpec Ui = new ShaderSpec
    {
        ShaderName = "ScriptSaber/Ui",
        ShaderPath = "Assets/Ui.shader",
        ShaderAddress = "scriptsaber/ui.shader",
        PassCount = 1,
    };

    private static readonly ShaderSpec[] Shaders = { Surface, Trail, Ui };
    internal const string BundleName = "scriptsaber-shaders.bundle";

    public static void BuildWindows()
    {
        string[] args = Environment.GetCommandLineArgs();
        int outputArg = Array.IndexOf(args, "-scriptsaberOutput");
        if (outputArg < 0 || outputArg + 1 >= args.Length || !Directory.Exists(args[outputArg + 1]))
            throw new ArgumentException("Pass the existing bundle output directory using -scriptsaberOutput.");
        string output = args[outputArg + 1];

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
                    || bundled.passCount != spec.PassCount)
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
    private static readonly Dictionary<string, ShaderStages> Stages = new Dictionary<string, ShaderStages>
    {
        [ShaderBundleBuild.Surface.ShaderName] = new ShaderStages(),
        [ShaderBundleBuild.Trail.ShaderName] = new ShaderStages(),
        [ShaderBundleBuild.Ui.ShaderName] = new ShaderStages(),
    };

    public int callbackOrder => 0;

    public void OnProcessShader(Shader shader, ShaderSnippetData snippet, IList<ShaderCompilerData> variants)
    {
        if (!Stages.TryGetValue(shader.name, out ShaderStages stages))
            return;

        var stereoKeyword = new ShaderKeyword("STEREO_INSTANCING_ON");
        foreach (ShaderCompilerData variant in variants)
        {
            if (variant.shaderCompilerPlatform != ShaderCompilerPlatform.D3D)
                continue;
            HashSet<ShaderType> found = variant.shaderKeywordSet.IsEnabled(stereoKeyword) ? stages.Stereo : stages.Regular;
            found.Add(snippet.shaderType);
        }
    }

    internal static void AssertWindowsVariants()
    {
        foreach (KeyValuePair<string, ShaderStages> entry in Stages)
        {
            ShaderStages stages = entry.Value;
            if (!stages.Regular.Contains(ShaderType.Vertex) || !stages.Regular.Contains(ShaderType.Fragment)
                || !stages.Stereo.Contains(ShaderType.Vertex) || !stages.Stereo.Contains(ShaderType.Fragment))
            {
                throw new InvalidOperationException("The " + entry.Key + " shader is missing regular or stereo-instanced Direct3D stages.");
            }
        }
    }

    private sealed class ShaderStages
    {
        internal readonly HashSet<ShaderType> Regular = new HashSet<ShaderType>();
        internal readonly HashSet<ShaderType> Stereo = new HashSet<ShaderType>();
    }
}
