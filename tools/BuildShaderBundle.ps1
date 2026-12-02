[CmdletBinding()]
param(
    [string] $UnityPath = (Join-Path ${env:ProgramFiles} 'Unity\Hub\Editor\2022.3.22f1\Editor\Unity.exe')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
$shaders = @(
    (Join-Path $root 'mod\ScriptSaber\Shaders\Surface.shader'),
    (Join-Path $root 'mod\ScriptSaber\Shaders\Trail.shader')
)
$builder = Join-Path $PSScriptRoot 'ShaderBundleBuild.cs'
$unity = Get-Item -LiteralPath $UnityPath -ErrorAction SilentlyContinue
if ($null -eq $unity -or $unity.PSIsContainer) {
    throw "Unity Editor executable was not found at '$UnityPath'. Pass its path as -UnityPath."
}
$windowsSupport = Join-Path $unity.DirectoryName 'Data\PlaybackEngines\WindowsStandaloneSupport'
if (-not [IO.Directory]::Exists($windowsSupport)) {
    throw "Windows Build Support was not found at '$windowsSupport'."
}
foreach ($file in @($shaders + $builder)) {
    if (-not [IO.File]::Exists($file)) {
        throw "Missing shader build input '$file'."
    }
}

$target = Join-Path $root 'target\shaders'
$null = [IO.Directory]::CreateDirectory($target)
$lockPath = Join-Path $target 'build.lock'
try {
    $lock = [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
} catch {
    throw "Could not lock '$lockPath'. $($_.Exception.Message)"
}

try {
    $project = Join-Path $target 'project'
    $assets = Join-Path $project 'Assets'
    $editor = Join-Path $assets 'Editor'
    $packages = Join-Path $project 'Packages'
    $settings = Join-Path $project 'ProjectSettings'
    $build = Join-Path $target ('builds\' + [Guid]::NewGuid().ToString('N'))
    foreach ($directory in @($editor, $packages, $settings, $build)) {
        $null = [IO.Directory]::CreateDirectory($directory)
    }

    Copy-Item -LiteralPath $shaders[0] -Destination $assets -Force
    Copy-Item -LiteralPath $shaders[1] -Destination $assets -Force
    Copy-Item -LiteralPath $builder -Destination $editor -Force
    $manifest = Join-Path $packages 'manifest.json'
    [IO.File]::WriteAllText($manifest, '{"dependencies":{"com.unity.modules.assetbundle":"1.0.0"}}')
    $version = Join-Path $settings 'ProjectVersion.txt'
    if (-not [IO.File]::Exists($version)) {
        [IO.File]::WriteAllText($version, "m_EditorVersion: 2022.3.22f1`n")
    }

    $log = Join-Path $build 'unity.log'
    $arguments = @(
        '-batchmode', '-quit', '-force-d3d11', '-buildTarget', 'Win64',
        '-projectPath', ('"' + $project + '"'),
        '-logFile', ('"' + $log + '"'),
        '-executeMethod', 'ShaderBundleBuild.BuildWindows',
        '-scriptsaberOutput', ('"' + $build + '"')
    )
    $process = Start-Process -FilePath $unity.FullName -ArgumentList $arguments -PassThru
    try {
        $process.WaitForExit()
        if ($process.ExitCode -ne 0) {
            throw "Unity exited with code $($process.ExitCode). See '$log'."
        }
    } finally {
        $process.Dispose()
    }

    $bundleName = 'scriptsaber-shaders.bundle'
    $source = Join-Path $build $bundleName
    if (-not [IO.File]::Exists($source) -or [IO.FileInfo]::new($source).Length -le 0 -or
        -not (Select-String -LiteralPath $log -Pattern 'Verified ScriptSaber shader bundle' -SimpleMatch -Quiet)) {
        throw "Unity did not verify the shader bundle. See '$log'."
    }

    $destination = Join-Path $target $bundleName
    if ([IO.File]::Exists($destination)) {
        [IO.File]::Replace($source, $destination, [NullString]::Value)
    } else {
        [IO.File]::Move($source, $destination)
    }
    Write-Output $destination
} finally {
    $lock.Dispose()
}
