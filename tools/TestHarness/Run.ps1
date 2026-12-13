[CmdletBinding()]
param(
    [string] $BeatSaberDir,
    [string] $InputPath,
    [ValidateRange(1, 3600)]
    [int] $ReadyTimeoutSeconds = 180,
    [ValidateRange(1, 3600)]
    [int] $CaseTimeoutSeconds = 60,
    [string[]] $RequirePixels = @(),
    [switch] $MeasureSurface,
    [switch] $ColorOverride,
    [ValidateSet('Save', 'Restore', 'Hide', 'Reset', 'Handheld')]
    [string] $MenuCheck,
    [ValidateSet('Cuts', 'FullCombo')]
    [string] $EventCheck,
    [switch] $Smoke,
    [string] $RestartSessionId,
    [ValidateNotNullOrEmpty()]
    [string] $Environment = 'DefaultEnvironment',
    [switch] $ReflectionCheck,
    [switch] $SurfaceReflectionCheck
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
$eventMode = $EventCheck
$phase = 'setup'
$exitCode = 1
$message = $null
$cleanupMessages = @()

try {
    [Console]::OutputEncoding = $utf8
    Assert-RequiredPixels $RequirePixels
    if ($MenuCheck) {
        $MenuCheck = [Globalization.CultureInfo]::InvariantCulture.TextInfo.ToTitleCase($MenuCheck.ToLowerInvariant())
    }
    if ($MeasureSurface -and ($RequirePixels.Count -eq 0 -or $MenuCheck -or $EventCheck)) {
        throw 'MeasureSurface requires one or more named parts and a motion case.'
    }
    if ($SurfaceReflectionCheck -and ($MeasureSurface -or $EventCheck -or ($MenuCheck -and $MenuCheck -ne 'Handheld'))) {
        throw 'SurfaceReflectionCheck requires a motion case or MenuCheck Handheld.'
    }
    if ($Smoke) {
        if ($EventCheck -or $MenuCheck -or $PSBoundParameters.ContainsKey('InputPath') -or $RequirePixels.Count -ne 0 -or
            $ColorOverride -or $ReflectionCheck -or $SurfaceReflectionCheck -or $MeasureSurface) {
            throw 'Smoke requires a standalone run with its dedicated input and no other checks.'
        }
        $eventMode = 'Smoke'
        $InputPath = Join-Path $PSScriptRoot 'fixtures\smoke.scriptsaber'
    } elseif ($EventCheck) {
        if ($MenuCheck -or $InputPath -or $RequirePixels.Count -ne 0 -or $ColorOverride) {
            throw 'The gameplay events check uses its dedicated input and cannot be combined with InputPath, MenuCheck, RequirePixels, or ColorOverride.'
        }
        if ($EventCheck -eq 'FullCombo' -and $CaseTimeoutSeconds -lt 120) {
            throw 'FullCombo checks natural song completion. Specify -CaseTimeoutSeconds 120 or greater.'
        }
        $eventMode = if ($EventCheck -eq 'Cuts') { 'Cuts' } else { 'FullCombo' }
        $InputPath = Join-Path $PSScriptRoot 'fixtures\gameplay-events.scriptsaber'
    }
    $repo = Get-HarnessRepository
    $runDirectory = Join-Path $repo ('target\harness\runs\' + $runId)
    $null = [IO.Directory]::CreateDirectory($runDirectory)
    $instance = Get-HarnessInstance $BeatSaberDir
    $gameDirectory = $instance.directory
    $executable = $instance.executable
    if ($MenuCheck -ceq 'Handheld') {
        if ($InputPath) { throw 'Handheld uses its dedicated input and cannot be combined with InputPath.' }
        $InputPath = Join-Path $PSScriptRoot 'fixtures\menu-handheld.scriptsaber'
    } elseif ($MenuCheck -and [string]::IsNullOrEmpty($InputPath)) {
        $InputPath = Join-Path $PSScriptRoot 'fixtures\menu-selection.scriptsaber'
    } elseif ($SurfaceReflectionCheck -and [string]::IsNullOrEmpty($InputPath)) {
        $InputPath = Join-Path $PSScriptRoot 'fixtures\menu-handheld.scriptsaber'
    }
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
    Assert-SteamVrStopped
    $instanceLock = Open-InstanceLock $instance.lockPath
    Assert-GameStopped $executable
    $inputSnapshot = Join-Path $runDirectory 'input.scriptsaber'
    [IO.File]::Copy($inputFile, $inputSnapshot)

    $deploymentInput = $inputSnapshot
    if (Test-SameHarnessPath $inputFile $instance.activeInputPath) { $deploymentInput = '' }
    Install-Harness $instance $runDirectory $deploymentInput ([ref] $phase) -PreserveSelection:($MenuCheck -in @('Restore', 'Hide', 'Reset')) -MenuSelection:($MenuCheck -eq 'Save')

    $phase = 'launch'
    Assert-GameStopped $executable
    Assert-SteamVrStopped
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
    $null = $startInfo.EnvironmentVariables.Remove('SCRIPTSABER_VERIFY_MENU')
    if ($MenuCheck) {
        $startInfo.EnvironmentVariables['SCRIPTSABER_VERIFY_MENU'] = $MenuCheck.ToLowerInvariant()
    }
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
        requirePixels = @($RequirePixels)
        environment = $Environment
    }
    if ($eventMode) { $request.eventCheck = $eventMode }
    if ($MeasureSurface) { $request.measureSurface = $true }
    if ($ColorOverride) { $request.colorOverride = $true }
    if ($ReflectionCheck) { $request.reflectionCheck = $true }
    if ($SurfaceReflectionCheck) { $request.surfaceReflectionCheck = $true }
    Write-JsonFile (Join-Path $runDirectory 'request.json') $request

    $case = Complete-Case $run $CaseTimeoutSeconds $inputSnapshot $RequirePixels ([ref] $phase) $MenuCheck $eventMode `
        -MeasureSurface $MeasureSurface -ColorOverride $ColorOverride -Environment $Environment -ReflectionCheck $ReflectionCheck `
        -SurfaceReflectionCheck $SurfaceReflectionCheck
    $exitCode = $case.exitCode
    $message = $case.message
} catch {
    $message = $_.Exception.Message
    if (Test-VrBusyError $_) {
        $phase = 'vr-busy'
        $exitCode = $vrBusyExitCode
    }
} finally {
    if ($null -ne $gameProcess) {
        try {
            # Free the machine at once when the user starts VR.
            $grace = if ($exitCode -eq $vrBusyExitCode) { 0 } else { 10000 }
            if (-not $gameProcess.HasExited -and -not $gameProcess.WaitForExit($grace)) {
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

if ($exitCode -in @(0, 2) -and ($gameExitCode -ne 0 -or $cleanupMessages.Count -gt 0)) {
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
$images = $motionImages
if ($eventMode) {
    $summary.eventCheck = $eventMode
    $images = Get-EventImages $eventMode
}
if ($MenuCheck -ceq 'Handheld') {
    $summary.menuCheck = $MenuCheck
    $images += @('menu-left.png') + $handheldImages
} elseif ($MenuCheck) {
    $summary.menuCheck = $MenuCheck
    $images += $menuImages
    $images += $menuPaneImages
    if ($MenuCheck -ceq 'Save') { $images += $menuOffImage }
}
if ($SurfaceReflectionCheck) {
    $images += @(Get-SurfaceReflectionImages 'gameplay')
    if ($MenuCheck -ceq 'Handheld') {
        $images += @($surfaceReflectionMenuImage) + @(Get-SurfaceReflectionImages 'menu-model') +
            @(Get-SurfaceReflectionImages 'menu-handheld')
    }
}
Add-RunArtifacts $summary (@('ready.json') + $images) $cleanupMessages
try {
    Write-Output ($summary | ConvertTo-Json -Depth 12 -Compress)
} finally {
    [Console]::OutputEncoding = $encodingBefore
}
exit $exitCode
