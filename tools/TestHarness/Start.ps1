[CmdletBinding()]
param(
    [string] $BeatSaberDir,
    [ValidateRange(1, 3600)]
    [int] $ReadyTimeoutSeconds = 180,
    [string] $BundleDir
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
. (Join-Path $PSScriptRoot 'Resident.ps1')

$sessionId = [Guid]::NewGuid().ToString('N')
$directory = $null
$session = $null
$instanceLock = $null
$process = $null
$processId = $null
$gameExitCode = $null
$phase = 'setup'
$exitCode = 1
$message = $null
$cleanupMessages = @()
try {
    $directory = Get-ResidentDirectory $sessionId
    Assert-LocalPath $directory
    $null = [IO.Directory]::CreateDirectory($directory)
    Assert-SteamVrStopped
    $instance = Get-HarnessInstance $BeatSaberDir
    $instanceLock = Open-InstanceLock $instance.lockPath
    Assert-GameStopped $instance.executable
    $phase = 'bundle'
    $bundle = if ($BundleDir) { Read-HarnessBundle $BundleDir } else {
        New-HarnessBundle $instance (Join-Path $directory 'bundle') $directory ([ref] $phase)
    }
    $version = Install-Harness $instance $bundle $directory '' ([ref] $phase)

    $phase = 'launch'
    Assert-GameStopped $instance.executable
    Assert-SteamVrStopped
    $logBefore = [IO.File]::GetLastWriteTimeUtc((Join-Path $instance.directory 'Logs\_latest.log'))
    $process = Start-ResidentProcess $instance $directory $ReadyTimeoutSeconds
    $processId = $process.Id
    $null = $process.Handle
    $state = @{
        sessionId = $sessionId
        gameDirectory = $instance.directory
        gameVersion = $version
        processId = $processId
        processStartFileTime = $process.StartTime.ToFileTimeUtc().ToString([Globalization.CultureInfo]::InvariantCulture)
        bsipaLogStartFileTime = $logBefore.ToFileTimeUtc().ToString([Globalization.CultureInfo]::InvariantCulture)
    }
    $session = @{ id = $sessionId; directory = $directory; state = $state; instance = $instance }
    Write-JsonFile (Join-Path $directory 'session.json') $state

    $phase = 'ready'
    Wait-ResidentReady $session $process $ReadyTimeoutSeconds
    $exitCode = 0
} catch {
    $message = $_.Exception.Message
    if (Test-VrBusyError $_) {
        $phase = 'vr-busy'
        $exitCode = $vrBusyExitCode
    }
} finally {
    if ($process) {
        if ($exitCode -ne 0) {
            try {
                $stopPath = Join-Path $directory 'stop.json'
                if (-not $process.HasExited -and -not [IO.File]::Exists($stopPath)) {
                    Write-JsonFile $stopPath @{ sessionId = $sessionId }
                }
            } catch {
                $cleanupMessages += $_.Exception.Message
            }
            try {
                $grace = if ($exitCode -eq $vrBusyExitCode) { 0 } else { 10000 }
                $null = Stop-OwnedGame $process $grace
                $gameExitCode = $process.ExitCode
                if ($session) { Save-ResidentBsipaLog $session }
            } catch {
                $cleanupMessages += $_.Exception.Message
            }
        }
        $process.Dispose()
    }
    if ($instanceLock) { $instanceLock.Dispose() }
}

$summary = [ordered]@{
    ok = $exitCode -eq 0
    sessionId = $sessionId
    sessionDirectory = $directory
    processId = $processId
    gameExitCode = $gameExitCode
    phase = $phase
    exitCode = $exitCode
}
if ($message) { $summary.message = $message }
if ($cleanupMessages.Count) { $summary.cleanupMessages = $cleanupMessages }
if ($directory -and [IO.Directory]::Exists($directory)) { $summary.artifacts = Get-HarnessArtifacts $directory }
Write-HarnessSummary $summary
exit $exitCode
