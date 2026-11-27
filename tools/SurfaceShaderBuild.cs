using System;
using System.Collections.Generic;
using System.IO;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Rendering;
using UnityEngine;
using UnityEngine.Rendering;

internal static class SurfaceShaderBuild
{
    internal const string ShaderName = "ScriptSaber/Surface";
    private const string ShaderPath = "Assets/Surface.shader";
    private const string ShaderAddress = "scriptsaber/surface.shader";
    private const string BundleName = "scriptsaber-surface.bundle";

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
            throw new InvalidOperationException("The surface shader build requires a Direct3D 11 Editor.");
        PlayerSettings.SetUseDefaultGraphicsAPIs(target, false);
        PlayerSettings.SetGraphicsAPIs(target, new[] { GraphicsDeviceType.Direct3D11 });
        // Retain the built-in stereo shader variant in this generated project.
        PlayerSettings.stereoRenderingPath = StereoRenderingPath.Instancing;
#pragma warning disable CS0618
        PlayerSettings.virtualRealitySupported = true;
#pragma warning restore CS0618

        Shader shader = AssetDatabase.LoadAssetAtPath<Shader>(ShaderPath);
        if (!shader || shader.name != ShaderName)
            throw new InvalidOperationException("The project did not import " + ShaderPath + " as " + ShaderName + ".");
        var bundle = new AssetBundleBuild
        {
            assetBundleName = BundleName,
            assetNames = new[] { ShaderPath },
            addressableNames = new[] { ShaderAddress },
        };
        const BuildAssetBundleOptions options =
            BuildAssetBundleOptions.StrictMode | BuildAssetBundleOptions.ChunkBasedCompression
            | BuildAssetBundleOptions.ForceRebuildAssetBundle;
        AssetBundleManifest manifest = BuildPipeline.BuildAssetBundles(output, new[] { bundle }, options, target);
        AssertShaderCompiled(shader);
        if (!manifest)
            throw new InvalidOperationException("Unity could not build the surface shader bundle.");
        SurfaceShaderVariants.AssertWindowsVariants();

        AssetBundle built = AssetBundle.LoadFromFile(Path.Combine(output, BundleName));
        if (!built)
            throw new InvalidOperationException("Unity could not open the generated surface shader bundle.");
        try
        {
            string[] assets = built.GetAllAssetNames();
            Shader bundled = built.LoadAsset<Shader>(ShaderAddress);
            if (assets.Length != 1 || assets[0] != ShaderAddress || !bundled
                || bundled.name != ShaderName || !bundled.isSupported || bundled.passCount != 1)
            {
                throw new InvalidOperationException("The bundle did not expose the expected Direct3D 11 shader at " + ShaderAddress + ".");
            }
        }
        finally
        {
            built.Unload(true);
        }

        Debug.Log("Verified ScriptSaber surface bundle (StandaloneWindows64, Direct3D11), asset " + ShaderAddress);
    }

    private static void AssertShaderCompiled(Shader shader)
    {
        foreach (ShaderMessage message in ShaderUtil.GetShaderMessages(shader))
        {
            string diagnostic = $"{ShaderName} {message.platform} {message.file}:{message.line}: {message.message} {message.messageDetails}";
            if (message.severity == ShaderCompilerMessageSeverity.Error)
                Debug.LogError(diagnostic);
            else
                Debug.LogWarning(diagnostic);
        }
        if (ShaderUtil.ShaderHasError(shader))
            throw new InvalidOperationException(ShaderName + " has shader compile errors. See the Editor log.");
    }
}

internal sealed class SurfaceShaderVariants : IPreprocessShaders
{
    private static readonly HashSet<ShaderType> regular = new HashSet<ShaderType>();
    private static readonly HashSet<ShaderType> stereo = new HashSet<ShaderType>();

    public int callbackOrder => 0;

    public void OnProcessShader(Shader shader, ShaderSnippetData snippet, IList<ShaderCompilerData> variants)
    {
        if (shader.name != SurfaceShaderBuild.ShaderName)
            return;

        var stereoKeyword = new ShaderKeyword("STEREO_INSTANCING_ON");
        foreach (ShaderCompilerData variant in variants)
        {
            if (variant.shaderCompilerPlatform != ShaderCompilerPlatform.D3D)
                continue;
            HashSet<ShaderType> stages = variant.shaderKeywordSet.IsEnabled(stereoKeyword) ? stereo : regular;
            stages.Add(snippet.shaderType);
        }
    }

    internal static void AssertWindowsVariants()
    {
        if (!regular.Contains(ShaderType.Vertex) || !regular.Contains(ShaderType.Fragment)
            || !stereo.Contains(ShaderType.Vertex) || !stereo.Contains(ShaderType.Fragment))
        {
            throw new InvalidOperationException("The surface bundle is missing regular or stereo-instanced Direct3D shader stages.");
        }
    }
}
