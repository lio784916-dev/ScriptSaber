[CmdletBinding()]
param(
    [string] $SessionId,
    [string] $InputPath,
    [double[]] $ExpectedBoundsMm = @(52, 32, 700),
    [ValidateRange(1, 3600)]
    [int] $CaseTimeoutSeconds = 60,
    [string] $ExpectedColor = 'context.playerColor',
    [double] $ExpectedEmission = 1,
    [switch] $RequireBladePixels,
    [double[]] $ExpectedHandleBoundsMm,
    [string] $ExpectedHandleColor = 'context.playerColor',
    [double] $ExpectedHandleEmission = 1,
    [switch] $RequireHandlePixels,
    [double[]] $ExpectedBladeBaseMinMm,
    [Nullable[double]] $ExpectedBladeEndScale,
    [switch] $ExpectEtchedSaberStatic,
    [switch] $ExpectEtchedSaberMotion,
    [switch] $ExpectEtchedSaberFull
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
. (Join-Path $PSScriptRoot 'Resident.ps1')

$instanceLock = $null
$process = $null
try {
    if ($ExpectEtchedSaberStatic -or $ExpectEtchedSaberMotion -or $ExpectEtchedSaberFull) {
        $ExpectedBoundsMm = @(40, 11, 700)
        $material = New-EtchedSaberStaticExpectation -Motion:$ExpectEtchedSaberMotion -Full:$ExpectEtchedSaberFull
    } else {
        $material = New-BladeMaterialExpectation $ExpectedColor $ExpectedEmission ([bool] $RequireBladePixels)
        $material.expectedBladeProfile = New-BladeProfileExpectation $ExpectedBladeBaseMinMm $ExpectedBladeEndScale
        $material.expectedHandle = New-HandleExpectation $ExpectedHandleBoundsMm $ExpectedHandleColor $ExpectedHandleEmission ([bool] $RequireHandlePixels)
    }
    $session = Get-ResidentSession $SessionId
    $instanceLock = Open-InstanceLock $session.instance.lockPath $CaseTimeoutSeconds
    $process = Open-ResidentProcess $session
    $summary = Invoke-ResidentCase $session $process (Get-HarnessInputPath $InputPath) $null $ExpectedBoundsMm $CaseTimeoutSeconds $material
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
