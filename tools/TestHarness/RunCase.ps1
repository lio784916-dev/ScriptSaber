[CmdletBinding()]
param(
    [string] $SessionId,
    [string] $InputPath,
    [ValidateRange(1, 3600)]
    [int] $CaseTimeoutSeconds = 60,
    [string[]] $RequirePixels = @()
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
. (Join-Path $PSScriptRoot 'Resident.ps1')

$instanceLock = $null
$process = $null
try {
    Assert-RequiredPixels $RequirePixels
    $session = Get-ResidentSession $SessionId
    $instanceLock = Open-InstanceLock $session.instance.lockPath $CaseTimeoutSeconds
    $process = Open-ResidentProcess $session
    $summary = Invoke-ResidentCase $session $process (Get-HarnessInputPath $InputPath) $null $RequirePixels $CaseTimeoutSeconds
} catch {
    $summary = [ordered]@{
        ok = $false
        sessionId = $SessionId
        phase = 'session'
        exitCode = 1
        message = $_.Exception.Message
    }
} finally {
    if ($process) { $process.Dispose() }
    if ($instanceLock) { $instanceLock.Dispose() }
}
Write-HarnessSummary $summary
exit $summary.exitCode
