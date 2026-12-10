[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$target = Join-Path $repo 'target'
$output = Join-Path $target 'desktop'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Visual Studio C++ x64 build tools were not found.' }
Import-Module (Join-Path $vs 'Common7/Tools/Microsoft.VisualStudio.DevShell.dll')
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64'
$cppwinrt = Join-Path $env:WindowsSdkDir "Include/$($env:WindowsSDKVersion.TrimEnd('\'))/cppwinrt"
$includes = Join-Path $repo 'crates/ffi/include'
$sources = Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.cpp' | ForEach-Object FullName

Push-Location $repo
try {
    & cargo build --offline --locked --release -p scriptsaber --target x86_64-pc-windows-msvc --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'The scriptsaber DLL build failed.' }
} finally {
    Pop-Location
}

New-Item -ItemType Directory -Path $output -Force | Out-Null
Push-Location $output
try {
    & cl.exe /nologo /std:c++20 /O2 /MT /EHsc /W4 /utf-8 /DUNICODE /D_UNICODE /I $includes /I $cppwinrt $sources `
        /Fe:ScriptSaber.exe /link /SUBSYSTEM:WINDOWS d3d11.lib dxgi.lib d3dcompiler.lib windowscodecs.lib `
        user32.lib shell32.lib imm32.lib ole32.lib advapi32.lib windowsapp.lib
    if ($LASTEXITCODE -ne 0) { throw 'The ScriptSaber desktop build failed.' }
    Copy-Item -LiteralPath (Join-Path $target 'x86_64-pc-windows-msvc/release/scriptsaber.dll') -Destination $output
} finally {
    Pop-Location
}
Write-Output (Join-Path $output 'ScriptSaber.exe')
