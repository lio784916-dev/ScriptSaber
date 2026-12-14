[CmdletBinding()]
param(
    [string] $SessionId,
    [string] $InputPath,
    [ValidateRange(1, 3600)]
    [int] $CaseTimeoutSeconds = 60,
    [string[]] $RequirePixels = @(),
    [switch] $MeasureSurface,
    [switch] $ColorOverride,
    [ValidateNotNullOrEmpty()]
    [string] $Environment = 'DefaultEnvironment',
    [switch] $ReflectionCheck
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
. (Join-Path $PSScriptRoot 'Resident.ps1')

$instanceLock = $null
$process = $null
try {
    Assert-RequiredPixels $RequirePixels
    if ($MeasureSurface -and $RequirePixels.Count -eq 0) {
        throw 'MeasureSurface requires one or more named parts.'
    }
    $session = Get-ResidentSession $SessionId
    $instanceLock = Open-InstanceLock $session.instance.lockPath $CaseTimeoutSeconds -CheckSteamVr
    $process = Open-ResidentProcess $session
    $summary = Invoke-ResidentCase $session $process (Get-HarnessInputPath $InputPath) $null $RequirePixels $CaseTimeoutSeconds `
        -MeasureSurface $MeasureSurface -ColorOverride $ColorOverride -Environment $Environment -ReflectionCheck $ReflectionCheck
} catch {
    $summary = [ordered]@{
        ok = $false
        sessionId = $SessionId
        phase = 'session'
        exitCode = 1
        message = $_.Exception.Message
    }
    if (Test-VrBusyError $_) {
        $summary.phase = 'vr-busy'
        $summary.exitCode = $vrBusyExitCode
    }
} finally {
    if ($process) { $process.Dispose() }
    if ($instanceLock) { $instanceLock.Dispose() }
}
if ($summary.exitCode -eq $vrBusyExitCode) { Stop-ResidentForVr $summary }
Write-HarnessSummary $summary
exit $summary.exitCode
