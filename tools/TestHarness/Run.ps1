[CmdletBinding()]
param(
    [string] $BeatSaberDir,
    [string] $InputPath,
    [ValidateRange(1, 3600)]
    [int] $ReadyTimeoutSeconds = 180,
    [ValidateRange(1, 3600)]
    [int] $CaseTimeoutSeconds = 60,
    [double[]] $ExpectedBoundsMm = @(52, 32, 700),
    [string] $RestartSessionId,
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

$encodingBefore = [Console]::OutputEncoding
$runId = [Guid]::NewGuid().ToString('N')
$runDirectory = $null
$instanceLock = $null
$gameProcess = $null
$ownedProcessId = $null
$gameReaders = @()
$gameLogs = @()
$gameOutputCopies = @()
$gameExitCode = $null
$case = $null
$bsipaLogPath = $null
$caseId = '01'
$phase = 'setup'
$exitCode = 1
$message = $null
$cleanupMessages = @()

try {
    [Console]::OutputEncoding = $utf8
    $repo = Get-HarnessRepository
    $runDirectory = Join-Path $repo ('target\harness\runs\' + $runId)
    $null = [IO.Directory]::CreateDirectory($runDirectory)
    if ($ExpectEtchedSaberStatic -or $ExpectEtchedSaberMotion -or $ExpectEtchedSaberFull) {
        $ExpectedBoundsMm = @(40, 11, 700)
        $material = New-EtchedSaberStaticExpectation -Motion:$ExpectEtchedSaberMotion -Full:$ExpectEtchedSaberFull
    } else {
        $material = New-BladeMaterialExpectation $ExpectedColor $ExpectedEmission ([bool] $RequireBladePixels)
        $material.expectedBladeProfile = New-BladeProfileExpectation $ExpectedBladeBaseMinMm $ExpectedBladeEndScale
        $material.expectedHandle = New-HandleExpectation $ExpectedHandleBoundsMm $ExpectedHandleColor $ExpectedHandleEmission ([bool] $RequireHandlePixels)
    }
    Assert-ExpectedBounds $ExpectedBoundsMm
    $instance = Get-HarnessInstance $BeatSaberDir
    $gameDirectory = $instance.directory
    $executable = $instance.executable
    $inputFile = Get-HarnessInputPath $InputPath
    if ($PSBoundParameters.ContainsKey('RestartSessionId')) {
        if (-not [IO.File]::Exists($inputFile)) {
            throw "The input file does not exist: $inputFile"
        }
        $phase = 'stop-resident'
        . (Join-Path $PSScriptRoot 'Resident.ps1')
        $previousSession = Get-ResidentSession $RestartSessionId
        if (-not (Test-SameHarnessPath $previousSession.instance.directory $gameDirectory)) {
            throw 'The resident session belongs to a different validation instance.'
        }
        $shutdown = & (Join-Path $PSScriptRoot 'Stop.ps1') -SessionId $RestartSessionId | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0 -or $shutdown.ok -ne $true) {
            throw "The resident session could not be stopped cleanly: $($shutdown.message)"
        }
        $phase = 'setup'
    }
    $instanceLock = Open-InstanceLock $instance.lockPath
    Assert-GameStopped $executable
    $inputSnapshot = Join-Path $runDirectory 'input.scriptsaber'
    [IO.File]::Copy($inputFile, $inputSnapshot)

    $deploymentInput = $inputSnapshot
    if (Test-SameHarnessPath $inputFile $instance.activeInputPath) { $deploymentInput = '' }
    Install-Harness $instance $runDirectory $deploymentInput ([ref] $phase)

    $phase = 'launch'
    Assert-GameStopped $executable
    $bsipaLogPath = Join-Path $gameDirectory 'Logs\_latest.log'
    $bsipaLogBefore = [IO.File]::GetLastWriteTimeUtc($bsipaLogPath)
    $unityLog = Join-Path $runDirectory 'unity.log'
    $startInfo = New-HarnessStartInfo $instance $unityLog
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $null = $startInfo.EnvironmentVariables.Remove('SCRIPTSABER_HARNESS_SESSION')
    $startInfo.EnvironmentVariables['SCRIPTSABER_HARNESS_RUN_DIR'] = $runDirectory
    $startInfo.EnvironmentVariables['SCRIPTSABER_HARNESS_RUN_ID'] = $runId
    $startInfo.EnvironmentVariables['SCRIPTSABER_HARNESS_READY_TIMEOUT_SECONDS'] = $ReadyTimeoutSeconds.ToString([Globalization.CultureInfo]::InvariantCulture)
    $startInfo.EnvironmentVariables['SCRIPTSABER_HARNESS_CASE_TIMEOUT_SECONDS'] = $CaseTimeoutSeconds.ToString([Globalization.CultureInfo]::InvariantCulture)
    $gameLogs += [IO.File]::Open((Join-Path $runDirectory 'game.stdout.log'), 'CreateNew', 'Write', 'Read')
    $gameLogs += [IO.File]::Open((Join-Path $runDirectory 'game.stderr.log'), 'CreateNew', 'Write', 'Read')
    $gameProcess = [Diagnostics.Process]::Start($startInfo)
    $ownedProcessId = $gameProcess.Id
    $gameReaders += $gameProcess.StandardOutput
    $gameOutputCopies += $gameReaders[0].BaseStream.CopyToAsync($gameLogs[0])
    $gameReaders += $gameProcess.StandardError
    $gameOutputCopies += $gameReaders[1].BaseStream.CopyToAsync($gameLogs[1])

    $run = @{ directory = $runDirectory; runId = $runId; caseId = $caseId; gameProcess = $gameProcess }
    $phase = 'ready'
    $null = Wait-Signal $run 'ready' '' ([Diagnostics.Stopwatch]::StartNew()) $ReadyTimeoutSeconds
    $phase = 'request'
    $request = @{
        runId = $runId
        caseId = $caseId
        inputPath = $inputSnapshot
        expectedBoundsMm = $ExpectedBoundsMm
    } + $material
    Write-JsonFile (Join-Path $runDirectory 'request.json') $request

    $case = Complete-Case $run $CaseTimeoutSeconds $inputSnapshot $ExpectedBoundsMm ([ref] $phase) $material
    $exitCode = $case.exitCode
    $message = $case.message
} catch {
    $message = $_.Exception.Message
} finally {
    if ($null -ne $gameProcess) {
        try {
            if (-not $gameProcess.HasExited -and -not $gameProcess.WaitForExit(10000)) {
                try {
                    $gameProcess.Kill()
                } catch {
                    if (-not $gameProcess.HasExited) { throw }
                }
                if (-not $gameProcess.WaitForExit(10000)) {
                    throw 'The owned Beat Saber process did not stop.'
                }
            }
            $gameExitCode = $gameProcess.ExitCode
        } catch {
            $cleanupMessages += $_.Exception.Message
        }
    }
    try {
        if ($gameOutputCopies.Count -gt 0 -and
            -not [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]] $gameOutputCopies, 5000)) {
            throw 'Timed out draining the owned Beat Saber process output.'
        }
    } catch {
        $cleanupMessages += $_.Exception.Message
    }
    foreach ($resource in ($gameReaders + $gameLogs + $gameProcess)) {
        if ($null -ne $resource) {
            try {
                $resource.Dispose()
            } catch {
                $cleanupMessages += $_.Exception.Message
            }
        }
    }
    if ($bsipaLogPath -and [IO.File]::Exists($bsipaLogPath)) {
        try {
            if ([IO.File]::GetLastWriteTimeUtc($bsipaLogPath) -ne $bsipaLogBefore) {
                [IO.File]::Copy($bsipaLogPath, (Join-Path $runDirectory 'bsipa.log'))
            }
        } catch {
            $cleanupMessages += $_.Exception.Message
        }
    }
    if ($instanceLock) {
        $instanceLock.Dispose()
    }
}

if ($exitCode -ne 1 -and ($gameExitCode -ne 0 -or $cleanupMessages.Count -gt 0)) {
    $exitCode = 1
    $phase = 'shutdown'
    $message = 'Beat Saber did not shut down cleanly after the test.'
}
$summary = [ordered]@{
    ok = $exitCode -eq 0
    runId = $runId
    caseId = $caseId
    runDirectory = $runDirectory
    phase = $phase
    exitCode = $exitCode
    gameExitCode = $gameExitCode
    processId = $ownedProcessId
    failedAssertions = @($case.failedAssertions | Where-Object { $_ })
}
if ($PSBoundParameters.ContainsKey('RestartSessionId')) {
    $summary.restartSessionId = $RestartSessionId
}
if ($message) {
    $summary.message = $message
}
Add-RunArtifacts $summary (@('ready.json') + $motionImages) $cleanupMessages
try {
    Write-Output ($summary | ConvertTo-Json -Depth 12 -Compress)
} finally {
    [Console]::OutputEncoding = $encodingBefore
}
exit $exitCode
