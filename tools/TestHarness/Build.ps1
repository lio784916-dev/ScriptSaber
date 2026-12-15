[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $BeatSaberDir,
    [Parameter(Mandatory)]
    [string] $BundleDir
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')

$phase = 'setup'
$summary = [ordered]@{ ok = $false; exitCode = 1 }
try {
    Assert-SteamVrStopped
    $instance = Get-HarnessInstance $BeatSaberDir
    $directory = Resolve-FileSystemPath $BundleDir
    $summary.bundleDirectory = $directory
    $bundle = New-HarnessBundle $instance $directory $directory ([ref] $phase)
    $summary.version = $bundle.version
    $summary.stage = $bundle.stage
    $summary.hashes = $bundle.hashes
    $summary.ok = $true
    $summary.exitCode = 0
    $phase = 'complete'
} catch {
    $summary.message = $_.Exception.Message
    if (Test-VrBusyError $_) {
        $phase = 'vr-busy'
        $summary.exitCode = $vrBusyExitCode
    }
}
$summary.phase = $phase
Write-HarnessSummary $summary
exit $summary.exitCode
