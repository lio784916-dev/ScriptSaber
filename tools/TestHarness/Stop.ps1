[CmdletBinding()]
param(
    [string] $SessionId,
    [ValidateRange(1, 3600)]
    [int] $LockTimeoutSeconds = 60,
    [ValidateRange(1, 3600)]
    [int] $ShutdownTimeoutSeconds = 10
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
. (Join-Path $PSScriptRoot 'Resident.ps1')

$instanceLock = $null
$process = $null
$session = $null
$gameExitCode = $null
$forced = $false
$phase = 'session'
$exitCode = 1
$message = $null
try {
    $session = Get-ResidentSession $SessionId
    $instanceLock = Open-InstanceLock $session.instance.lockPath $LockTimeoutSeconds
    $process = Open-ResidentProcess $session -AllowExited
    if ($process) {
        $phase = 'shutdown'
        $stopPath = Join-Path $session.directory 'stop.json'
        $stopSignal = Read-JsonFile $stopPath
        if ($stopSignal) {
            if ($stopSignal.sessionId -cne $SessionId) { throw 'stop.json does not match this resident session.' }
        } else {
            Write-JsonFile $stopPath @{ sessionId = $SessionId }
        }
        $forced = Stop-OwnedGame $process ($ShutdownTimeoutSeconds * 1000)
        $gameExitCode = $process.ExitCode
        Assert-GameStopped $session.instance.executable
        Save-ResidentBsipaLog $session
        Write-JsonFile (Join-Path $session.directory 'shutdown.json') @{
            sessionId = $SessionId
            processId = $session.state.processId
            gameExitCode = $gameExitCode
            forced = $forced
        }
        $phase = 'stopped'
    } else {
        $phase = 'already-stopped'
        $shutdown = Read-JsonFile (Join-Path $session.directory 'shutdown.json')
        if ($shutdown) {
            Assert-SessionSignal $shutdown 'shutdown' $SessionId $session.state.processId
            $gameExitCode = $shutdown.gameExitCode
            if (-not (Test-Integer $gameExitCode) -or $shutdown.forced -isnot [bool]) {
                throw 'shutdown.json is missing the game exit status.'
            }
            $forced = $shutdown.forced
        }
    }
    $errorSignal = Read-JsonFile (Join-Path $session.directory 'error.json')
    if ($errorSignal) {
        Assert-SessionSignal $errorSignal 'error' $SessionId $session.state.processId
        throw "The resident harness failed before stopping: $($errorSignal.error)"
    }
    if ($null -eq $gameExitCode) {
        throw 'The owned Beat Saber process exited before TestHarness could verify a clean shutdown.'
    }
    if ($forced -or $gameExitCode -ne 0) {
        throw 'The owned Beat Saber process stopped without a clean shutdown.'
    }
    $exitCode = 0
} catch {
    $message = $_.Exception.Message
} finally {
    if ($process) { $process.Dispose() }
    if ($instanceLock) { $instanceLock.Dispose() }
}

$summary = [ordered]@{
    ok = $exitCode -eq 0
    sessionId = $SessionId
    sessionDirectory = $session.directory
    processId = $session.state.processId
    gameExitCode = $gameExitCode
    forced = $forced
    phase = $phase
    exitCode = $exitCode
}
if ($message) { $summary.message = $message }
if ($session) { $summary.artifacts = Get-HarnessArtifacts $session.directory }
Write-HarnessSummary $summary
exit $exitCode
