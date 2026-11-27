[CmdletBinding()]
param(
    [string] $DarkRunId,
    [string] $BaseRunId,
    [string] $BrightRunId
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')

function Read-GreenPrismRun([string] $RunId, [double] $Emission, $Reference) {
    if ($RunId -cnotmatch '\A[0-9a-f]{32}\z') {
        throw 'Each run ID must be a 32-character lowercase hexadecimal ID.'
    }
    $directory = Join-Path (Get-HarnessRepository) ("target\harness\runs\$RunId")
    $run = @{ directory = $directory; runId = $RunId }
    $result = Read-Signal $run 'result' '01'
    $done = Read-Signal $run 'done' '01'
    if ($result.outcome -cne 'passed' -or $done.outcome -cne 'passed') {
        throw "Run $RunId must have a passed result.json and done.json."
    }

    $observed = $result.observed
    if ($result.sessionId -cnotmatch '\A[0-9a-f]{32}\z' -or
        -not (Test-Integer $result.processId) -or $result.processId -le 0 -or
        $observed.processId -ne $result.processId -or $observed.fpfc -ne $true -or
        $observed.scene -cne 'StandardGameplay' -or $observed.mode -cne 'Solo' -or
        $observed.song -cne 'ScriptSaber Harness') {
        throw "Run $RunId must identify a resident FPFC Solo fixture."
    }
    Assert-SessionSignal $done 'done' $result.sessionId $result.processId
    Assert-Artifacts $directory $done (@('result.json', 'harness.log') + $motionImages)

    $hash = (Get-FileHash -LiteralPath (Join-Path $directory 'input.scriptsaber') -Algorithm SHA256).Hash
    if ($result.inputSha256 -ne $hash -or $done.inputSha256 -ne $hash -or $observed.appliedInputSha256 -ne $hash) {
        throw "Run $RunId does not identify the displayed input snapshot."
    }
    if ($observed.expectedColor -cne '#40C080' -or -not (Test-FiniteNumber $observed.expectedEmission) -or
        $observed.expectedEmission -ne $Emission) {
        throw "Run $RunId must expect #40C080 at emission $Emission."
    }
    $bounds = $observed.expectedBoundsMm
    Assert-ObservationVector $bounds 3 "$RunId.expectedBoundsMm"
    Assert-ExpectedBounds $bounds
    if ($null -ne $Reference -and ($result.sessionId -cne $Reference.sessionId -or
        $result.processId -ne $Reference.processId -or
        ($bounds -join ',') -cne ($Reference.observed.expectedBoundsMm -join ','))) {
        throw "Run $RunId must use the same session, process, and blade dimensions as the dark run."
    }
    if ($result.frames -isnot [array] -or $result.frames.Count -ne $motionImages.Count) {
        throw "Run $RunId must contain all six motion frames."
    }
    for ($index = 0; $index -lt $result.frames.Count; $index++) {
        $frame = $result.frames[$index]
        Assert-MotionFrameIdentity $frame $index
        Assert-ObservationVector $frame.cameraPositionWorld 3 "$RunId.$($frame.image).cameraPositionWorld"
        Assert-ObservationVector $frame.cameraRotationWorld 4 "$RunId.$($frame.image).cameraRotationWorld"
        if ($null -ne $Reference) {
            $referenceFrame = $Reference.frames[$index]
            if ($frame.width -ne $referenceFrame.width -or $frame.height -ne $referenceFrame.height -or
                ($frame.cameraPositionWorld -join ',') -cne ($referenceFrame.cameraPositionWorld -join ',') -or
                ($frame.cameraRotationWorld -join ',') -cne ($referenceFrame.cameraRotationWorld -join ',')) {
                throw "Run $RunId camera or frame size differs at $($frame.image)."
            }
        }
        foreach ($side in @('left', 'right')) {
            $name = "$RunId.$($frame.image).$side"
            Assert-BladeObservation $frame.$side $name $bounds
            Assert-BladePixels $frame.$side.bladePixels "$name.bladePixels" ([long] $frame.width * $frame.height)
        }
    }
    return $result
}

function Test-GreenWithoutWhite($Pixels) {
    return $Pixels.whitePixelCount -eq 0 -and $Pixels.meanRgb[1] -gt $Pixels.meanRgb[0] -and
        $Pixels.meanRgb[1] -gt $Pixels.meanRgb[2]
}

$summary = [ordered]@{
    ok = $false
    darkRunId = $DarkRunId
    baseRunId = $BaseRunId
    brightRunId = $BrightRunId
    exitCode = 1
}
try {
    $dark = Read-GreenPrismRun $DarkRunId 0 $null
    $base = Read-GreenPrismRun $BaseRunId 1 $dark
    $bright = Read-GreenPrismRun $BrightRunId 1.5 $dark
    $summary.sessionId = $dark.sessionId
    $summary.processId = $dark.processId
    $summary.comparisons = @(for ($index = 0; $index -lt $motionImages.Count; $index++) {
        foreach ($side in @('left', 'right')) {
            $darkPixels = $dark.frames[$index].$side.bladePixels
            $basePixels = $base.frames[$index].$side.bladePixels
            $brightPixels = $bright.frames[$index].$side.bladePixels
            [ordered]@{
                image = $motionImages[$index]
                view = $base.frames[$index].view
                phase = $base.frames[$index].phase
                hand = $side
                dark = $darkPixels
                base = $basePixels
                bright = $brightPixels
                increasingLuma = $darkPixels.meanLuma -lt $basePixels.meanLuma -and $basePixels.meanLuma -lt $brightPixels.meanLuma
                baseGreenWithoutWhite = Test-GreenWithoutWhite $basePixels
                brightGreenWithoutWhite = Test-GreenWithoutWhite $brightPixels
            }
        }
    })
    $summary.failedComparisons = @($summary.comparisons | Where-Object {
        -not $_.increasingLuma -or -not $_.baseGreenWithoutWhite -or -not $_.brightGreenWithoutWhite
    }).Count
    $summary.ok = $summary.failedComparisons -eq 0
    $summary.exitCode = if ($summary.ok) { 0 } else { 2 }
} catch {
    $summary.message = $_.Exception.Message
}
Write-HarnessSummary $summary
exit $summary.exitCode
