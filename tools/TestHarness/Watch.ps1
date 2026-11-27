[CmdletBinding()]
param(
    [string] $SessionId,
    [string] $InputPath,
    [double[]] $ExpectedBoundsMm = @(52, 32, 700),
    [ValidateRange(1, 3600)]
    [int] $CaseTimeoutSeconds = 60,
    [ValidateRange(125, 10000)]
    [int] $DebounceMilliseconds = 350,
    [ValidateRange(0, 2147483647)]
    [int] $MaxRuns = 0,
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

$process = $null
$ownedProcessId = $null
$exitCode = 0
try {
    if ([string]::IsNullOrWhiteSpace($InputPath)) {
        throw 'Specify the .scriptsaber file to watch with -InputPath.'
    }
    if ($ExpectEtchedSaberStatic -or $ExpectEtchedSaberMotion -or $ExpectEtchedSaberFull) {
        $ExpectedBoundsMm = @(40, 11, 700)
        $material = New-EtchedSaberStaticExpectation -Motion:$ExpectEtchedSaberMotion -Full:$ExpectEtchedSaberFull
    } else {
        $material = New-BladeMaterialExpectation $ExpectedColor $ExpectedEmission ([bool] $RequireBladePixels)
        $material.expectedBladeProfile = New-BladeProfileExpectation $ExpectedBladeBaseMinMm $ExpectedBladeEndScale
        $material.expectedHandle = New-HandleExpectation $ExpectedHandleBoundsMm $ExpectedHandleColor $ExpectedHandleEmission ([bool] $RequireHandlePixels)
    }
    Assert-ExpectedBounds $ExpectedBoundsMm
    $inputFile = Get-HarnessInputPath $InputPath
    $session = Get-ResidentSession $SessionId
    if (Test-SameHarnessPath $inputFile $session.instance.activeInputPath) {
        throw 'Watch a separate .scriptsaber source file. The validation instance active.scriptsaber is the deployment destination.'
    }
    $process = Open-ResidentProcess $session
    $ownedProcessId = $process.Id
    $candidateHash = $null
    $stableTimer = [Diagnostics.Stopwatch]::new()
    $lastRunHash = $null
    $consecutiveFailures = @{}
    $runs = 0

    while ($MaxRuns -eq 0 -or $runs -lt $MaxRuns) {
        if (-not (Assert-ResidentReady $session $process -AllowStopping)) {
            if (Test-ResidentStopRequested $session) { break }
            throw 'The resident session has not published ready.json.'
        }
        $sample = Read-WatchInput $inputFile
        if ($sample.sha256 -cne $candidateHash) {
            $candidateHash = $sample.sha256
            $stableTimer.Restart()
        } elseif ($sample -and $candidateHash -cne $lastRunHash -and
            $stableTimer.ElapsedMilliseconds -ge $DebounceMilliseconds) {
            $instanceLock = Open-InstanceLock $session.instance.lockPath -Try
            if ($instanceLock) {
                try {
                    if (Test-ResidentStopRequested $session) { break }
                    # Reconfirm the bytes after acquiring the case lock. Other cases never write the watched file.
                    $latest = Read-WatchInput $inputFile
                    if ($latest -and $latest.sha256 -ceq $candidateHash) {
                        $summary = Invoke-ResidentCase $session $process $inputFile $latest $ExpectedBoundsMm $CaseTimeoutSeconds $material
                    } else {
                        $candidateHash = $latest.sha256
                        $stableTimer.Restart()
                        $summary = $null
                    }
                } finally {
                    $instanceLock.Dispose()
                }
                if ($summary) {
                    $runs++
                    $lastRunHash = $candidateHash
                    $exitCode = $summary.exitCode
                    $currentFailures = @{}
                    foreach ($gate in $summary.failedAssertions) {
                        $currentFailures[$gate] = 1 + $consecutiveFailures[$gate]
                    }
                    $consecutiveFailures = $currentFailures
                    $failureLimit = @($consecutiveFailures.Keys | Where-Object { $consecutiveFailures[$_] -ge 3 })
                    if ($failureLimit.Count) {
                        $summary.watchStoppedAfterRepeatedFailures = $failureLimit
                    }
                    Write-HarnessSummary $summary
                    if ($exitCode -eq 1 -or $failureLimit.Count) { break }
                }
            }
        }
        Start-Sleep -Milliseconds 125
    }
} catch {
    $exitCode = 1
    Write-HarnessSummary ([ordered]@{
        ok = $false
        sessionId = $SessionId
        processId = $ownedProcessId
        phase = 'watch'
        exitCode = $exitCode
        message = $_.Exception.Message
    })
} finally {
    if ($process) { $process.Dispose() }
}
exit $exitCode
