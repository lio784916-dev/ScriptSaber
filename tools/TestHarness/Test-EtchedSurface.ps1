[CmdletBinding()]
param(
    [string] $BaselineRunId,
    [string] $RepeatRunId,
    [string] $NoColorNoiseRunId,
    [string] $NoNormalNoiseRunId,
    [string] $NoLight0RunId,
    [string] $NoLight1RunId
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')

$runIdPattern = '\A[0-9a-f]{32}\z'
$partNames = @('body', 'rib', 'handle', 'collar')
$surfaceFields = @(
    'stripeParams', 'stripeColorA', 'stripeColorB', 'colorNoiseParams', 'colorNoiseSeed',
    'normalNoiseParams', 'normalNoiseSeed', 'matCapColor', 'matCapLight0', 'matCapLight0Color',
    'matCapLight1', 'matCapLight1Color', 'matCapIntensities'
)
$controls = [ordered]@{
    colorNoise = $NoColorNoiseRunId
    normalNoise = $NoNormalNoiseRunId
    light0 = $NoLight0RunId
    light1 = $NoLight1RunId
}

function Assert-VectorNear($Value, $Reference, [int] $Length, [double] $Tolerance, [string] $Name) {
    Assert-ObservationVector $Value $Length $Name
    Assert-ObservationVector $Reference $Length "$Name reference"
    for ($index = 0; $index -lt $Length; $index++) {
        if ([math]::Abs($Value[$index] - $Reference[$index]) -gt $Tolerance) {
            throw "$Name differs from the expected vector."
        }
    }
}

function Assert-SurfaceControl($Part, $Reference, [string] $Effect, [string] $Name) {
    $surface = $Part.surface
    $referenceSurface = $Reference.surface
    $changed = $Effect -ne '' -and $Part.name -cne 'handle'
    if ($Part.materialShader -cne 'ScriptSaber/Surface' -or $surface.matches -isnot [bool] -or
        $surface.matches -ne (-not $changed) -or -not (Test-FiniteNumber $surface.matCapEnabled) -or
        $surface.matCapEnabled -ne $referenceSurface.matCapEnabled) {
        throw "$Name does not identify the expected surface shader and material."
    }

    $overrides = @{}
    if ($changed) {
        switch ($Effect) {
            'colorNoise' {
                $overrides.colorNoiseParams = @(0, 1, 1, 0)
                $overrides.colorNoiseSeed = @(0, 0, 0, 0)
            }
            'normalNoise' {
                $overrides.normalNoiseParams = @(0, 0, 0, 0)
                $overrides.normalNoiseSeed = @(0, 0, 0, 0)
            }
            'light0' { $overrides.matCapIntensities = @(0, 0.4, 0, 0) }
            'light1' { $overrides.matCapIntensities = @(1, 0, 0, 0) }
        }
    }
    foreach ($field in $surfaceFields) {
        $expected = if ($overrides.ContainsKey($field)) { $overrides[$field] } else { $referenceSurface.$field }
        Assert-VectorNear $surface.$field $expected 4 0.0000001 "$Name.surface.$field"
    }
}

function Read-EtchedSurfaceRun([string] $RunId, [string] $Effect, $Reference) {
    $directory = Join-Path (Get-HarnessRepository) "target\harness\runs\$RunId"
    $run = @{ directory = $directory; runId = $RunId }
    $result = Read-Signal $run 'result' '01'
    $done = Read-Signal $run 'done' '01'
    $outcome = if ($Effect) { 'failed' } else { 'passed' }
    if ($result.outcome -cne $outcome -or $done.outcome -cne $outcome) {
        throw "Run $RunId must have $outcome result.json and done.json."
    }

    $observed = $result.observed
    if ($result.sessionId -cnotmatch $runIdPattern -or -not (Test-Integer $result.processId) -or $result.processId -le 0 -or
        $observed.processId -ne $result.processId -or $observed.fpfc -isnot [bool] -or -not $observed.fpfc -or
        $observed.scene -cne 'StandardGameplay' -or $observed.mode -cne 'Solo' -or $observed.song -cne 'ScriptSaber Harness' -or
        $observed.characteristic -cne 'Standard' -or $observed.difficulty -cne 'Normal' -or
        @('Linear', 'Gamma') -cnotcontains $observed.activeColorSpace -or $observed.expectEtchedSaberFull -isnot [bool] -or
        -not $observed.expectEtchedSaberFull -or $result.screenshot -cne 'frame.png') {
        throw "Run $RunId must identify a resident FPFC Solo full Etched Saber fixture."
    }
    Assert-SessionSignal $done 'done' $result.sessionId $result.processId
    $artifacts = @('result.json', 'harness.log') + $motionImages
    if ($done.artifacts -isnot [array] -or $done.artifacts.Count -ne $artifacts.Count -or
        @($artifacts | Where-Object { $done.artifacts -cnotcontains $_ }).Count -ne 0) {
        throw "Run $RunId does not identify all completed motion artifacts."
    }
    $hash = $result.inputSha256
    if ($hash -cnotmatch '\A[0-9a-f]{64}\z' -or $observed.sourceReads -ne 1 -or $done.inputSha256 -cne $hash -or
        $observed.appliedInputSha256 -cne $hash -or $observed.expectedInputSha256 -cne $hash -or
        $observed.inputSha256 -cne $hash) {
        throw "Run $RunId does not identify the source used in gameplay."
    }

    $assertions = @($result.assertions.PSObject.Properties)
    $required = @('inputMatchesRequest', 'noGameErrors', 'allFramesNamedMeshPresence', 'allFramesNamedMeshGeometry',
        'allFramesNamedMeshPlacement', 'allFramesNamedMeshMaterial', 'allFramesEtchedSurfaceUniforms', 'allFramesGripStripeContrast')
    if ($result.gameErrors -isnot [array] -or $result.gameErrors.Count -ne 0 -or
        @($required | Where-Object { $assertions.Name -cnotcontains $_ }).Count -ne 0) {
        throw "Run $RunId is missing a required assertion or contains game errors."
    }
    foreach ($assertion in $assertions) {
        $expected = -not ($Effect -and $assertion.Name -ceq 'allFramesEtchedSurfaceUniforms')
        if ($assertion.Value -isnot [bool] -or $assertion.Value -ne $expected) {
            throw "Run $RunId has an unexpected outcome for $($assertion.Name)."
        }
    }

    if ($null -ne $Reference) {
        $referenceAssertions = @($Reference.assertions.PSObject.Properties)
        if ($result.sessionId -cne $Reference.sessionId -or $result.processId -ne $Reference.processId -or
            $observed.activeColorSpace -cne $Reference.observed.activeColorSpace -or $observed.levelId -cne $Reference.observed.levelId -or
            $observed.camera -cne $Reference.observed.camera -or $assertions.Count -ne $referenceAssertions.Count -or
            @($referenceAssertions.Name | Where-Object { $assertions.Name -cnotcontains $_ }).Count -ne 0) {
            throw "Run $RunId does not match the baseline session, process, fixture, or assertion set."
        }
        if (($hash -ceq $Reference.inputSha256) -ne ($Effect -eq '')) {
            throw "Run $RunId does not use the expected baseline or control input."
        }
    }

    if ($result.frames -isnot [array] -or $result.frames.Count -ne $motionImages.Count) {
        throw "Run $RunId must contain all six motion frames."
    }
    for ($index = 0; $index -lt $result.frames.Count; $index++) {
        $frame = $result.frames[$index]
        $frameName = "$RunId.$($frame.image)"
        Assert-MotionFrameIdentity $frame $index
        $referenceFrame = if ($null -ne $Reference) { $Reference.frames[$index] } else { $frame }
        if ($frame.width -ne $referenceFrame.width -or $frame.height -ne $referenceFrame.height) {
            throw "$frameName resolution differs from the baseline."
        }
        Assert-VectorNear $frame.cameraPositionWorld $referenceFrame.cameraPositionWorld 3 0.00001 "$frameName camera position"
        Assert-VectorNear $frame.cameraRotationWorld $referenceFrame.cameraRotationWorld 4 0.00001 "$frameName camera rotation"
        foreach ($side in @('left', 'right')) {
            $saber = $frame.$side
            $referenceSaber = $referenceFrame.$side
            $name = "$frameName.$side"
            foreach ($field in @('gameBladeBaseWorld', 'gameBladeTipWorld', 'renderedBladeBaseWorld', 'renderedBladeTipWorld')) {
                Assert-VectorNear $saber.$field $referenceSaber.$field 3 0.00001 "$name.$field"
            }
            if ($saber.namedMeshes -isnot [array] -or $saber.namedMeshes.Count -ne $partNames.Count) {
                throw "$name must contain all four Etched Saber meshes."
            }
            for ($partIndex = 0; $partIndex -lt $partNames.Count; $partIndex++) {
                $part = $saber.namedMeshes[$partIndex]
                $referencePart = $referenceSaber.namedMeshes[$partIndex]
                $partName = "$name.$($partNames[$partIndex])"
                $expectedKind = if ($partIndex -lt 2) { 'blade' } else { 'grip' }
                if ($part.name -cne $partNames[$partIndex] -or $part.kind -cne $expectedKind -or
                    -not (Test-Integer $part.vertexCount) -or $part.vertexCount -lt 1 -or
                    -not (Test-Integer $part.indexCount) -or $part.indexCount -lt 3 -or
                    $part.vertexCount -ne $referencePart.vertexCount -or $part.indexCount -ne $referencePart.indexCount -or
                    $part.rendererShown -ne $true -or $part.inViewport -ne $true -or $part.finiteMesh -ne $true) {
                    throw "$partName does not identify the expected visible geometry."
                }
                foreach ($field in @('boundsMinMm', 'boundsMaxMm', 'boundsSizeMm', 'viewportMin', 'viewportMax')) {
                    Assert-VectorNear $part.$field $referencePart.$field 3 0.00001 "$partName.$field"
                }
                if ($null -eq $Reference) {
                    Assert-EtchedSaberSurface $part $partName ($part.name -ceq 'handle')
                } else {
                    Assert-SurfaceControl $part $referencePart $Effect $partName
                }
                if ($part.name -ceq 'collar') {
                    Assert-VectorNear $part.materialRgba $referencePart.materialRgba 4 0.00001 "$partName.materialRgba"
                    Assert-BladePixels $part.pixels "$partName.pixels" ([long] $frame.width * $frame.height)
                    if ($part.pixels.sampleCount -lt 16 -or $part.pixels.sampleCount -ne $referencePart.pixels.sampleCount) {
                        throw "$partName pixel crop differs from the baseline or has too few samples."
                    }
                }
            }
        }
    }
    return $result
}

function Compare-ColorEffect($Baseline, $Repeat, $Control) {
    $samples = @(for ($index = 0; $index -lt $motionImages.Count; $index++) {
        foreach ($hand in @('left', 'right')) {
            $first = $Baseline.frames[$index].$hand.namedMeshes[3].pixels
            $second = $Repeat.frames[$index].$hand.namedMeshes[3].pixels
            $changed = $Control.frames[$index].$hand.namedMeshes[3].pixels
            $repeatDifference = [math]::Abs($first.meanLuma - $second.meanLuma)
            $baselineMean = ($first.meanLuma + $second.meanLuma) / 2.0
            $controlDifference = [math]::Abs($changed.meanLuma - $baselineMean)
            # Compare the crop average with the repeat at the same camera, pose, and hand.
            $minimumDifference = [math]::Max(0.001, 2 * $repeatDifference + 0.00075)
            [ordered]@{
                image = $motionImages[$index]
                hand = $hand
                sampleCount = $first.sampleCount
                baselineLuma = $first.meanLuma
                repeatLuma = $second.meanLuma
                controlLuma = $changed.meanLuma
                repeatDifference = $repeatDifference
                controlDifference = $controlDifference
                minimumDifference = $minimumDifference
                exceedsRepeat = $controlDifference -gt $minimumDifference
            }
        }
    })
    $clearSamples = @($samples | Where-Object { $_.exceedsRepeat }).Count
    return [ordered]@{
        runId = $Control.runId
        meanRepeatDifference = ($samples | ForEach-Object { $_.repeatDifference } | Measure-Object -Average).Average
        meanControlDifference = ($samples | ForEach-Object { $_.controlDifference } | Measure-Object -Average).Average
        clearSamples = $clearSamples
        ok = $clearSamples -ge 2
        samples = $samples
    }
}

$summary = [ordered]@{
    ok = $false
    baselineRunId = $BaselineRunId
    repeatRunId = $RepeatRunId
    controlRunIds = $controls
    exitCode = 1
}
try {
    $runIds = @($BaselineRunId, $RepeatRunId) + @($controls.Values)
    if (@($runIds | Where-Object { $_ -cnotmatch $runIdPattern }).Count -ne 0 -or
        @($runIds | Sort-Object -Unique).Count -ne 6) {
        throw 'Supply six distinct 32-character lowercase hexadecimal run IDs.'
    }
    $baseline = Read-EtchedSurfaceRun $BaselineRunId '' $null
    $repeat = Read-EtchedSurfaceRun $RepeatRunId '' $baseline
    $summary.sessionId = $baseline.sessionId
    $summary.processId = $baseline.processId
    $summary.effects = [ordered]@{}
    $hashes = @($baseline.inputSha256)
    foreach ($effect in $controls.Keys) {
        $control = Read-EtchedSurfaceRun $controls[$effect] $effect $baseline
        if ($hashes -ccontains $control.inputSha256) {
            throw "Control run $($control.runId) reused another input."
        }
        $hashes += $control.inputSha256
        $summary.effects[$effect] = Compare-ColorEffect $baseline $repeat $control
    }
    $summary.ok = @($summary.effects.Values | Where-Object { -not $_.ok }).Count -eq 0
    $summary.exitCode = if ($summary.ok) { 0 } else { 2 }
} catch {
    $summary.message = $_.Exception.Message
}
Write-HarnessSummary $summary
exit $summary.exitCode
