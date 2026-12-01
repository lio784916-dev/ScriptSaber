[CmdletBinding()]
param(
    [string] $SessionId,
    [string] $InputPath,
    [ValidateRange(1, 3600)]
    [int] $CaseTimeoutSeconds = 60,
    [ValidateRange(125, 10000)]
    [int] $DebounceMilliseconds = 350,
    [ValidateRange(0, 2147483647)]
    [int] $MaxRuns = 0,
    [string[]] $RequirePixels = @()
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
    Assert-RequiredPixels $RequirePixels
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
                        $summary = Invoke-ResidentCase $session $process $inputFile $latest $RequirePixels $CaseTimeoutSeconds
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
