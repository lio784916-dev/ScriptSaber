[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $BeatSaberDir
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$game = (Resolve-Path -LiteralPath $BeatSaberDir).Path
$build = Join-Path $root ('target/distribution/' + [Guid]::NewGuid().ToString('N'))
$stage = Join-Path $build 'package'

Push-Location $root
try {
    & cargo build --offline --locked --release --target x86_64-pc-windows-msvc --target-dir target -p scriptsaber
    if ($LASTEXITCODE -ne 0) { throw "Rust build failed ($LASTEXITCODE)." }
    $managed = Join-Path $build 'dotnet'
    $buildProperties = & dotnet build mod/ScriptSaber/ScriptSaber.csproj -c Release -m:1 --disable-build-servers -t:Build "-p:BeatSaberDir=$game" "-p:ArtifactsPath=$managed" '-getProperty:ScriptSaberModVersion,ScriptSaberGameVersion'
    if ($LASTEXITCODE -ne 0) { throw "Mod build failed (${LASTEXITCODE}). ${buildProperties}" }
    $properties = ($buildProperties -join "`n" | ConvertFrom-Json).Properties
    $name = "ScriptSaber-$($properties.ScriptSaberModVersion)-BeatSaber-$($properties.ScriptSaberGameVersion)-win-x64.zip"
    $product = Join-Path $managed 'bin/ScriptSaber/release'

    foreach ($directory in @('Plugins', 'Libs/Native', 'UserData/ScriptSaber')) {
        $null = [IO.Directory]::CreateDirectory((Join-Path $stage $directory))
    }
    Copy-Item -LiteralPath (Join-Path $product 'ScriptSaber.dll') -Destination (Join-Path $stage 'Plugins')
    Copy-Item -LiteralPath (Join-Path $root 'target/x86_64-pc-windows-msvc/release/scriptsaber.dll') -Destination (Join-Path $stage 'Libs/Native')
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $stage 'UserData/ScriptSaber/LICENSE')
    Copy-Item -LiteralPath (Join-Path $root 'crates/ui/assets/OFL-1.1.txt') -Destination (Join-Path $stage 'UserData/ScriptSaber/OFL-1.1.txt')
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $package = Join-Path $build $name
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $package)
    Write-Output $package
} finally {
    Pop-Location
}
