$utf8 = [System.Text.UTF8Encoding]::new($false)
$menuImages = @('menu-left.png', 'menu-mods.png', 'viewer-left.png', 'viewer-main.png', 'viewer-right.png',
    'viewer-solo.png', 'viewer-main-model.png', 'viewer-solo-model.png', 'source-main.png', 'source-main-model.png', 'source-right.png')
$menuPaneModes = @('section', 'texture', 'material')
$menuPaneImages = @($menuPaneModes | ForEach-Object { "source-$_.png" })
$menuOffImage = 'gameplay-mod-off.png'
$handheldImages = @('menu-handheld.png', 'menu-handheld-blades.png', 'menu-handheld-trails.png', 'menu-pointer.png')
$motionImages = @('front-01.png', 'frame.png', 'front-03.png', 'oblique-01.png', 'oblique-02.png', 'oblique-03.png')
$reflectionImagePattern = '^reflection-(menu|gameplay)-[0-9]+-mip[0-9]+\.png\z'
$surfaceReflectionMenuImage = 'surface-reflection-menu-model.png'

function Get-SurfaceReflectionImages([string] $Stage) {
    "surface-reflection-$Stage-cube.png"
    "surface-reflection-$Stage-hemisphere.png"
}

function Get-ReflectionImages([string] $Directory) {
    [IO.Directory]::EnumerateFiles($Directory, 'reflection-*.png') | ForEach-Object {
        $name = [IO.Path]::GetFileName($_)
        if ($name -cmatch $reflectionImagePattern) { $name }
    }
}

function Get-EventImages([string] $Check) {
    $steps = if ($Check -ceq 'FullCombo') {
        @('initial', 'left-cut', 'right-cut', 'full-combo')
    } else {
        @('initial', 'left-cut', 'right-cut', 'wrong-direction', 'wrong-hand', 'both-errors', 'bomb',
            'right-repeat', 'miss', 'paused', 'paused-held', 'resumed', 'seek', 'before-restart', 'restart')
    }
    foreach ($step in $steps) { 'events-' + $step + '.png' }
}

$eventImages = @((Get-EventImages 'Cuts') + (Get-EventImages 'FullCombo') | Sort-Object -Unique)

function Resolve-FileSystemPath([string] $Path) {
    $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
}

function Assert-LocalPath([string] $Path) {
    Initialize-HarnessWindowsInterop
    [ScriptSaber.TestHarness.Execution.LocalPathGuard]::AssertLocalPathNoFollow($Path)
}

function Initialize-HarnessWindowsInterop {
    if (-not ('ScriptSaber.TestHarness.PathIdentity' -as [type])) {
        Add-Type -Path (Join-Path $PSScriptRoot 'WindowsInterop.cs')
    }
    if (-not ('ScriptSaber.TestHarness.Execution.LocalPathGuard' -as [type])) {
        $guardPath = Join-Path (Get-HarnessRepository) 'mod\ScriptSaber.TestHarness\Execution\LocalPathGuard.cs'
        Add-Type -Path $guardPath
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

# Detect vrmonitor or vrcompositor before starting or while waiting on a harness game.
# FPFC's XR initialization starts vrserver, which can outlive the game, so it is excluded.
$steamVrProcessNames = @('vrmonitor', 'vrcompositor')
$vrBusyExitCode = 3

function Assert-SteamVrStopped {
    $running = @(Get-Process -Name $steamVrProcessNames -ErrorAction SilentlyContinue |
        ForEach-Object { $_.ProcessName } | Sort-Object -Unique)
    if ($running.Count -or ($harnessVrSignal -and [IO.Directory]::Exists($harnessVrSignal))) {
        if ($harnessVrSignal -and $running.Count) {
            [IO.Directory]::CreateDirectory($harnessVrSignal) | Out-Null
        }
        $exception = [InvalidOperationException]::new(
            "SteamVR processes detected ($($running -join ', ')). TestHarness is stopping the run.")
        $exception.Data['ScriptSaberVrBusy'] = $true
        throw $exception
    }
}

function Test-VrBusyError($ErrorRecord) {
    return $ErrorRecord.Exception.Data['ScriptSaberVrBusy'] -eq $true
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
            # Scanners can briefly hold a file the game has just released.
            for ($attempt = 1; ; $attempt++) {
                try {
                    [IO.File]::Replace($temporary, $Destination, [NullString]::Value)
                    break
                } catch [IO.IOException] {
                    if ($attempt -ge 20) { throw }
                    Start-Sleep -Milliseconds 250
                }
            }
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

function Assert-PartPixels($Pixels, [string] $Name, [long] $FramePixels) {
    if (-not (Test-Integer $Pixels.sampleCount) -or $Pixels.sampleCount -le 0 -or $Pixels.sampleCount -gt $FramePixels -or
        -not (Test-Integer $Pixels.whitePixelCount) -or $Pixels.whitePixelCount -lt 0 -or
        $Pixels.whitePixelCount -gt $Pixels.sampleCount -or -not (Test-FiniteNumber $Pixels.meanLuma)) {
        throw "The successful result is missing valid $Name pixel measurements."
    }
    Assert-ObservationVector $Pixels.meanRgb 3 "$Name.meanRgb"
    foreach ($value in $Pixels.meanRgb) {
        if ($value -lt 0 -or $value -gt 1) {
            throw "The $Name mean RGB measurement is outside 0 through 1."
        }
    }
    $luma = 0.2126 * $Pixels.meanRgb[0] + 0.7152 * $Pixels.meanRgb[1] + 0.0722 * $Pixels.meanRgb[2]
    if ([math]::Abs($Pixels.meanLuma - $luma) -gt 0.000001) {
        throw "The $Name mean luma disagrees with the measured RGB."
    }
}

function Assert-MaterialMatch($Part, [string] $Name) {
    Assert-ObservationVector $Part.expectedMaterialRgba 4 "$Name.expectedMaterialRgba"
    Assert-ObservationVector $Part.materialRgba 4 "$Name.materialRgba"
    for ($channel = 0; $channel -lt 4; $channel++) {
        $expected = $Part.expectedMaterialRgba[$channel]
        if ([math]::Abs($Part.materialRgba[$channel] - $expected) -gt [math]::Max(1.0, [math]::Abs($expected)) * 0.00001) {
            throw "The measured $Name material differs from its expected RGBA."
        }
    }
}

function Assert-Surface($Surface, [string] $Name) {
    if ($null -eq $Surface -or $Surface.matches -isnot [bool] -or -not $Surface.matches) {
        throw "The successful result does not show the expected surface properties at $Name."
    }
    $fields = @('stripeParams', 'stripeColorA', 'stripeColorB', 'colorNoiseParams', 'colorNoiseSeed',
        'normalNoiseParams', 'normalNoiseSeed', 'optics')
    foreach ($field in $fields) {
        Assert-ObservationVector $Surface.observed.$field 4 "$Name.surface.observed.$field"
        Assert-ObservationVector $Surface.expected.$field 4 "$Name.surface.expected.$field"
        for ($index = 0; $index -lt 4; $index++) {
            $expected = $Surface.expected.$field[$index]
            if ([math]::Abs($Surface.observed.$field[$index] - $expected) -gt
                [math]::Max([math]::Abs($expected) * 0.00001, 0.0000001)) {
                throw "The observed $Name.surface.$field disagrees with the expected value."
            }
        }
    }
    foreach ($field in @('unlit', 'emission', 'bloom')) {
        $expected = $Surface.expected.$field
        if (-not (Test-FiniteNumber $expected) -or -not (Test-FiniteNumber $Surface.observed.$field) -or
            [math]::Abs($Surface.observed.$field - $expected) -gt [math]::Max([math]::Abs($expected) * 0.00001, 0.0000001)) {
            throw "The observed $Name.surface.$field disagrees with the expected value."
        }
    }
}

function Assert-Stripes($Stripes, [string] $Name) {
    if ($null -eq $Stripes) {
        return
    }
    if ($Stripes.applicable -isnot [bool]) {
        throw "The successful result is missing the stripe applicability at $Name."
    }
    if (-not $Stripes.applicable) {
        return
    }
    if (-not (Test-Integer $Stripes.requiredPairs) -or $Stripes.requiredPairs -lt 0 -or
        -not (Test-Integer $Stripes.pairs) -or $Stripes.pairs -lt 0 -or
        -not (Test-Integer $Stripes.contrastingPairs) -or $Stripes.contrastingPairs -lt 0 -or
        -not (Test-FiniteNumber $Stripes.lightLuma) -or $Stripes.lightLuma -gt 1 -or
        -not (Test-FiniteNumber $Stripes.darkLuma) -or $Stripes.darkLuma -lt 0 -or
        $Stripes.matches -isnot [bool] -or -not $Stripes.matches) {
        throw "The successful result does not show the expected alternating stripes at $Name."
    }
    if ($Stripes.pairs -lt $Stripes.requiredPairs -or
        $Stripes.contrastingPairs -lt [math]::Ceiling($Stripes.pairs * 2.0 / 3.0) -or
        $Stripes.lightLuma - $Stripes.darkLuma -lt 0.04) {
        throw "The measured stripes at $Name disagree with the required contrast."
    }
}

function Assert-Parts($Frames, $ExpectedParts, [string[]] $RequirePixels) {
    $expected = @($ExpectedParts)
    foreach ($frame in $Frames) {
        foreach ($side in @('left', 'right')) {
            if ($frame.$side.parts -isnot [array] -or $frame.$side.parts.Count -ne $expected.Count -or
                $frame.$side.replacementRendererCount -ne $expected.Count -or
                $frame.$side.standardRenderersHidden -cne $true) {
                throw "The observed renderers at $($frame.image).$side differ from the expected parts."
            }
        }
    }
    $firstLeft = @($Frames[0].left.parts)
    $firstRight = @($Frames[0].right.parts)
    for ($index = 0; $index -lt $expected.Count; $index++) {
        foreach ($frame in $Frames) {
            foreach ($side in @('left', 'right')) {
                $name = "$($frame.image).$side.$($expected[$index].name)"
                $parts = @($frame.$side.parts)
                $part = $parts[$index]
                if ($part.name -cne $expected[$index].name -or $part.kind -cne $expected[$index].kind) {
                    throw "The observed part order differs from the core at $name."
                }
                if ($part.geometryMatches -isnot [bool] -or -not $part.geometryMatches) {
                    throw "The observed $name geometry differs from the core mesh."
                }
                if ($part.materialShader -isnot [string] -or [string]::IsNullOrWhiteSpace($part.materialShader)) {
                    throw "The successful result does not identify the $name material shader."
                }
                if (-not (Test-FiniteNumber $part.originErrorMm) -or $part.originErrorMm -lt 0 -or $part.originErrorMm -gt 1 -or
                    -not (Test-FiniteNumber $part.directionErrorDegrees) -or
                    $part.directionErrorDegrees -lt 0 -or $part.directionErrorDegrees -gt 0.1) {
                    throw "The observed $name placement differs from the game blade."
                }
                Assert-MaterialMatch $part $name
                Assert-Surface $part.surface $name
                Assert-Stripes $part.stripes $name
            }
        }

        $mesh = $firstLeft[$index].meshInstanceId
        $rightMesh = $firstRight[$index].meshInstanceId
        if (-not (Test-Integer $mesh) -or $mesh -eq 0 -or -not (Test-Integer $rightMesh) -or $rightMesh -eq 0 -or $mesh -eq $rightMesh) {
            throw "The successful result does not identify the $($expected[$index].name) mesh."
        }
        foreach ($frame in $Frames) {
            if ($frame.left.parts[$index].meshInstanceId -ne $mesh -or
                $frame.right.parts[$index].meshInstanceId -ne $rightMesh) {
                throw "The observed $($expected[$index].name) mesh changes between frames."
            }
        }
        foreach ($pair in @(@{ side = 'left'; first = $firstLeft[$index] }, @{ side = 'right'; first = $firstRight[$index] })) {
            $renderer = $pair.first.rendererInstanceId
            $material = $pair.first.materialInstanceId
            if (-not (Test-Integer $renderer) -or $renderer -eq 0 -or
                -not (Test-Integer $material) -or $material -eq 0) {
                throw "The successful result does not identify the $($expected[$index].name) renderer and material."
            }
            foreach ($frame in $Frames) {
                $part = $frame.($pair.side).parts[$index]
                if ($part.rendererInstanceId -ne $renderer -or $part.materialInstanceId -ne $material) {
                    throw "The observed $($expected[$index].name) renderer or material changes between frames."
                }
            }
        }
    }

    foreach ($required in $RequirePixels) {
        $index = -1
        for ($candidate = 0; $candidate -lt $expected.Count; $candidate++) {
            $prefix = if ($expected[$candidate].kind -ceq 'blade') { 'blade.' } else { 'grip.' }
            if ($prefix + $expected[$candidate].name -ceq $required) {
                $index = $candidate
                break
            }
        }
        if ($index -lt 0) {
            throw "The result does not identify the required part $required."
        }
        foreach ($frame in $Frames) {
            $framePixels = [long] $frame.width * $frame.height
            Assert-PartPixels $frame.left.parts[$index].pixels "$($frame.image).left.$required" $framePixels
            Assert-PartPixels $frame.right.parts[$index].pixels "$($frame.image).right.$required" $framePixels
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
                foreach ($field in @('name', 'kind', 'blend', 'shaderName', 'rendererInstanceId', 'meshInstanceId', 'sortingOrder', 'passCount', 'sampleCount', 'rendererShown', 'lengthMm', 'widthMm')) {
                    if ($null -eq $trail.$field) {
                        throw "The observed trail at $name is missing $field."
                    }
                }
                Assert-ObservationVector $trail.tintLinear 4 "$name.trail.tintLinear"
                if ($trail.vertexColors -isnot [array] -or $trail.vertexColors.Length -ne $trail.vertexUvs.Length) {
                    throw "The observed trail at $name has inconsistent color and Bloom samples."
                }
                foreach ($sample in $trail.vertexColors) {
                    Assert-ObservationVector $sample 4 "$name.trail.vertexColors"
                }
                Assert-ObservationVector $trail.boundsCenter 3 "$name.trail.boundsCenter"
                if ($trail.vertexUvs -isnot [array]) {
                    throw "The observed trail at $name is missing vertexUvs."
                }
                foreach ($uv in $trail.vertexUvs) {
                    Assert-ObservationVector $uv 2 "$name.trail.vertexUvs"
                }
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
            if (-not (Test-Integer $saber.replacementRendererCount) -or $saber.replacementRendererCount -lt 0) {
                throw "The successful result does not contain replacement renderers at $name."
            }
        }
    }
    $primary = $Frames[1]
    if ($primary.frame -ne $Observed.frame -or $primary.width -ne $Observed.width -or $primary.height -ne $Observed.height) {
        throw 'The observed frame metadata does not match frame.png.'
    }
}

function Assert-CaseResult($Result, $Done, [string] $InputSnapshot, [int] $ProcessId, [string[]] $RequirePixels,
    [string] $EventCheck, [bool] $MeasureSurface = $false, [bool] $ColorOverride = $false,
    [string] $Environment = 'DefaultEnvironment', [bool] $SurfaceReflectionCheck = $false, [string] $GameVersion) {
    if (@('passed', 'failed') -cnotcontains $Result.outcome -or $Done.outcome -cne $Result.outcome) {
        throw 'result.json and done.json have inconsistent outcomes.'
    }
    $gates = @(
        'inputMatchesRequest', 'noGameErrors', 'expectedDefinitionOpened', 'motionFrames', 'motionTimingRecorded',
        'motionViews', 'motionPhasesMatched', 'gameBladeTracking', 'motionTrajectory', 'allFramesReplacementShown',
        'replacementRendererCounts', 'allFramesPartPresence', 'allFramesPartGeometry', 'allFramesPartPlacement',
        'allFramesPartMaterial', 'allFramesPartSurface', 'handSpeedsDiffer', 'requiredPartPixelsMeasured',
        'allFramesStripeContrast', 'allFramesStockTrails', 'allFramesCustomTrails', 'customTrailMeasurements'
    )
    if ($EventCheck) {
        $gates = @('inputMatchesRequest', 'noGameErrors', 'expectedDefinitionOpened',
            'gameNoteNotifications', 'eventFrames', 'eventRenderers', 'eventPixels')
        if ($EventCheck -ceq 'Smoke') {
            $gates += @('runtimeNotifications', 'runtimeResets', 'runtimeClocks', 'runtimeColors',
                'smokeParticleCapacity', 'smokeTrailCapacity', 'smokeTrailAllocations', 'smokeTrailMesh', 'smokeTrailPixels')
            if (-not $GameVersion) { throw 'Smoke requires the verified game version.' }
            if ([version]$GameVersion -lt [version]'1.39.1') {
                $gates += @('handheldInitial', 'handheldReturned')
            }
        }
        if ($EventCheck -ceq 'FullCombo') { $gates += 'naturalFullCombo' }
        else { $gates += @('pauseAndResume', 'seekResetsHistory', 'restartStartsFresh') }
    } elseif ($null -ne $Result.observed.menuCheck) {
        $gates += 'menuStockTrailRestored'
        if ($Result.observed.menuCheck.mode -ceq 'save') {
            $gates += @('modOffPreservesStandard', 'modOnRestoresCustom')
        }
    }
    if ($MeasureSurface) { $gates += @('surfacePixelsMeasured', 'surfaceBackFaceCulled') }
    if ($SurfaceReflectionCheck) { $gates += @('surfaceNotesReflectionBound', 'surfaceReflectionPattern') }
    if ($ColorOverride) { $gates += @('colorOverrideApplied', 'dynamicSaberColorTracked') }
    $keys = @($Result.assertions.PSObject.Properties.Name)
    if (Compare-Object -CaseSensitive ($keys | Sort-Object) ($gates | Sort-Object)) {
        throw 'result.json does not contain exactly the expected assertions.'
    }
    $failed = @()
    foreach ($gate in $gates) {
        $value = $Result.assertions.$gate
        if ($value -isnot [bool]) {
            throw "result.json does not contain a Boolean assertion for $gate."
        }
        if (-not $value) {
            $failed += $gate
        }
    }
    $gameErrors = $Result.gameErrors
    if ($gameErrors -isnot [array] -or $Result.frames -isnot [array] -or
        (-not $EventCheck -and $Result.warnings -isnot [array])) {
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

    $validImages = $motionImages
    if ($EventCheck) { $validImages = @(Get-EventImages $EventCheck) }
    $images = @()
    foreach ($frame in $Result.frames) {
        if ($frame.image -isnot [string] -or $validImages -cnotcontains $frame.image -or $images -ccontains $frame.image) {
            throw 'result.json contains an unknown or duplicated capture file.'
        }
        $images += $frame.image
    }
    if ($Result.assertions.motionFrames -and $images.Count -ne $motionImages.Count) {
        throw 'The motionFrames assertion disagrees with the frames array.'
    }
    if ($MeasureSurface -and $Result.assertions.surfacePixelsMeasured) {
        $frame = $Result.frames[-1]
        $samples = $frame.surfacePixels
        Assert-ObservationVector $frame.surfaceWinding 2 'surface winding readback'
        if (($frame.surfaceWinding[0] -gt 0.01 -and $frame.surfaceWinding[1] -eq 0) -ne
            $Result.assertions.surfaceBackFaceCulled) {
            throw 'The surface back-face gate disagrees with the winding readback.'
        }
        if ($samples -isnot [array] -or $samples.Count -ne 2 * $RequirePixels.Count) {
            throw 'The surface measurement is missing requested samples.'
        }
        foreach ($hand in @('left', 'right')) {
            $parts = @($samples | Where-Object { $_.hand -ceq $hand } | ForEach-Object { $_.part })
            if (Compare-Object -CaseSensitive $parts $RequirePixels) {
                throw "The surface measurement is missing a requested part on the $hand hand."
            }
        }
        foreach ($sample in $samples) {
            if ($sample.unlit -isnot [bool] -or -not (Test-FiniteNumber $sample.emission) -or
                -not (Test-FiniteNumber $sample.bloom) -or -not (Test-Integer $sample.x) -or
                -not (Test-Integer $sample.y) -or $sample.x -lt 0 -or $sample.x -ge $frame.width -or
                $sample.y -lt 0 -or $sample.y -ge $frame.height) {
                throw 'The surface measurement has invalid inputs.'
            }
            Assert-ObservationVector $sample.normal 3 'surface view normal'
            Assert-ObservationVector $sample.baseColor 3 'surface base color'
            Assert-ObservationVector $sample.optics 3 'surface optical properties'
            Assert-ObservationVector $sample.linear 4 'surface Linear RGBA'
            Assert-ObservationVector $sample.srgb 3 'surface display sRGB'
        }
    }
    $observed = $Result.observed
    $level = $observed
    $expectedDifficulty = 'Normal'
    $expectedReads = 1
    if ($EventCheck) {
        $level = $observed.levelInfo
        if ($EventCheck -ceq 'FullCombo') { $expectedDifficulty = 'Expert' }
        else { $expectedDifficulty = 'Hard'; $expectedReads = 2 }
        if ($observed.eventCheck -cne $EventCheck) {
            throw 'The result does not identify the requested gameplay events check.'
        }
    }
    $reportedPixels = @($observed.requirePixels)
    if (-not $EventCheck -and ($null -eq $observed.requirePixels -or $reportedPixels.Count -ne $RequirePixels.Count -or
        (Compare-Object -CaseSensitive $reportedPixels $RequirePixels))) {
        throw 'The result does not identify the requested pixel parts.'
    }
    if ($level.scene -cne 'StandardGameplay' -or $level.mode -cne 'Solo' -or
        $level.song -cne 'ScriptSaber Harness' -or $level.characteristic -cne 'Standard' -or
        $level.difficulty -cne $expectedDifficulty -or $level.environment -cne $Environment) {
        throw 'The result does not identify the expected solo fixture.'
    }
    if ($level.fpfc -isnot [bool] -or -not $level.fpfc -or
        -not (Test-Integer $observed.processId) -or $observed.processId -ne $ProcessId -or
        -not (Test-Integer $Result.processId) -or $Result.processId -ne $ProcessId -or
        -not (Test-Integer $Done.processId) -or $Done.processId -ne $ProcessId) {
        throw 'The result does not identify the owned FPFC process.'
    }
    $expectedHash = (Get-FileHash -LiteralPath $InputSnapshot -Algorithm SHA256).Hash
    $hashes = $observed.sourceHashes
    if ($hashes -isnot [array] -or -not (Test-Integer $observed.sourceReads) -or $observed.sourceReads -ne $hashes.Count) {
        throw 'The input hash list does not match the observed read count.'
    }
    foreach ($hash in $hashes) {
        if ($hash -isnot [string] -or $hash -notmatch '^[0-9a-f]{64}\z') { throw 'Invalid input SHA-256.' }
    }
    $matchesRequest = $hashes.Count -eq $expectedReads -and @($hashes -ne $expectedHash).Count -eq 0
    if ($observed.inputSha256 -ne $hashes[-1] -or
        $observed.expectedInputSha256 -ne $expectedHash -or
        $Result.inputSha256 -ne $observed.inputSha256 -or $Done.inputSha256 -ne $observed.inputSha256 -or
        $Result.assertions.inputMatchesRequest -ne $matchesRequest) {
        throw 'The observed input SHA-256 is inconsistent with the result, completion, or input assertion.'
    }
    if ($failed.Count -ne 0) {
        return $failed
    }
    if ($EventCheck) {
        if ($gates -contains 'handheldInitial') {
            foreach ($phase in 'initial', 'returned') {
                $sample = $observed.handheld.$phase
                if ($sample.prefabLoaded -isnot [bool]) { throw "Missing handheld prefab observation at $phase." }
                foreach ($side in 'left', 'right') {
                    $hand = $sample.$side
                    if ($hand.blade -isnot [bool] -or -not $hand.blade -or $hand.grip -isnot [bool] -or -not $hand.grip -or
                        -not (Test-Integer $hand.ribbonVertices) -or $hand.ribbonVertices -le 0 -or
                        -not (Test-Integer $hand.stockObjects) -or -not (Test-Integer $hand.stockVertices) -or
                        -not (($hand.stockObjects -eq 1 -and $hand.stockVertices -gt 0) -or
                            ($phase -eq 'initial' -and -not $sample.prefabLoaded -and $hand.stockObjects -eq 0 -and $hand.stockVertices -eq 0))) {
                        throw "Invalid handheld measurement at $phase on the $side hand."
                    }
                }
            }
        }
        Assert-EventMeasurements $Result $validImages $EventCheck
        return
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
    Assert-Parts $Result.frames $observed.expectedParts $RequirePixels
}

function Assert-EventMeasurements($Result, [string[]] $Images, [string] $Check) {
    $observed = $Result.observed
    if ($Check -ceq 'Smoke') {
        $smoke = $observed.smoke
        if ($smoke.expected.Count -eq 0 -or $smoke.actual.Count -ne $smoke.expected.Count -or
            $smoke.expectedResets.Count -eq 0 -or $smoke.resets.Count -ne $smoke.expectedResets.Count -or
            $smoke.samples.Count -ne 2 * $Images.Count -or $smoke.sweeps.Count -ne 2) {
            throw 'The successful Smoke result is missing runtime inputs or trail measurements.'
        }
        for ($i = 0; $i -lt $smoke.resets.Count; $i++) {
            $actual = $smoke.resets[$i]
            $expected = $smoke.expectedResets[$i]
            if ($actual.expectedIndex -ne $i -or $actual.phase -cne $expected.phase -or
                $actual.scene -ne $expected.scene -or $actual.session -ne $expected.session) {
                throw 'The successful Smoke result has inconsistent runtime resets.'
            }
        }
        foreach ($sample in $smoke.samples) {
            if ($sample.clock -cne $true -or $sample.color -cne $true -or $sample.player -ne $sample.expectedPlayer -or
                -not (Test-FiniteNumber $sample.time) -or -not (Test-FiniteNumber $sample.trail)) {
                throw 'Invalid runtime sample in the successful Smoke result.'
            }
        }
        foreach ($sweep in $smoke.sweeps) {
            Assert-ObservationVector $sweep.meanRgb 3 'smoke trail pixels'
            if ($sweep.meshMatches -cne $true -or $sweep.pixelsMatch -cne $true -or $sweep.sampleCount -lt 64) {
                throw 'Invalid trail measurement in the successful Smoke result.'
            }
        }
    }
    $expectedNotes = if ($Check -ceq 'FullCombo') { 2 } else { 9 }
    if ([string]::IsNullOrWhiteSpace($observed.levelInfo.camera) -or
        [string]::IsNullOrWhiteSpace($observed.levelInfo.levelId) -or
        -not (Test-Integer $observed.levelInfo.gameplaySceneHandle) -or
        $observed.notes -isnot [array] -or $observed.notes.Count -ne $expectedNotes -or
        $observed.comboChanges -isnot [array] -or $observed.comboChanges.Count -lt 2 -or
        $observed.finishes -isnot [array] -or $observed.finishes.Count -ne 1 -or
        $Result.frames.Count -ne $Images.Count -or $Result.screenshot -cne $Images[-1]) {
        throw 'The successful events result is missing Solo, notification, completion, or capture measurements.'
    }
    foreach ($note in $observed.notes) {
        if (-not (Test-FiniteNumber $note.chartTime) -or -not (Test-FiniteNumber $note.songTime) -or
            $note.missed -isnot [bool] -or $note.bomb -isnot [bool] -or
            (-not $note.missed -and
                ($note.hand -cnotin @('SaberA', 'SaberB') -or $note.speedOK -isnot [bool] -or
                 $note.directionOK -isnot [bool] -or $note.handOK -isnot [bool] -or $note.allOK -isnot [bool]))) {
            throw 'The successful events result has an incomplete note notification.'
        }
    }
    for ($index = 0; $index -lt $Images.Count; $index++) {
        $frame = $Result.frames[$index]
        if ($frame.image -cne $Images[$index] -or -not (Test-FiniteNumber $frame.songTime) -or
            -not (Test-Integer $frame.number) -or $frame.number -le 0 -or
            -not (Test-Integer $frame.sceneHandle) -or
            -not (Test-Integer $frame.width) -or $frame.width -le 0 -or
            -not (Test-Integer $frame.height) -or $frame.height -le 0 -or
            -not (Test-Integer $frame.gameCombo) -or $frame.gameCombo -ne $frame.expectedCombo -or
            $frame.historyMatches -cne $true -or $frame.materialMatches -cne $true -or $frame.pixelsMatch -cne $true) {
            throw "Missing or inconsistent measurements for $($Images[$index])."
        }
        foreach ($hand in @($frame.left, $frame.right)) {
            Assert-ObservationVector $hand.expectedMaterial 4 'event fixture material'
            if ($hand.historyMatches -cne $true -or $hand.materialMatches -cne $true -or $hand.pixelsMatch -cne $true -or
                $hand.saber.parts.Count -ne 1 -or $hand.saber.eventFrame.latest -cne $hand.expectedEventFrame.latest) {
                throw "Missing hand measurements for $($frame.image)."
            }
            $part = $hand.saber.parts[0]
            Assert-ObservationVector $part.materialRgba 4 'rendered event material'
            Assert-ObservationVector $part.pixels.meanRgb 3 'rendered event pixels'
            if (-not (Test-Integer $part.pixels.sampleCount) -or $part.pixels.sampleCount -lt 64) {
                throw "Insufficient blade pixels for $($frame.image)."
            }
            foreach ($kind in @('noteCut', 'wrongDirection', 'wrongHand', 'bombCut', 'fullCombo')) {
                $history = $hand.saber.eventFrame.$kind
                if (-not (Test-Integer $history.count) -or $history.count -lt 0 -or
                    ($history.count -eq 0 -and $null -ne $history.elapsed) -or
                    ($history.count -gt 0 -and (-not (Test-FiniteNumber $history.elapsed) -or $history.elapsed -lt 0))) {
                    throw "Invalid $kind history for $($frame.image)."
                }
            }
        }
    }
}

function Wait-Signal(
    $Run,
    [string] $Name,
    [string] $ExpectedCaseId,
    [Diagnostics.Stopwatch] $Timer,
    [int] $TimeoutSeconds
) {
    $processExited = $false
    $vrCheck = $null
    do {
        if ($null -eq $vrCheck -or $vrCheck.ElapsedMilliseconds -ge 1000) {
            Assert-SteamVrStopped
            $vrCheck = [Diagnostics.Stopwatch]::StartNew()
        }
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
                if ([IO.File]::Exists((Join-Path $Run.directory 'result.json'))) { $failureArtifacts += 'result.json' }
                $failureArtifacts += @(Get-CapturedImages $Run.directory)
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

function Assert-HandheldMeasurements($Handheld) {
    foreach ($name in @('controllerModelsHidden', 'partsAtAnchors', 'trialColors', 'stockTrails', 'pointerRestored',
        'studioStepChangedParts', 'reopenedHandheld', 'controllersRestoredOnClose', 'soloUsesPointer')) {
        if ($Handheld.$name -isnot [bool] -or -not $Handheld.$name) {
            throw "The handheld preview observation failed: $name."
        }
    }
    foreach ($name in @('handheldLaserOriginErrorM', 'pointerLaserOriginErrorM')) {
        if (-not (Test-FiniteNumber $Handheld.$name) -or $Handheld.$name -lt 0 -or $Handheld.$name -ge 0.001) {
            throw "The stock laser origin did not match the controller anchor: $name."
        }
    }
    foreach ($name in @('bladePixels', 'trailPixels', 'previewPoses', 'menuActivePoses', 'firstGameplayPoses')) {
        if ($Handheld.$name -isnot [array] -or $Handheld.$name.Count -ne 2) {
            throw "The handheld preview did not report both hands: $name."
        }
    }
    for ($hand = 0; $hand -lt 2; $hand++) {
        if (-not (Test-Integer $Handheld.previewPoses[$hand]) -or $Handheld.previewPoses[$hand] -lt 2 -or
            -not (Test-Integer $Handheld.menuActivePoses[$hand]) -or $Handheld.menuActivePoses[$hand] -ne 0 -or
            -not (Test-Integer $Handheld.firstGameplayPoses[$hand]) -or $Handheld.firstGameplayPoses[$hand] -gt 1) {
            throw "Hand $hand did not keep independent menu and gameplay trail histories."
        }
        $blade = $Handheld.bladePixels[$hand]
        $trail = $Handheld.trailPixels[$hand]
        Assert-ObservationVector $blade.meanRgb 3 "handheld blade $hand"
        Assert-ObservationVector $trail.meanRgb 3 "handheld trail $hand"
        $other = 1 - $hand
        if ($blade.sampleCount -lt 16 -or $blade.meanRgb[$hand] -lt 0.15 -or
            $blade.meanRgb[$hand] -le [Math]::Max($blade.meanRgb[$other], $blade.meanRgb[2]) + 0.05) {
            throw "Hand $hand did not display the expected blade color."
        }
        if ($trail.sampleCount -lt 16 -or $trail.meanRgb[1] -le $trail.meanRgb[0] + 0.02 -or
            $trail.meanRgb[2] -le $trail.meanRgb[0] + 0.02) {
            throw "Hand $hand did not display the cyan custom trail."
        }
    }
}

function Assert-MenuMeasurements($Result, [string] $Check, [string] $InputSnapshot, [bool] $CheckWidth) {
    $menu = $Result.observed.menuCheck
    if ($menu.mode -cne $Check.ToLowerInvariant() -or $menu.parentSha256 -cne $Result.observed.expectedInputSha256) {
        throw 'The menu case or unchanged original file hash differs from the request.'
    }
    if ($Check -ceq 'Handheld') {
        Assert-HandheldMeasurements $menu.handheld
        return
    }
    $source = [IO.File]::ReadAllText($InputSnapshot, $utf8).TrimStart([char]0xFEFF)
    $normalized = $source.Replace("`r`n", "`n").Replace("`r", "`n").TrimEnd([char]10) + "`n"
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $parent = [BitConverter]::ToString($sha.ComputeHash($utf8.GetBytes($normalized))).Replace('-', '').ToLowerInvariant()
    } finally { $sha.Dispose() }
    if ($menu.parentContentId -cne $parent -or $menu.adjustedContentIdBefore -cnotmatch '^[0-9a-f]{64}$' -or
        $menu.adjustedContentIdBefore -ceq $parent) {
        throw 'The menu did not load a derivative of the original Content ID.'
    }
    if ($Check -ceq 'Reset') {
        if ($null -ne $menu.adjustedContentId -or $null -ne $menu.adjustments -or $menu.appliedContentId -cne $parent) {
            throw 'Reset did not remove the derivative and return to the original Content ID.'
        }
    } else {
        if ($menu.appliedContentId -cne $menu.adjustedContentId -or $menu.adjustedContentId -cnotmatch '^[0-9a-f]{64}$' -or
            (($Check -ceq 'Hide') -eq ($menu.adjustedContentId -ceq $menu.adjustedContentIdBefore))) {
            throw 'The applied source does not identify the expected derivative.'
        }
        $values = $menu.adjustments
        $scales = @{ thickness = 1.1; length = 1.1; trailLength = 1.1; trailOpacity = 0.9 }
        foreach ($name in $scales.Keys) {
            $value = 0.0
            if (-not [double]::TryParse($values.$name, [Globalization.NumberStyles]::Float,
                [Globalization.CultureInfo]::InvariantCulture, [ref]$value) -or
                -not (Test-FiniteNumber $value) -or [Math]::Abs($value - $scales[$name]) -gt 0.00001) {
                throw "The derived adjust block has an unexpected $name."
            }
        }
        if ($values.trailColor -cne '#4AB6DE' -or
            ($Check -ceq 'Hide' -and $values.showTrail -cne 'false') -or
            ($Check -cne 'Hide' -and $null -ne $values.showTrail)) {
            throw 'The derived adjust block has unexpected trail color or visibility.'
        }
        if ($CheckWidth -and $values.'param.width' -cne '0.04m') {
            throw 'The derived adjust block did not persist the trial author parameter.'
        }
    }
    foreach ($name in @('leftToggleVerified', 'soloTabsVerified', 'previewReleased', 'laserPreserved')) {
        if ($menu.$name -isnot [bool] -or -not $menu.$name) {
            throw "The menu observation failed: $name."
        }
    }
    if (-not (Test-Integer $menu.hits) -or $menu.hits -lt 3 -or -not (Test-Integer $menu.sourceSteps) -or $menu.sourceSteps -lt 1) {
        throw 'The viewer did not report real laser hits and Source steps.'
    }
    foreach ($mode in $menuPaneModes) {
        $vertices = $menu.sourcePaneVertices.$mode
        if (($null -ne $vertices -or $source.Contains('let previewStripes = texture.stripes')) -and
            (-not (Test-Integer $vertices) -or $vertices -le 0)) {
            throw "The Source preview did not draw $mode on the pane."
        }
    }
    foreach ($name in @('left', 'main', 'right', 'solo', 'sourceMain', 'sourceRight')) {
        $screen = $menu.$name
        foreach ($vector in @('panelCenter', 'panelForward', 'cameraPosition', 'cameraForward')) {
            Assert-ObservationVector $screen.$vector 3 "$name.$vector"
        }
        $toX = [double]$screen.panelCenter[0] - [double]$screen.cameraPosition[0]
        $toZ = [double]$screen.panelCenter[2] - [double]$screen.cameraPosition[2]
        $toLen = [Math]::Sqrt($toX * $toX + $toZ * $toZ)
        $fwdX = [double]$screen.panelForward[0]
        $fwdZ = [double]$screen.panelForward[2]
        $fwdLen = [Math]::Sqrt($fwdX * $fwdX + $fwdZ * $fwdZ)
        if ($toLen -le 0.1 -or $fwdLen -le 0.1 -or
            (($toX * $fwdX + $toZ * $fwdZ) / ($toLen * $fwdLen)) -lt 0.9848) {
            throw "The panel does not face the player on the horizontal plane: $name."
        }
        if (-not (Test-FiniteNumber $screen.radius) -or $screen.radius -le 0 -or
            -not (Test-FiniteNumber $screen.curveError) -or $screen.curveError -lt 0 -or $screen.curveError -ge 0.01 -or
            -not (Test-FiniteNumber $screen.maxPointerError) -or $screen.maxPointerError -lt 0 -or $screen.maxPointerError -ge 0.001 -or
            -not (Test-FiniteNumber $screen.aimAngle) -or $screen.aimAngle -lt 0 -or $screen.aimAngle -gt 0.1 -or
            -not (Test-FiniteNumber $screen.frameMs) -or $screen.frameMs -le 0 -or
            -not (Test-Integer $screen.cameraSamples) -or $screen.cameraSamples -lt 0) {
            throw "The curved panel has invalid mesh, pointer or camera measurements: $name."
        }
        if ($screen.batches -lt 2 -or $screen.glyphBatches -lt 1 -or $screen.brightPixels -lt 5 -or
            $screen.r8Pages -lt 1 -or $screen.mainExhibitParts -lt 1) {
            throw "The panel has incomplete vector drawing or a missing world model: $name."
        }
    }
    foreach ($name in @('main', 'solo')) {
        $screen = $menu.$name
        $hidden = $Check -ceq 'Hide' -and $name -ceq 'solo'
        if ($CheckWidth -and (-not (Test-Integer $screen.ribbonPixels) -or
            ($hidden -and $screen.ribbonPixels -ne 0) -or (-not $hidden -and $screen.ribbonPixels -lt 16))) {
            throw "Unexpected exhibit line visibility in $name."
        }
        if (-not (Test-FiniteNumber $screen.swingTravel) -or $screen.swingTravel -le 0.00001) {
            throw 'Swing playback did not move the preview in both menus.'
        }
    }
    foreach ($name in @('main', 'solo', 'sourceMain')) {
        $screen = $menu.$name
        if (-not (Test-FiniteNumber $screen.modelCenterErrorMetres) -or $screen.modelCenterErrorMetres -lt 0 -or $screen.modelCenterErrorMetres -gt 0.001 -or
            -not (Test-FiniteNumber $screen.modelFitFraction) -or [Math]::Abs($screen.modelFitFraction - 0.84) -gt 0.001 -or
            -not (Test-FiniteNumber $screen.panelClearanceMetres) -or $screen.panelClearanceMetres -le 0 -or
            -not (Test-FiniteNumber $screen.modelProjectionMargin) -or $screen.modelProjectionMargin -lt 0 -or $screen.modelProjectionMargin -gt 0.5) {
            throw "The model is off center, incorrectly fitted, outside the preview or behind the panel: $name."
        }
        if ($screen.gridActive -cne $true -or
            -not (Test-FiniteNumber $screen.gridExhibitClearanceMetres) -or $screen.gridExhibitClearanceMetres -le 0.01) {
            throw "The world grid is missing or has insufficient clearance: $name."
        }
    }
    foreach ($stick in @($menu.stick, $menu.soloStick)) {
        foreach ($name in @('leftTravel', 'rightTravel', 'deadZoneTravel', 'mainTravel')) {
            $travel = $stick.$name
            if (-not (Test-FiniteNumber $travel) -or $travel -lt 0 -or
                (($travel -gt 0.00001) -ne ($name -ceq 'mainTravel'))) {
                throw "The stick did not rotate only over the preview outside the dead zone: $name."
            }
        }
        if (-not (Test-FiniteNumber $stick.zoomScaleRatio) -or [Math]::Abs($stick.zoomScaleRatio - 4.0) -gt 0.00001 -or
            -not (Test-FiniteNumber $stick.minZoomScaleRatio) -or [Math]::Abs($stick.minZoomScaleRatio - 0.5) -gt 0.00001) {
            throw 'Stick zoom did not clamp at both VR limits.'
        }
    }
    if ($Check -ceq 'Save') {
        $off = $Result.observed.modOff
        if ($menu.previewColorOverrideVerified -cne $true -or
            $menu.soloOffVerified -cne $true -or $menu.soloOnVerified -cne $true -or
            -not (Test-Integer $off.gameplaySceneHandle) -or $off.gameplaySceneHandle -eq $Result.observed.gameplaySceneHandle -or
            $off.difficulty -cne 'Hard' -or $off.note.hand -cne 'SaberA' -or $off.note.allOK -cne $true -or
            -not (Test-FiniteNumber $off.note.songTime) -or [Math]::Abs($off.note.songTime - 4.0) -gt 0.25 -or
            $off.replacementRendererCount -ne 0 -or $off.eventsSubscribed -cne $false -or $off.noteCutEvents -ne 0 -or
            $off.left.standardBody -cne $true -or $off.right.standardBody -cne $true -or
            -not (Test-Integer $off.left.standardTrailRendererId) -or -not (Test-Integer $off.right.standardTrailRendererId) -or
            $off.left.standardTrailRendererId -eq $off.right.standardTrailRendererId -or
            $Result.observed.modOnEventsApplied -cne $true) {
            throw 'The Solo OFF/ON runs did not establish the standard and custom gameplay behavior.'
        }
    }
}

function New-CaseRequest([string] $RunId, [string] $CaseId, [string] $InputSnapshot, [string[]] $RequirePixels,
    [string] $Environment, [bool] $MeasureSurface, [bool] $ColorOverride, [bool] $ReflectionCheck) {
    $request = @{
        runId = $RunId
        caseId = $CaseId
        inputPath = $InputSnapshot
        requirePixels = @($RequirePixels)
        environment = $Environment
    }
    if ($MeasureSurface) { $request.measureSurface = $true }
    if ($ColorOverride) { $request.colorOverride = $true }
    if ($ReflectionCheck) { $request.reflectionCheck = $true }
    $request
}

function Complete-Case($Run, [int] $TimeoutSeconds, [hashtable] $Request, [ref] $Phase, [string] $MenuCheck) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $Phase.Value = 'result'
    $result = Wait-Signal $Run 'result' $Run.caseId $timer $TimeoutSeconds
    $Phase.Value = 'done'
    $done = Wait-Signal $Run 'done' $Run.caseId $timer $TimeoutSeconds
    $failed = @(Assert-CaseResult $result $done $Request.inputPath $Run.gameProcess.Id $Request.requirePixels $Request.eventCheck `
        ([bool]$Request.measureSurface) ([bool]$Request.colorOverride) $Request.environment ([bool]$Request.surfaceReflectionCheck) $Run.gameVersion)
    $expectedArtifacts = @('result.json', 'harness.log')
    if ($MenuCheck) {
        if ($failed.Count -eq 0) {
            Assert-MenuMeasurements $result $MenuCheck $Request.inputPath ([bool]$Request.checkWidth)
        }
        if ($MenuCheck -ceq 'Handheld') {
            $expectedArtifacts += @('menu-left.png') + $handheldImages
        } else {
            $expectedArtifacts += $menuImages
            foreach ($mode in $menuPaneModes) {
                if ($result.observed.menuCheck.sourcePaneVertices.$mode -gt 0) { $expectedArtifacts += "source-$mode.png" }
            }
            if ($MenuCheck -ceq 'Save') { $expectedArtifacts += $menuOffImage }
        }
    }
    foreach ($frame in $result.frames) {
        $expectedArtifacts += $frame.image
    }
    if ($Request.reflectionCheck) {
        foreach ($stage in @('menu', 'gameplay')) {
            $snapshot = $result.reflectionCheck.$stage
            if ($null -eq $snapshot.renderSettings -or $snapshot.cubemaps -isnot [array]) {
                throw "Missing reflection observation for $stage."
            }
            foreach ($cube in $snapshot.cubemaps) {
                if ($cube.mips -isnot [array] -or $cube.mips.Count -eq 0) {
                    throw "Missing mip results in a reflection observation for $stage."
                }
                foreach ($mip in $cube.mips) {
                    if ($null -eq $mip.image) {
                        if ([string]::IsNullOrWhiteSpace($mip.error)) { throw "Missing reflection readback error for $stage." }
                        continue
                    }
                    if ($mip.faces.Count -ne 6 -or $mip.image -cnotmatch $reflectionImagePattern -or $Matches[1] -cne $stage -or
                        $expectedArtifacts -ccontains $mip.image) {
                        throw "Invalid reflection image for $stage in result.json."
                    }
                    $expectedArtifacts += $mip.image
                }
            }
        }
    }
    if ($Request.surfaceReflectionCheck) {
        $stages = @('gameplay')
        if ($MenuCheck -ceq 'Handheld') { $stages += @('menu-model', 'menu-handheld') }
        foreach ($stage in $stages) {
            $sample = $result.surfaceReflectionCheck.$stage
            if ($null -eq $sample -or $sample.cubes -isnot [array]) {
                throw "Missing Surface reflection observation for $stage."
            }
            $cubeImage, $hemisphereImage = Get-SurfaceReflectionImages $stage
            if ($sample.withCubeImage -or $sample.hemisphereImage -or $sample.patternVisible) {
                if ($sample.withCubeImage -cne $cubeImage -or $sample.hemisphereImage -cne $hemisphereImage) {
                    throw "Invalid Surface reflection images for $stage."
                }
                $expectedArtifacts += @($cubeImage, $hemisphereImage)
            }
        }
        if ($MenuCheck -ceq 'Handheld' -and $result.surfaceReflectionCheck.'menu-model'.cubes.Count -gt 0) {
            $expectedArtifacts += $surfaceReflectionMenuImage
        }
    }
    $caseImages = $motionImages
    if ($Request.eventCheck) {
        $caseImages = @(Get-EventImages $Request.eventCheck)
        if ($result.screenshot -cne $result.frames[-1].image) {
            throw 'result.json does not identify the last gameplay events capture.'
        }
    } elseif ($expectedArtifacts -ccontains 'frame.png') {
        if ($result.screenshot -cne 'frame.png') {
            throw 'result.json does not identify the captured frame.png.'
        }
    } elseif ($result.outcome -ceq 'passed' -or -not [string]::IsNullOrEmpty($result.screenshot) -or
        [IO.File]::Exists((Join-Path $Run.directory 'frame.png'))) {
        throw 'result.json does not identify the captured frame.png.'
    }
    foreach ($image in $caseImages) {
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

function Resolve-CanonicalWindowsPath([string] $Path) {
    Initialize-HarnessWindowsInterop
    [ScriptSaber.TestHarness.Execution.LocalPathGuard]::ResolveDosPath($Path)
}

function Test-HarnessPathsOverlap([string] $First, [string] $Second) {
    Initialize-HarnessWindowsInterop
    [ScriptSaber.TestHarness.Execution.LocalPathGuard]::PathsOverlap($First, $Second)
}

function Get-UserBeatSaberLocalLow {
    $profileDir = $env:USERPROFILE
    if ([string]::IsNullOrWhiteSpace($profileDir)) {
        $profileDir = [Environment]::GetFolderPath('UserProfile')
    }
    if ([string]::IsNullOrWhiteSpace($profileDir)) {
        throw 'Cannot resolve the user profile directory to protect Beat Saber LocalLow.'
    }
    $localLow = Resolve-CanonicalWindowsPath (Join-Path $profileDir 'AppData\LocalLow\Hyperbolic Magnetism\Beat Saber')
    Assert-LocalPath $localLow
    return $localLow
}

function Get-HarnessInstance([string] $Directory) {
    if ([string]::IsNullOrWhiteSpace($Directory)) {
        throw 'Specify -BeatSaberDir for a dedicated Beat Saber validation instance.'
    }
    $directory = (Resolve-FileSystemPath $Directory).TrimEnd('\', '/')
    $canonicalDirectory = Resolve-CanonicalWindowsPath $directory
    Assert-LocalPath $canonicalDirectory
    if ($canonicalDirectory -notmatch '^[a-z]:\\' -or $canonicalDirectory -match '\\steamapps\\common(?:\\|$)') {
        throw 'Use a dedicated instance on a local Windows drive outside steamapps\common.'
    }
    $userLocalLow = Get-UserBeatSaberLocalLow
    if (Test-HarnessPathsOverlap $canonicalDirectory $userLocalLow) {
        throw 'Use a dedicated validation instance outside the user Beat Saber LocalLow directory.'
    }
    $executable = Join-Path $directory 'Beat Saber.exe'
    $managedDirectory = Join-Path $directory 'Beat Saber_Data\Managed'
    $marker = Join-Path $directory '.scriptsaber-harness-instance'
    $lockPath = Join-Path $directory '.scriptsaber-harness.lock'
    $activeInputPath = Join-Path $directory 'UserData\ScriptSaber\active.scriptsaber'
    foreach ($item in @($executable, $managedDirectory, $marker, $lockPath, $activeInputPath)) {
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

function Open-InstanceLock([string] $Path, [int] $TimeoutSeconds = 0, [switch] $Try, [switch] $CheckSteamVr) {
    # The slot process owns these handles across nested CLI calls and idle time.
    if ($harnessSlotLocks -and $harnessSlotLocks[$Path].CanWrite) { return }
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
            if ($CheckSteamVr) { Assert-SteamVrStopped }
            if ($timer.Elapsed.TotalSeconds -ge $TimeoutSeconds) {
                throw 'Another TestHarness command is operating on this instance.'
            }
            Start-Sleep -Milliseconds 125
        }
    } while ($true)
}

function Get-HarnessInputPath([string] $Path, [string] $Fixtures = (Join-Path $PSScriptRoot 'fixtures')) {
    if ([string]::IsNullOrWhiteSpace($Path)) {
        return (Join-Path $Fixtures 'default.scriptsaber')
    }
    Resolve-FileSystemPath $Path
}

function Assert-HarnessReady($Ready, [string] $Version, [int] $ProcessId) {
    if ($Ready.phase -cne 'request' -or -not (Test-Integer $Ready.processId) -or $Ready.processId -ne $ProcessId -or
        $Ready.gameVersion -isnot [string] -or $Ready.gameVersion -cnotmatch '\A(\d+\.\d+\.\d+)(?:_[0-9A-Za-z]+)?\z' -or
        $Matches[1] -cne $Version) {
        throw "ready.json does not identify Beat Saber $Version, PID $ProcessId and the request phase."
    }
}


function Get-HarnessBundleFiles {
    $files = [ordered]@{
        'profile.txt' = 'profile.txt'
        'Plugins/ScriptSaber.dll' = 'target/dotnet/bin/ScriptSaber/release/ScriptSaber.dll'
        'Plugins/ScriptSaber.TestHarness.dll' = 'target/dotnet/bin/ScriptSaber.TestHarness/release/ScriptSaber.TestHarness.dll'
        'Libs/Native/scriptsaber.dll' = 'target/x86_64-pc-windows-msvc/release/scriptsaber.dll'
    }
    foreach ($name in @('Info.dat', 'NormalStandard.dat', 'EventCutsStandard.dat', 'EventFullComboStandard.dat', 'silence.ogg', 'cover.png')) {
        $files["fixtures/ScriptSaber Harness/$name"] = "tools/TestHarness/fixtures/ScriptSaber Harness/$name"
    }
    foreach ($name in @('default.scriptsaber', 'smoke.scriptsaber', 'gameplay-events.scriptsaber',
        'menu-selection.scriptsaber', 'menu-handheld.scriptsaber', 'player-data-seed.json')) {
        $files["fixtures/$name"] = "tools/TestHarness/fixtures/$name"
    }
    return $files
}

function Read-HarnessBundle([string] $Directory) {
    $directory = Resolve-FileSystemPath $Directory
    $manifest = Join-Path $directory 'hashes.json'
    Assert-LocalPath $manifest
    $hashData = Read-JsonFile $manifest
    $files = Get-HarnessBundleFiles
    if ($hashData -isnot [pscustomobject] -or @($hashData.PSObject.Properties).Count -ne $files.Count) {
        throw "Invalid bundle hash list: $manifest"
    }
    $hashes = [ordered]@{}
    foreach ($relative in $files.Keys) {
        $path = Join-Path $directory $relative
        Assert-LocalPath $path
        $expected = $hashData.PSObject.Properties[$relative].Value
        if ($expected -isnot [string] -or $expected -notmatch '\A[0-9a-f]{64}\z' -or
            (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $expected) {
            throw "Bundle SHA-256 mismatch: $relative"
        }
        $hashes[$relative] = $expected.ToUpperInvariant()
    }
    if ([IO.File]::ReadAllText((Join-Path $directory 'profile.txt')).Trim() -cnotmatch '\A([0-9]+\.[0-9]+\.[0-9]+) (full|smoke)\z') {
        throw 'The bundle does not identify a supported Beat Saber version and harness stage.'
    }
    $version = $Matches[1]
    $stage = $Matches[2]
    [xml] $profiles = [IO.File]::ReadAllText((Join-Path (Get-HarnessRepository) 'mod/GameVersions.props'))
    if ($version -notin @($profiles.Project.ItemGroup.ScriptSaberGameProfile.Include)) {
        throw "The bundle targets an unsupported Beat Saber version: $version"
    }
    return @{
        version = $version
        stage = $stage
        hashes = $hashes
        directory = $directory
        fixtures = Join-Path $directory 'fixtures'
    }
}

function New-HarnessBundle($Instance, [string] $BundleDir, [string] $LogDirectory, [ref] $Phase) {
    $repo = Get-HarnessRepository
    $bundleDir = Resolve-FileSystemPath $BundleDir
    Assert-LocalPath $bundleDir
    if (Test-Path -LiteralPath $bundleDir) { throw "Bundle directory already exists: $bundleDir" }
    $null = [IO.Directory]::CreateDirectory($bundleDir)
    $null = [IO.Directory]::CreateDirectory($LogDirectory)
    $pathExtBefore = $env:PATHEXT
    $null = [IO.Directory]::CreateDirectory((Join-Path $repo 'target'))
    $buildLock = Open-InstanceLock (Join-Path $repo 'target/harness-build.lock') 3600 -CheckSteamVr
    Push-Location -LiteralPath $repo
    try {
        if (($env:PATHEXT -split ';') -notcontains '.EXE') {
            $env:PATHEXT = '.COM;.EXE;.BAT;.CMD;' + $env:PATHEXT
        }
        Assert-SteamVrStopped
        $Phase.Value = 'build-rust'
        Invoke-Build 'cargo.exe' @('build', '--offline', '--locked', '--release', '--target', 'x86_64-pc-windows-msvc', '--target-dir', 'target', '-p', 'scriptsaber') (Join-Path $LogDirectory 'cargo.log')
        Assert-SteamVrStopped
        $Phase.Value = 'build-dotnet'
        $profile = Join-Path $bundleDir 'profile.txt'
        Invoke-Build 'dotnet.exe' @('build', 'ScriptSaber.sln', '-c', 'Release', '-m:1', '--disable-build-servers',
            '-p:NuGetAudit=false', "-p:BeatSaberDir=$($Instance.directory)",
            "-p:ScriptSaberHarnessProfilePath=$profile") (Join-Path $LogDirectory 'dotnet.log')
        $Phase.Value = 'bundle'
        $hashes = [ordered]@{}
        foreach ($file in (Get-HarnessBundleFiles).GetEnumerator()) {
            $destination = Join-Path $bundleDir $file.Key
            if ($file.Key -ne 'profile.txt') {
                Publish-File (Join-Path $repo $file.Value) $destination
            }
            $hashes[$file.Key] = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash
        }
        Write-JsonFile (Join-Path $bundleDir 'hashes.json') $hashes
        return Read-HarnessBundle $bundleDir
    } finally {
        $env:PATHEXT = $pathExtBefore
        Pop-Location
        $buildLock.Dispose()
    }
}

function Install-Harness($Instance, $Bundle, [string] $LogDirectory, [string] $InputSnapshot, [ref] $Phase,
    [switch] $PreserveSelection, [switch] $MenuSelection, [switch] $AllowSmoke) {
    $Phase.Value = 'profile'
    if ($Bundle.stage -eq 'smoke' -and -not $AllowSmoke) {
        throw "Beat Saber $($Bundle.version) uses the smoke harness. Run standalone -Smoke, -EventCheck Cuts or -EventCheck FullCombo without additional checks."
    }

    $Phase.Value = 'deploy'
    Assert-GameStopped $Instance.executable
    $deployment = [ordered]@{}
    foreach ($relative in $Bundle.hashes.Keys) {
        if ($relative.EndsWith('.dll')) {
            $deployment[$relative] = $relative
        } elseif ($relative.StartsWith('fixtures/ScriptSaber Harness/')) {
            $deployment["Beat Saber_Data/CustomLevels/ScriptSaber Harness/$([IO.Path]::GetFileName($relative))"] = $relative
        }
    }
    foreach ($destination in $deployment.Keys) {
        Assert-LocalPath (Join-Path $Instance.directory $destination)
    }
    $quarantine = Join-Path $Instance.directory '.scriptsaber-harness-quarantine'
    Assert-LocalPath $quarantine
    [IO.File]::WriteAllText($quarantine, 'Deployment incomplete.', $utf8)
    foreach ($entry in $deployment.GetEnumerator()) {
        $destination = Join-Path $Instance.directory $entry.Key
        Publish-File (Join-Path $Bundle.directory $entry.Value) $destination
        if ((Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash -cne $Bundle.hashes[$entry.Value]) {
            throw "Deployed file does not match the bundle: $($entry.Key)"
        }
    }
    Publish-File (Join-Path $Bundle.directory 'profile.txt') (Join-Path $LogDirectory 'profile.txt')
    $Instance.seedPath = Join-Path $Bundle.fixtures 'player-data-seed.json'
    if ($InputSnapshot) {
        Assert-LocalPath $Instance.activeInputPath
        Publish-File $InputSnapshot $Instance.activeInputPath
    }

    $adjusted = Join-Path $Instance.directory 'UserData\ScriptSaber\adjusted'
    Assert-LocalPath $adjusted
    if (-not $PreserveSelection) {
        if ([IO.Directory]::Exists($adjusted)) {
            foreach ($file in [IO.Directory]::EnumerateFiles($adjusted, '*.scriptsaber')) {
                if ([IO.Path]::GetFileNameWithoutExtension($file) -cmatch '^[0-9a-f]{64}$') {
                    Assert-LocalPath $file
                    [IO.File]::Delete($file)
                }
            }
        }
        $selection = Join-Path $Instance.directory 'UserData\ScriptSaber\runtime-state.json'
        Assert-LocalPath $selection
        if ([IO.File]::Exists($selection)) {
            [IO.File]::Copy($selection, (Join-Path $LogDirectory 'previous-settings.json'))
        }
        $state = '{"version":1,"enabled":true,"selected":"active.scriptsaber"}'
        if ($MenuSelection) {
            $state = '{"version":1}'
        }
        $trialState = Join-Path $LogDirectory 'initial-runtime-state.json'
        [IO.File]::WriteAllText($trialState, $state, $utf8)
        Publish-File $trialState $selection
    }
    [IO.File]::Delete($quarantine)
    return $Bundle.version
}

function New-HarnessStartInfo($Instance, [string] $UnityLog) {
    if ([IO.File]::Exists((Join-Path $Instance.directory '.scriptsaber-harness-quarantine'))) {
        throw 'The instance must complete a full bundle deployment before launch.'
    }
    $persistentDir = Join-Path $Instance.directory 'UserData\ScriptSaber.TestHarness\PersistentData'
    Assert-LocalPath $persistentDir
    $canonicalPersistentDir = Resolve-CanonicalWindowsPath $persistentDir
    Assert-LocalPath $canonicalPersistentDir
    $userLocalLow = Get-UserBeatSaberLocalLow
    if (Test-HarnessPathsOverlap $canonicalPersistentDir $userLocalLow) {
        throw 'Refusing to use persistent data directory overlapping user Beat Saber LocalLow.'
    }
    $null = [IO.Directory]::CreateDirectory($canonicalPersistentDir)
    [ScriptSaber.TestHarness.Execution.LocalPathGuard]::AssertSafeDirectoryTree($canonicalPersistentDir)
    $seedPath = $Instance.seedPath
    $playerDataPath = Join-Path $canonicalPersistentDir 'PlayerData.dat'
    $fileStorageDll = Join-Path $Instance.directory 'Beat Saber_Data\Managed\BGLib.FileStorage.dll'
    Assert-LocalPath $fileStorageDll
    $usesFileStorage = [IO.File]::Exists($fileStorageDll)
    if ($usesFileStorage -and -not [IO.File]::Exists($playerDataPath)) {
        if (-not [IO.File]::Exists($seedPath)) {
            throw "Required PlayerData seed fixture is missing: $seedPath"
        }
        [IO.File]::Copy($seedPath, $playerDataPath)
    }
    $startInfo = [Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $Instance.executable
    $startInfo.WorkingDirectory = $Instance.directory
    $startInfo.UseShellExecute = $false
    $startInfo.Arguments = 'fpfc --no-yeet -screen-fullscreen 0 -screen-width 1280 -screen-height 720 -logFile "{0}"' -f $UnityLog
    $startInfo.EnvironmentVariables['SteamAppId'] = '620980'
    $startInfo.EnvironmentVariables['SteamGameId'] = '620980'
    $startInfo.EnvironmentVariables['SCRIPTSABER_HARNESS_PERSISTENT_DATA_DIR'] = $canonicalPersistentDir
    return $startInfo
}

function Get-CapturedImages([string] $Directory) {
    $surfaceReflectionImages = @($surfaceReflectionMenuImage) + @(Get-SurfaceReflectionImages 'menu-model') +
        @(Get-SurfaceReflectionImages 'menu-handheld') + @(Get-SurfaceReflectionImages 'gameplay')
    foreach ($image in ($motionImages + $eventImages + $menuImages + $menuPaneImages + $menuOffImage +
        $handheldImages + $surfaceReflectionImages)) {
        if ([IO.File]::Exists((Join-Path $Directory $image))) { $image }
    }
    Get-ReflectionImages $Directory
}

function Get-HarnessArtifacts([string] $Directory) {
    $artifacts = @{}
    foreach ($artifact in (@(
        'input.scriptsaber', 'cargo.log', 'dotnet.log', 'profile.txt', 'unity.log', 'bsipa.log', 'harness.log',
        'game.stdout.log', 'game.stderr.log', 'ready.json', 'request.json', 'result.json',
        'done.json', 'error.json', 'diagnostics.json', 'session.json', 'stop.json', 'shutdown.json'
    ) + @(Get-CapturedImages $Directory))) {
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
