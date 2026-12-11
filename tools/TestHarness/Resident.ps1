function Test-HarnessId([string] $Id) {
    return $Id -cmatch '^[0-9a-f]{32}$'
}

function Get-ResidentDirectory([string] $Id) {
    if (-not (Test-HarnessId $Id)) {
        throw 'Specify the session ID printed by Start.ps1.'
    }
    Join-Path (Get-HarnessRepository) ('target\harness\sessions\' + $Id)
}

function Get-ResidentSession([string] $Id) {
    $directory = Get-ResidentDirectory $Id
    Assert-LocalPath $directory
    $state = Read-JsonFile (Join-Path $directory 'session.json')
    if ($null -eq $state -or $state.sessionId -cne $Id -or
        -not (Test-Integer $state.processId) -or $state.processId -lt 1 -or
        $state.processStartFileTime -isnot [string] -or $state.processStartFileTime -notmatch '^[0-9]+$' -or
        $state.gameDirectory -isnot [string] -or [string]::IsNullOrWhiteSpace($state.gameDirectory)) {
        throw "No valid TestHarness session metadata was found in $directory."
    }
    $instance = Get-HarnessInstance $state.gameDirectory
    return @{
        id = $Id
        directory = $directory
        state = $state
        instance = $instance
    }
}

function Open-ResidentProcess($Session, [switch] $AllowExited) {
    try {
        $process = [Diagnostics.Process]::GetProcessById($Session.state.processId)
    } catch {
        if ($_.Exception.InnerException -isnot [ArgumentException]) { throw }
    }

    if ($process) {
        $owned = $false
        try {
            # Hold this OS process handle through all operations, even if the numeric PID is recycled.
            if (-not $process.HasExited) {
                try {
                    $null = $process.Handle
                } catch {
                    if (-not $process.HasExited) { throw }
                }
                if (-not $process.HasExited -and
                    $process.StartTime.ToFileTimeUtc().ToString([Globalization.CultureInfo]::InvariantCulture) -ceq $Session.state.processStartFileTime -and
                    (Test-SameHarnessExecutable $process.Path $Session.instance.executable)) {
                    $owned = $true
                    return $process
                }
            }
        } catch {
            if (-not $process.HasExited) { throw }
        } finally {
            if (-not $owned) { $process.Dispose() }
        }
    }
    if (-not $AllowExited) {
        throw "The owned Beat Saber process for session $($Session.id) is no longer running."
    }
    Assert-GameStopped $Session.instance.executable
}

function Start-ResidentProcess($Instance, [string] $Directory, [int] $ReadyTimeoutSeconds) {
    $info = New-HarnessStartInfo $Instance (Join-Path $Directory 'unity.log')
    Initialize-HarnessWindowsInterop
    $launchEnvironment = @{
        SteamAppId = $info.EnvironmentVariables['SteamAppId']
        SteamGameId = $info.EnvironmentVariables['SteamGameId']
        SCRIPTSABER_HARNESS_SESSION = $Directory
        SCRIPTSABER_HARNESS_RUN_DIR = $null
        SCRIPTSABER_HARNESS_RUN_ID = $null
        SCRIPTSABER_HARNESS_READY_TIMEOUT_SECONDS = $ReadyTimeoutSeconds.ToString([Globalization.CultureInfo]::InvariantCulture)
        SCRIPTSABER_HARNESS_CASE_TIMEOUT_SECONDS = $null
        SCRIPTSABER_VERIFY_MENU = $null
    }
    $previous = @{}
    try {
        foreach ($name in $launchEnvironment.Keys) {
            $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
            [Environment]::SetEnvironmentVariable($name, $launchEnvironment[$name], 'Process')
        }
        [ScriptSaber.TestHarness.DetachedProcess]::Start($info.FileName, $info.Arguments, $info.WorkingDirectory, $Directory)
    } finally {
        foreach ($name in $previous.Keys) {
            [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process')
        }
    }
}

function Test-ResidentStopRequested($Session) {
    $signal = Read-JsonFile (Join-Path $Session.directory 'stop.json')
    if ($null -eq $signal) { return $false }
    if ($signal.sessionId -cne $Session.id) {
        throw 'stop.json does not match this resident session.'
    }
    return $true
}

function Assert-ResidentReady($Session, [Diagnostics.Process] $Process, [switch] $AllowStopping) {
    if (Test-ResidentStopRequested $Session) {
        if ($AllowStopping) { return $false }
        throw 'This resident session is stopping.'
    }
    if ($Process.HasExited) {
        if ($AllowStopping -and (Test-ResidentStopRequested $Session)) { return $false }
        throw "The owned Beat Saber process exited with code $($Process.ExitCode)."
    }
    $errorSignal = Read-JsonFile (Join-Path $Session.directory 'error.json')
    if ($errorSignal) {
        Assert-SessionSignal $errorSignal 'error' $Session.id $Process.Id
        throw "The resident harness reported an error: $($errorSignal.error)"
    }
    $ready = Read-JsonFile (Join-Path $Session.directory 'ready.json')
    if ($ready) {
        Assert-SessionSignal $ready 'ready' $Session.id $Process.Id
        if ($ready.phase -cne 'request' -or $ready.gameVersion -cnotmatch '^1\.40\.8(?:_[0-9]+)?$') {
            throw 'ready.json does not identify the expected game version and request phase.'
        }
        return $true
    }
    return $false
}

function Wait-ResidentReady($Session, [Diagnostics.Process] $Process, [int] $TimeoutSeconds) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $vrCheck = $null
    do {
        if ($null -eq $vrCheck -or $vrCheck.ElapsedMilliseconds -ge 1000) {
            Assert-SteamVrStopped
            $vrCheck = [Diagnostics.Stopwatch]::StartNew()
        }
        if (Assert-ResidentReady $Session $Process) { return }
        Start-Sleep -Milliseconds 125
    } while ($timer.Elapsed.TotalSeconds -lt $TimeoutSeconds)
    throw "Timed out after $TimeoutSeconds seconds waiting for ready.json."
}

function Stop-OwnedGame([Diagnostics.Process] $Process, [int] $GraceMilliseconds) {
    if ($Process.HasExited -or $Process.WaitForExit($GraceMilliseconds)) {
        return $false
    }
    try {
        $Process.Kill()
    } catch {
        if (-not $Process.HasExited) { throw }
        return $false
    }
    if (-not $Process.WaitForExit(10000)) {
        throw 'The owned Beat Saber process did not stop.'
    }
    return $true
}

function Stop-ResidentForVr($Summary) {
    # Call after releasing the instance lock. Stop.ps1 takes the lock itself.
    $stop = & (Join-Path $PSScriptRoot 'Stop.ps1') -SessionId $Summary.sessionId -ShutdownTimeoutSeconds 1 | ConvertFrom-Json
    $Summary.sessionStop = $stop
}

function Save-ResidentBsipaLog($Session) {
    $file = Join-Path $Session.instance.directory 'Logs\_latest.log'
    $destination = Join-Path $Session.directory 'bsipa.log'
    if ([IO.File]::Exists($file) -and -not [IO.File]::Exists($destination) -and
        [IO.File]::GetLastWriteTimeUtc($file).ToFileTimeUtc().ToString([Globalization.CultureInfo]::InvariantCulture) -cne $Session.state.bsipaLogStartFileTime) {
        [IO.File]::Copy($file, $destination)
    }
}

function Clear-CompletedPending($Session, [Diagnostics.Process] $Process) {
    $pendingPath = Join-Path $Session.directory 'pending.json'
    $requestPath = Join-Path $Session.directory 'request.json'
    $pending = Read-JsonFile $pendingPath
    if ($pending) {
        if ($pending.sessionId -cne $Session.id -or -not (Test-HarnessId $pending.runId)) {
            throw 'The resident pending run does not match this session.'
        }
        $acceptedPath = Join-Path $Session.directory ('accepted.' + $pending.runId + '.json')
        $runDirectory = Join-Path (Get-HarnessRepository) ('target\harness\runs\' + $pending.runId)
        $run = @{ directory = $runDirectory; runId = $pending.runId; sessionId = $Session.id; gameProcess = $Process }
        if ([IO.File]::Exists($requestPath) -or [IO.File]::Exists($acceptedPath)) {
            $done = Read-Signal $run 'done' '01'
            if ($null -eq $done -or @('passed', 'failed', 'error') -cnotcontains $done.outcome) {
                throw "Resident run $($pending.runId) is still pending. Wait for its done.json or stop this session."
            }
        }
        [IO.File]::Delete($pendingPath)
    }
    if ([IO.File]::Exists($requestPath)) {
        throw 'The resident session already has a request.'
    }
}

function Invoke-ResidentCase(
    $Session,
    [Diagnostics.Process] $Process,
    [string] $InputPath,
    $StableInput,
    [string[]] $RequirePixels,
    [int] $TimeoutSeconds,
    [bool] $MeasureSurface = $false,
    [bool] $ColorOverride = $false,
    [string] $Environment = 'DefaultEnvironment',
    [bool] $ReflectionCheck = $false
) {
    $runId = [Guid]::NewGuid().ToString('N')
    $runDirectory = Join-Path (Get-HarnessRepository) ('target\harness\runs\' + $runId)
    $phase = 'setup'
    $exitCode = 1
    $message = $null
    $failed = @()
    try {
        $null = [IO.Directory]::CreateDirectory($runDirectory)
        Assert-SteamVrStopped
        if (-not (Assert-ResidentReady $Session $Process)) {
            throw 'The resident session has not published ready.json.'
        }
        Clear-CompletedPending $Session $Process
        $phase = 'snapshot'
        $inputSnapshot = Join-Path $runDirectory 'input.scriptsaber'
        if ($null -eq $StableInput) {
            [IO.File]::Copy($InputPath, $inputSnapshot)
        } else {
            [IO.File]::WriteAllBytes($inputSnapshot, $StableInput.bytes)
        }
        $phase = 'request'
        if (Test-SameHarnessPath $InputPath $Session.instance.activeInputPath) {
            if ($StableInput) {
                throw 'Watch a separate .scriptsaber source file. The validation instance active.scriptsaber is the deployment destination.'
            }
        } else {
            Assert-LocalPath $Session.instance.activeInputPath
            Publish-File $inputSnapshot $Session.instance.activeInputPath
        }
        $request = @{
            sessionId = $Session.id
            runId = $runId
            caseId = '01'
            inputPath = $inputSnapshot
            outputDir = $runDirectory
            caseTimeoutSeconds = $TimeoutSeconds
            requirePixels = @($RequirePixels)
            environment = $Environment
        }
        if ($MeasureSurface) { $request.measureSurface = $true }
        if ($ColorOverride) { $request.colorOverride = $true }
        if ($ReflectionCheck) { $request.reflectionCheck = $true }
        Write-JsonFile (Join-Path $runDirectory 'request.json') $request
        Write-JsonFile (Join-Path $Session.directory 'pending.json') @{ sessionId = $Session.id; runId = $runId }
        Write-JsonFile (Join-Path $Session.directory 'request.json') $request

        $run = @{
            directory = $runDirectory
            runId = $runId
            caseId = $request.caseId
            sessionId = $Session.id
            sessionDirectory = $Session.directory
            gameProcess = $Process
        }
        $case = Complete-Case $run $TimeoutSeconds $inputSnapshot $RequirePixels ([ref] $phase) `
            -MeasureSurface $MeasureSurface -ColorOverride $ColorOverride -Environment $Environment -ReflectionCheck $ReflectionCheck
        if ($Process.HasExited) {
            throw 'The resident process exited during the case.'
        }
        Clear-CompletedPending $Session $Process
        $exitCode = $case.exitCode
        $message = $case.message
        $failed = $case.failedAssertions
    } catch {
        $message = $_.Exception.Message
        if (Test-VrBusyError $_) {
            $phase = 'vr-busy'
            $exitCode = $vrBusyExitCode
        }
    }
    $summary = [ordered]@{
        ok = $exitCode -eq 0
        sessionId = $Session.id
        processId = $Process.Id
        runId = $runId
        caseId = '01'
        runDirectory = $runDirectory
        phase = $phase
        exitCode = $exitCode
        failedAssertions = @($failed)
    }
    if ($message) { $summary.message = $message }
    Add-RunArtifacts $summary $motionImages @()
    return $summary
}

function Read-WatchInput([string] $InputPath) {
    try {
        $bytes = [IO.File]::ReadAllBytes($InputPath)
    } catch {
        $inner = $_.Exception.InnerException
        if ($inner -is [IO.FileNotFoundException] -or $inner -is [IO.DirectoryNotFoundException] -or
            ($inner -is [IO.IOException] -and ($inner.HResult -band 0xFFFF) -in @(32, 33))) {
            # Editors can briefly remove or exclusively lock a file during save.
            return
        }
        throw
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        return @{ bytes = $bytes; sha256 = [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-', '') }
    } finally {
        $sha.Dispose()
    }
}
