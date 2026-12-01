$utf8 = [System.Text.UTF8Encoding]::new($false)
$motionImages = @('front-01.png', 'frame.png', 'front-03.png', 'oblique-01.png', 'oblique-02.png', 'oblique-03.png')

function Resolve-FileSystemPath([string] $Path) {
    $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
}

function Assert-LocalPath([string] $Path) {
    for ($current = $Path; $current; $current = [IO.Path]::GetDirectoryName($current)) {
        $item = Get-Item -LiteralPath $current -Force -ErrorAction SilentlyContinue
        if ($null -ne $item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "A game or deployment path traverses a reparse point: $current"
        }
    }
}

function Initialize-HarnessWindowsInterop {
    if (-not ('ScriptSaber.TestHarness.PathIdentity' -as [type])) {
        Add-Type -Path (Join-Path $PSScriptRoot 'WindowsInterop.cs')
    }
}

function Test-SameHarnessPath([string] $First, [string] $Second) {
    if ([IO.Path]::GetFullPath($First) -eq [IO.Path]::GetFullPath($Second)) {
        return $true
    }
    Initialize-HarnessWindowsInterop
    return [ScriptSaber.TestHarness.PathIdentity]::AreSame($First, $Second)
}

function Test-SameHarnessExecutable([string] $First, [string] $Second) {
    if (-not $First -or -not $Second -or
        -not (Test-SameHarnessPath ([IO.Path]::GetDirectoryName($First)) ([IO.Path]::GetDirectoryName($Second)))) {
        return $false
    }
    return [IO.Path]::GetFileName($First) -eq [IO.Path]::GetFileName($Second) -or
        (Test-SameHarnessPath $First $Second)
}

function Assert-GameStopped([string] $Executable) {
    foreach ($candidate in @(Get-Process -Name 'Beat Saber' -ErrorAction SilentlyContinue)) {
        if (-not $candidate.HasExited) {
            $candidatePath = $candidate.Path
            if (-not $candidatePath -or (Test-SameHarnessExecutable $candidatePath $Executable)) {
                throw "Close the existing Beat Saber process before deploying to this instance (PID $($candidate.Id))."
            }
        }
    }
}

function Invoke-Build([string] $Tool, [string[]] $Arguments, [string] $LogPath) {
    $command = Get-Command -Name $Tool -CommandType Application
    $ErrorActionPreference = 'Continue'
    & $command.Source @Arguments 2>&1 | Out-File -LiteralPath $LogPath -Encoding utf8 -Width 32768
    if ($LASTEXITCODE -ne 0) {
        throw "$Tool exited with code $LASTEXITCODE. See $LogPath."
    }
}

function Publish-File([string] $Source, [string] $Destination) {
    $directory = [IO.Path]::GetDirectoryName($Destination)
    $null = [IO.Directory]::CreateDirectory($directory)
    $temporary = Join-Path $directory ('.scriptsaber-' + [Guid]::NewGuid().ToString('N') + '.tmp')
    try {
        [IO.File]::Copy($Source, $temporary)
        if ([IO.File]::Exists($Destination)) {
            [IO.File]::Replace($temporary, $Destination, [NullString]::Value)
        } else {
            [IO.File]::Move($temporary, $Destination)
        }
    } finally {
        [IO.File]::Delete($temporary)
    }
}

function Write-JsonFile([string] $Path, $Data) {
    $temporary = $Path + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
    try {
        [IO.File]::WriteAllText($temporary, ($Data | ConvertTo-Json -Depth 12), $utf8)
        [IO.File]::Move($temporary, $Path)
    } finally {
        [IO.File]::Delete($temporary)
    }
}

function Read-JsonFile([string] $Path) {
    if ([IO.File]::Exists($Path)) {
        ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($Path, $utf8))
    }
}

function Test-Integer($Value) {
    return $Value -is [int] -or $Value -is [long]
}

function Assert-SessionSignal($Signal, [string] $Name, [string] $ExpectedSessionId, [int] $ExpectedProcessId) {
    if ($Signal.sessionId -cne $ExpectedSessionId -or
        -not (Test-Integer $Signal.processId) -or $Signal.processId -ne $ExpectedProcessId) {
        throw "$Name.json does not match session $ExpectedSessionId and Beat Saber PID $ExpectedProcessId."
    }
}

function Read-Signal($Run, [string] $Name, [string] $ExpectedCaseId) {
    $signal = Read-JsonFile (Join-Path $Run.directory ($Name + '.json'))
    if ($null -eq $signal) {
        return
    }
    if ($signal.runId -cne $Run.runId) {
        throw "$Name.json does not match run $($Run.runId)."
    }
    if ($ExpectedCaseId -and ($signal.caseId -isnot [string] -or $signal.caseId -cne $ExpectedCaseId)) {
        throw "$Name.json does not match case $ExpectedCaseId."
    }
    if ($Run.sessionId) {
        Assert-SessionSignal $signal $Name $Run.sessionId $Run.gameProcess.Id
    }
    return $signal
}

function Assert-Artifacts([string] $Directory, $Done, [string[]] $Expected) {
    if ($Done.artifacts -isnot [array] -or $Done.artifacts.Count -ne $Expected.Count) {
        throw "done.json must list these artifacts: $($Expected -join ', ')."
    }
    foreach ($artifact in $Expected) {
        $file = [IO.FileInfo]::new((Join-Path $Directory $artifact))
        if ($Done.artifacts -cnotcontains $artifact -or -not $file.Exists -or $file.Length -eq 0) {
            throw "A required artifact is missing from done.json or the run directory: $artifact"
        }
    }
}

function Test-FiniteNumber($Value) {
    return ($Value -is [double] -or $Value -is [decimal] -or (Test-Integer $Value)) -and
        -not [double]::IsNaN($Value) -and -not [double]::IsInfinity($Value)
}

function Assert-ObservationVector($Vector, [int] $Length, [string] $Name) {
    if ($Vector -isnot [array] -or $Vector.Count -ne $Length) {
        throw "The successful result is missing the observed $Name vector."
    }
    foreach ($component in $Vector) {
        if (-not (Test-FiniteNumber $component)) {
            throw "The successful result has an invalid $Name component."
        }
    }
}

function Assert-RequiredPixels([string[]] $Parts) {
    for ($index = 0; $index -lt $Parts.Count; $index++) {
        if ($Parts[$index] -cnotmatch '\A(blade|grip)\..+\z') {
            throw 'RequirePixels entries must be blade.<name> or grip.<name>.'
        }
        for ($other = $index + 1; $other -lt $Parts.Count; $other++) {
            if ($Parts[$index] -ceq $Parts[$other]) {
                throw "RequirePixels repeats the part $($Parts[$index])."
            }
        }
    }
}

function Assert-MotionFrameIdentity($Frame, [int] $Index) {
    $phases = @(0.22, 0.50, 0.78)
    $sample = $Index % $phases.Count + 1
    $view = if ($Index -lt $phases.Count) { 'front' } else { 'oblique' }
    if ($Index -ge $motionImages.Count -or $Frame.image -cne $motionImages[$Index] -or $Frame.view -cne $view -or
        -not (Test-Integer $Frame.sample) -or $Frame.sample -ne $sample -or
        -not (Test-FiniteNumber $Frame.phase) -or [math]::Abs($Frame.phase - $phases[$sample - 1]) -gt 0.00001) {
        throw "The successful result has an invalid image, view, or phase for motion sample $Index."
    }
    foreach ($field in @('width', 'height')) {
        if (-not (Test-Integer $Frame.$field) -or $Frame.$field -le 0) {
            throw "The successful result is missing motion sample $Index.$field."
        }
    }
}

function Assert-MotionFrames($Frames, $Observed) {
    $lastFrame = 0
    $lastElapsed = 0.0
    for ($index = 0; $index -lt $Frames.Count; $index++) {
        $frame = $Frames[$index]
        Assert-MotionFrameIdentity $frame $index
        if ($frame.sample -eq 1) { $lastElapsed = 0.0 }
        if (-not (Test-Integer $frame.frame) -or $frame.frame -le $lastFrame -or
            -not (Test-FiniteNumber $frame.unscaledFrameMilliseconds) -or $frame.unscaledFrameMilliseconds -le 0 -or
            -not (Test-FiniteNumber $frame.elapsedMilliseconds) -or $frame.elapsedMilliseconds -le $lastElapsed) {
            throw "The successful result has an invalid time for motion sample $index."
        }
        Assert-ObservationVector $frame.cameraPositionWorld 3 "$($frame.image).cameraPositionWorld"
        Assert-ObservationVector $frame.cameraRotationWorld 4 "$($frame.image).cameraRotationWorld"
        $lastElapsed = $frame.elapsedMilliseconds
        $lastFrame = $frame.frame
        foreach ($side in @('left', 'right')) {
            $saber = $frame.$side
            $name = "$($frame.image).$side"
            if ($saber.trails -isnot [array]) {
                throw "The successful result is missing the observed trails at $name."
            }
            foreach ($trail in $saber.trails) {
                foreach ($field in @('name', 'kind', 'rendererInstanceId', 'meshInstanceId', 'sampleCount', 'rendererShown', 'lengthMm', 'widthMm')) {
                    if ($null -eq $trail.$field) {
                        throw "The observed trail at $name is missing $field."
                    }
                }
                Assert-ObservationVector $trail.colorRgba 4 "$name.trail.colorRgba"
            }
            foreach ($field in @('gameBladeInViewport', 'gameBladeTracksMovement')) {
                if ($saber.$field -isnot [bool] -or -not $saber.$field) {
                    throw "The successful result is missing or contradicts $name.$field."
                }
            }
            foreach ($field in @('gameBladeBaseWorld', 'gameBladeTipWorld', 'gameBladeBaseViewport', 'gameBladeTipViewport')) {
                Assert-ObservationVector $saber.$field 3 "$name.$field"
            }
            foreach ($field in @('gameBladeSpeedMetresPerSecond', 'gameBladeMovementTimeSeconds')) {
                if (-not (Test-FiniteNumber $saber.$field) -or $saber.$field -le 0) {
                    throw "The successful result has an invalid $name.$field."
                }
            }
            if (-not (Test-Integer $saber.replacementRendererCount) -or $saber.replacementRendererCount -le 0) {
                throw "The successful result does not contain replacement renderers at $name."
            }
        }
    }
    $primary = $Frames[1]
    if ($primary.frame -ne $Observed.frame -or $primary.width -ne $Observed.width -or $primary.height -ne $Observed.height) {
        throw 'The observed frame metadata does not match frame.png.'
    }
}

function Assert-CaseResult($Result, $Done, [string] $InputSnapshot, [int] $ProcessId, [string[]] $RequirePixels) {
    if (@('passed', 'failed') -cnotcontains $Result.outcome -or $Done.outcome -cne $Result.outcome) {
        throw 'result.json and done.json have inconsistent outcomes.'
    }
    $failed = @()
    foreach ($assertion in $Result.assertions.PSObject.Properties) {
        if ($assertion.Value -isnot [bool]) {
            throw "result.json does not contain a Boolean assertion for $($assertion.Name)."
        }
        if (-not $assertion.Value) {
            $failed += $assertion.Name
        }
    }
    $gameErrors = $Result.gameErrors
    if ($gameErrors -isnot [array] -or $Result.warnings -isnot [array] -or $Result.frames -isnot [array]) {
        throw 'result.json is missing the gameErrors, warnings, or frames array.'
    }
    foreach ($gameError in $gameErrors) {
        if ($gameError -isnot [pscustomobject] -or
            $gameError.phase -isnot [string] -or [string]::IsNullOrWhiteSpace($gameError.phase) -or
            $gameError.severity -isnot [string] -or [string]::IsNullOrWhiteSpace($gameError.severity) -or
            $gameError.message -isnot [string]) {
            throw 'result.json contains an invalid gameErrors entry.'
        }
    }
    if ($Result.assertions.noGameErrors -ne ($gameErrors.Count -eq 0)) {
        throw 'The noGameErrors assertion disagrees with the gameErrors array.'
    }
    if (($Result.outcome -ceq 'passed') -ne ($failed.Count -eq 0)) {
        throw 'The reported outcome disagrees with the assertion values.'
    }

    $images = @()
    foreach ($frame in $Result.frames) {
        if ($frame.image -isnot [string] -or $motionImages -cnotcontains $frame.image -or $images -ccontains $frame.image) {
            throw 'result.json contains an unknown or duplicated capture file.'
        }
        $images += $frame.image
    }
    if ($Result.assertions.motionFrames -and $images.Count -ne $motionImages.Count) {
        throw 'The motionFrames assertion disagrees with the frames array.'
    }
    $observed = $Result.observed
    $reportedPixels = @($observed.requirePixels)
    if ($null -eq $observed.requirePixels -or $reportedPixels.Count -ne $RequirePixels.Count -or
        (Compare-Object -CaseSensitive $reportedPixels $RequirePixels)) {
        throw 'The result does not identify the requested pixel parts.'
    }
    if ($observed.scene -cne 'StandardGameplay' -or $observed.mode -cne 'Solo' -or
        $observed.song -cne 'ScriptSaber Harness' -or $observed.characteristic -cne 'Standard' -or
        $observed.difficulty -cne 'Normal' -or $observed.environment -cne 'DefaultEnvironment') {
        throw 'The result does not identify the expected solo fixture.'
    }
    if ($observed.fpfc -isnot [bool] -or -not $observed.fpfc -or
        -not (Test-Integer $observed.processId) -or $observed.processId -ne $ProcessId -or
        -not (Test-Integer $Result.processId) -or $Result.processId -ne $ProcessId -or
        -not (Test-Integer $Done.processId) -or $Done.processId -ne $ProcessId) {
        throw 'The result does not identify the owned FPFC process.'
    }
    $expectedHash = (Get-FileHash -LiteralPath $InputSnapshot -Algorithm SHA256).Hash
    if (-not (Test-Integer $observed.sourceReads) -or $observed.sourceReads -lt 0 -or
        $observed.expectedInputSha256 -ne $expectedHash -or
        $Result.inputSha256 -ne $observed.inputSha256 -or $Done.inputSha256 -ne $observed.inputSha256 -or
        $Result.assertions.inputMatchesRequest -ne ($observed.sourceReads -eq 1 -and $observed.inputSha256 -eq $expectedHash)) {
        throw 'The observed input SHA-256 is inconsistent with the result, completion, or input assertion.'
    }
    if ($failed.Count -ne 0) {
        return $failed
    }
    foreach ($name in @('levelId', 'environmentScene', 'camera')) {
        $value = $observed.$name
        if ($value -isnot [string] -or [string]::IsNullOrWhiteSpace($value)) {
            throw "The successful result is missing the observed $name."
        }
    }
    foreach ($name in @('frame', 'width', 'height')) {
        $value = $observed.$name
        if (-not (Test-Integer $value) -or $value -le 0) {
            throw "The successful result is missing the observed $name."
        }
    }
    if ($null -eq $observed.expectedParts) {
        throw 'The successful result does not identify the expected parts.'
    }
    if ($observed.appliedInputSha256 -ne $expectedHash) {
        throw 'The successful result does not identify the input applied to the displayed mesh.'
    }
    Assert-MotionFrames $Result.frames $observed
}

function Wait-Signal(
    $Run,
    [string] $Name,
    [string] $ExpectedCaseId,
    [Diagnostics.Stopwatch] $Timer,
    [int] $TimeoutSeconds
) {
    $processExited = $false
    do {
        $signal = Read-Signal $Run $Name $ExpectedCaseId
        $harnessError = Read-Signal $Run 'error'
        if ($harnessError) {
            $errorMessage = $harnessError.error
            if ($errorMessage -isnot [string] -or [string]::IsNullOrWhiteSpace($errorMessage)) {
                throw 'error.json is missing the error message.'
            }
            if ($null -ne $harnessError.caseId -and
                ($harnessError.caseId -isnot [string] -or $harnessError.caseId -cne $Run.caseId)) {
                throw "error.json does not match case $($Run.caseId)."
            }
            $errorDone = Read-Signal $Run 'done' $Run.caseId
            if ($errorDone) {
                if ($errorDone.outcome -cne 'error') {
                    throw 'error.json and done.json have inconsistent outcomes.'
                }
                $failureArtifacts = @('error.json', 'harness.log')
                foreach ($artifact in (@('result.json') + $motionImages)) {
                    if ([IO.File]::Exists((Join-Path $Run.directory $artifact))) {
                        $failureArtifacts += $artifact
                    }
                }
                Assert-Artifacts $Run.directory $errorDone $failureArtifacts
                throw "The game-side harness reported an error: $errorMessage"
            }
        } elseif ($signal) {
            return $signal
        }
        if ($Run.sessionDirectory) {
            $sessionError = Read-JsonFile (Join-Path $Run.sessionDirectory 'error.json')
            if ($sessionError) {
                Assert-SessionSignal $sessionError 'error' $Run.sessionId $Run.gameProcess.Id
                throw "The resident harness reported an error: $($sessionError.error)"
            }
        }
        if ($processExited) {
            if ($harnessError) {
                throw "Beat Saber exited with code $($Run.gameProcess.ExitCode) before publishing done.json. Game-side error: $errorMessage"
            }
            throw "Beat Saber exited with code $($Run.gameProcess.ExitCode) before writing $Name.json."
        }
        # A process can publish its last signal between the file check and exit.
        $processExited = $Run.gameProcess.HasExited
        if (-not $processExited) {
            Start-Sleep -Milliseconds 125
        }
    } while ($processExited -or $Timer.Elapsed.TotalSeconds -lt $TimeoutSeconds)
    if ($harnessError) {
        throw "Timed out waiting for done.json after the game-side error: $errorMessage"
    }
    throw "Timed out after $TimeoutSeconds seconds waiting for $Name.json."
}

function Complete-Case($Run, [int] $TimeoutSeconds, $InputSnapshot, [string[]] $RequirePixels, [ref] $Phase) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $Phase.Value = 'result'
    $result = Wait-Signal $Run 'result' $Run.caseId $timer $TimeoutSeconds
    $Phase.Value = 'done'
    $done = Wait-Signal $Run 'done' $Run.caseId $timer $TimeoutSeconds
    $failed = @(Assert-CaseResult $result $done $InputSnapshot $Run.gameProcess.Id $RequirePixels)
    $expectedArtifacts = @('result.json', 'harness.log')
    foreach ($frame in $result.frames) {
        $expectedArtifacts += $frame.image
    }
    if ($expectedArtifacts -ccontains 'frame.png') {
        if ($result.screenshot -cne 'frame.png') {
            throw 'result.json does not identify the captured frame.png.'
        }
    } elseif ($result.outcome -ceq 'passed' -or -not [string]::IsNullOrEmpty($result.screenshot) -or
        [IO.File]::Exists((Join-Path $Run.directory 'frame.png'))) {
        throw 'result.json does not identify the captured frame.png.'
    }
    foreach ($image in $motionImages) {
        if ($expectedArtifacts -cnotcontains $image -and [IO.File]::Exists((Join-Path $Run.directory $image))) {
            throw "Unexpected capture file outside the result metadata: $image"
        }
    }
    Assert-Artifacts $Run.directory $done $expectedArtifacts
    if ($result.outcome -ceq 'passed') {
        $Phase.Value = 'complete'
        return @{ exitCode = 0; message = $null; failedAssertions = @() }
    }
    $Phase.Value = 'assertions'
    return @{
        exitCode = 2
        message = 'The game-side assertions failed. See result.json.'
        failedAssertions = $failed
    }
}

function Get-HarnessRepository {
    if ($env:OS -ne 'Windows_NT') {
        throw 'Run this script with Windows PowerShell.'
    }
    [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
}

function Get-HarnessInstance([string] $Directory) {
    if ([string]::IsNullOrWhiteSpace($Directory)) {
        throw 'Specify -BeatSaberDir for a dedicated Beat Saber validation instance.'
    }
    $directory = (Resolve-FileSystemPath $Directory).TrimEnd('\', '/')
    if ($directory -notmatch '^[a-z]:\\' -or $directory -match '\\steamapps\\common(?:\\|$)') {
        throw 'Use a dedicated instance on a local Windows drive outside steamapps\common.'
    }
    $executable = Join-Path $directory 'Beat Saber.exe'
    $marker = Join-Path $directory '.scriptsaber-harness-instance'
    $lockPath = Join-Path $directory '.scriptsaber-harness.lock'
    $activeInputPath = Join-Path $directory 'UserData\ScriptSaber\active.scriptsaber'
    foreach ($item in @($executable, $marker, $lockPath, $activeInputPath)) {
        Assert-LocalPath $item
    }
    if (-not [IO.File]::Exists($executable)) {
        throw "Beat Saber.exe was not found in $directory."
    }
    if (-not [IO.File]::Exists($marker) -or [IO.File]::ReadAllText($marker).Trim() -cne 'ScriptSaber TestHarness') {
        throw "Mark the dedicated validation copy with a .scriptsaber-harness-instance file containing 'ScriptSaber TestHarness'."
    }
    return @{
        directory = $directory
        executable = $executable
        lockPath = $lockPath
        activeInputPath = $activeInputPath
    }
}

function Open-InstanceLock([string] $Path, [int] $TimeoutSeconds = 0, [switch] $Try) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        try {
            return [IO.File]::Open($Path, 'OpenOrCreate', 'ReadWrite', 'None')
        } catch {
            $inner = $_.Exception.InnerException
            if ($inner -isnot [IO.IOException] -or ($inner.HResult -band 0xFFFF) -ne 32) {
                throw
            }
            if ($Try) { return }
            if ($timer.Elapsed.TotalSeconds -ge $TimeoutSeconds) {
                throw 'Another TestHarness command is operating on this instance.'
            }
            Start-Sleep -Milliseconds 125
        }
    } while ($true)
}

function Get-HarnessInputPath([string] $Path) {
    if ([string]::IsNullOrWhiteSpace($Path)) {
        return (Join-Path (Get-HarnessRepository) 'examples\compact-prism-core.scriptsaber')
    }
    Resolve-FileSystemPath $Path
}

function Install-Harness($Instance, [string] $LogDirectory, [string] $InputSnapshot, [ref] $Phase) {
    $repo = Get-HarnessRepository
    $pathExtBefore = $env:PATHEXT
    Push-Location -LiteralPath $repo
    try {
        if (($env:PATHEXT -split ';') -notcontains '.EXE') {
            $env:PATHEXT = '.COM;.EXE;.BAT;.CMD;' + $env:PATHEXT
        }
        $Phase.Value = 'build-rust'
        Invoke-Build 'cargo.exe' @('build', '--offline', '--locked', '--release', '--target', 'x86_64-pc-windows-msvc') (Join-Path $LogDirectory 'cargo.log')
        $Phase.Value = 'build-dotnet'
        Invoke-Build 'dotnet.exe' @('build', 'ScriptSaber.sln', '-c', 'Release', "-p:BeatSaberDir=$($Instance.directory)") (Join-Path $LogDirectory 'dotnet.log')
    } finally {
        $env:PATHEXT = $pathExtBefore
        Pop-Location
    }

    $Phase.Value = 'deploy'
    Assert-GameStopped $Instance.executable
    $fixture = Join-Path $PSScriptRoot 'fixtures\ScriptSaber Harness'
    $levelDirectory = 'Beat Saber_Data\CustomLevels\ScriptSaber Harness'
    $deployment = [ordered]@{
        'Plugins\ScriptSaber.dll' = Join-Path $repo 'src\BeatSaberMod\bin\Release\net472\ScriptSaber.dll'
        'Plugins\ScriptSaber.TestHarness.dll' = Join-Path $repo 'tests\ScriptSaber.TestHarness\bin\Release\net472\ScriptSaber.TestHarness.dll'
        'Libs\Native\scriptsaber_core.dll' = Join-Path $repo 'target\x86_64-pc-windows-msvc\release\scriptsaber_core.dll'
    }
    if ($InputSnapshot) {
        $deployment['UserData\ScriptSaber\active.scriptsaber'] = $InputSnapshot
    }
    foreach ($name in @('Info.dat', 'NormalStandard.dat', 'silence.ogg', 'cover.png')) {
        $deployment[(Join-Path $levelDirectory $name)] = Join-Path $fixture $name
    }
    foreach ($entry in $deployment.GetEnumerator()) {
        Assert-LocalPath (Join-Path $Instance.directory $entry.Key)
        if (-not [IO.File]::Exists($entry.Value)) {
            throw "A required deploy file is missing: $($entry.Value)"
        }
    }
    foreach ($entry in $deployment.GetEnumerator()) {
        Publish-File $entry.Value (Join-Path $Instance.directory $entry.Key)
    }
}

function New-HarnessStartInfo($Instance, [string] $UnityLog) {
    $startInfo = [Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $Instance.executable
    $startInfo.WorkingDirectory = $Instance.directory
    $startInfo.UseShellExecute = $false
    $startInfo.Arguments = 'fpfc --no-yeet -screen-fullscreen 0 -screen-width 1280 -screen-height 720 -logFile "{0}"' -f $UnityLog
    $startInfo.EnvironmentVariables['SteamAppId'] = '620980'
    $startInfo.EnvironmentVariables['SteamGameId'] = '620980'
    return $startInfo
}

function Get-HarnessArtifacts([string] $Directory) {
    $artifacts = @{}
    foreach ($artifact in (@(
        'input.scriptsaber', 'cargo.log', 'dotnet.log', 'unity.log', 'bsipa.log', 'harness.log',
        'game.stdout.log', 'game.stderr.log', 'ready.json', 'request.json', 'result.json',
        'done.json', 'error.json', 'session.json', 'stop.json', 'shutdown.json'
    ) + $motionImages)) {
        $artifactPath = Join-Path $Directory $artifact
        if ([IO.File]::Exists($artifactPath)) {
            $artifacts[$artifact] = $artifactPath
        }
    }
    return $artifacts
}

function Write-HarnessSummary($Summary) {
    $encodingBefore = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = $utf8
        Write-Output ($Summary | ConvertTo-Json -Depth 12 -Compress)
    } finally {
        [Console]::OutputEncoding = $encodingBefore
    }
}

function Add-RunArtifacts($Summary, [string[]] $AdditionalExpected, [string[]] $CleanupMessages) {
    $directory = $Summary.runDirectory
    if (-not $directory -or -not [IO.Directory]::Exists($directory)) {
        return
    }
    $artifacts = Get-HarnessArtifacts $directory
    $Summary.artifacts = $artifacts
    if ($Summary.exitCode -ne 0) {
        $diagnosticsPath = Join-Path $directory 'diagnostics.json'
        try {
            $expected = @('input.scriptsaber', 'request.json', 'result.json', 'done.json', 'harness.log') + $AdditionalExpected
            Write-JsonFile $diagnosticsPath @{
                run = $Summary
                missingArtifacts = @($expected | Where-Object { -not $artifacts.ContainsKey($_) })
                cleanupMessages = $CleanupMessages
            }
            $Summary.diagnosticsPath = $diagnosticsPath
        } catch {
            $Summary.diagnosticsError = $_.Exception.Message
        }
    }
}
