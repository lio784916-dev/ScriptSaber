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

function Assert-BoxMaterial($Blade, [string] $Name, $Expectation, [long] $FramePixels, [switch] $Handle) {
    if ($Blade.materialShader -isnot [string] -or [string]::IsNullOrWhiteSpace($Blade.materialShader)) {
        throw "The successful result does not identify the $Name material shader."
    }
    if ($Expectation.expectedColor -ceq 'context.playerColor' -or $null -ne $Blade.playerColorRgba) {
        Assert-ObservationVector $Blade.playerColorRgba 4 "$Name.playerColorRgba"
    }
    Assert-ObservationVector $Blade.expectedMaterialRgba 4 "$Name.expectedMaterialRgba"
    Assert-ObservationVector $Blade.materialRgba 4 "$Name.materialRgba"
    for ($channel = 0; $channel -lt 4; $channel++) {
        $expected = $Blade.expectedMaterialRgba[$channel]
        if ([math]::Abs($Blade.materialRgba[$channel] - $expected) -gt [math]::Max(1.0, [math]::Abs($expected)) * 0.00001) {
            throw "The measured $Name material differs from its expected RGBA."
        }
    }

    $pixelField = if ($Handle) { 'pixels' } else { 'bladePixels' }
    $required = if ($Handle) { $Expectation.requirePixels } else { $Expectation.requireBladePixels }
    $pixels = $Blade.$pixelField
    if ($null -eq $pixels -and -not $required) {
        return
    }
    Assert-BladePixels $pixels "$Name.$pixelField" $FramePixels
}

function Assert-BladePixels($Pixels, [string] $Name, [long] $FramePixels) {
    if (-not (Test-Integer $pixels.sampleCount) -or $pixels.sampleCount -le 0 -or $pixels.sampleCount -gt $FramePixels -or
        -not (Test-Integer $pixels.whitePixelCount) -or $pixels.whitePixelCount -lt 0 -or
        $pixels.whitePixelCount -gt $pixels.sampleCount -or -not (Test-FiniteNumber $pixels.meanLuma)) {
        throw "The successful result is missing valid $Name pixel measurements."
    }
    Assert-ObservationVector $pixels.meanRgb 3 "$Name.meanRgb"
    foreach ($value in $pixels.meanRgb) {
        if ($value -lt 0 -or $value -gt 1) {
            throw "The $Name mean RGB measurement is outside 0 through 1."
        }
    }
    $luma = 0.2126 * $pixels.meanRgb[0] + 0.7152 * $pixels.meanRgb[1] + 0.0722 * $pixels.meanRgb[2]
    if ([math]::Abs($pixels.meanLuma - $luma) -gt 0.000001) {
        throw "The $Name mean luma disagrees with the measured RGB."
    }
}

function Assert-BladeObservation($Blade, [string] $Name, [double[]] $Bounds, $Profile) {
    if ($Blade.standardRenderersHidden -isnot [bool] -or -not $Blade.standardRenderersHidden) {
        throw "The successful result is missing or contradicts $Name.standardRenderersHidden."
    }
    Assert-MeshObservation $Blade $Name $Bounds -Profile $Profile
}

function Assert-MeshObservation($Blade, [string] $Name, [double[]] $Bounds, $Profile, [switch] $Handle,
    [switch] $Cylinder, [double[]] $MinimumMm, [double[]] $MaximumMm) {
    foreach ($field in @('rendererShown', 'finiteMesh', 'expectedBounds', 'inViewport')) {
        if ($Blade.$field -isnot [bool] -or -not $Blade.$field) {
            throw "The successful result is missing or contradicts $Name.$field."
        }
    }
    if (-not (Test-Integer $Blade.meshInstanceId) -or $Blade.meshInstanceId -eq 0 -or
        -not (Test-Integer $Blade.vertexCount) -or -not (Test-Integer $Blade.indexCount)) {
        throw "The successful result is missing or contradicts the observed $Name mesh."
    }
    if ($Cylinder) {
        if ($Blade.vertexCount -ne 132 -or $Blade.indexCount -ne 384 -or $Blade.cylinderMatches -isnot [bool] -or
            -not $Blade.cylinderMatches) {
            throw "The observed $Name cylinder does not match the expected rings and mesh counts."
        }
    } elseif ($null -eq $Profile) {
        if ($Blade.vertexCount -ne 24 -or $Blade.indexCount -ne 36) {
            throw "The observed $Name box does not have 24 vertices and 36 indices."
        }
    } elseif ($Blade.vertexCount -lt 6 -or $Blade.indexCount -lt 24 -or $Blade.indexCount % 3 -ne 0) {
        throw "The observed $Name profile does not have enough vertices and triangles for a closed extrusion."
    }

    foreach ($field in @('boundsMinMm', 'boundsMaxMm', 'boundsSizeMm', 'viewportMin', 'viewportMax')) {
        Assert-ObservationVector $Blade.$field 3 "$Name.$field"
    }
    $minZ = if ($Handle) { -$Bounds[2] } else { 0 }
    $maxZ = if ($Handle) { 0 } else { $Bounds[2] }
    $expectedMin = @((-$Bounds[0] / 2), (-$Bounds[1] / 2), $minZ)
    $expectedMax = @(($Bounds[0] / 2), ($Bounds[1] / 2), $maxZ)
    if ($null -ne $MinimumMm) { $expectedMin = $MinimumMm }
    if ($null -ne $MaximumMm) { $expectedMax = $MaximumMm }
    if ($null -ne $Profile) {
        if ($Blade.expectedProfile -isnot [bool] -or -not $Blade.expectedProfile) {
            throw "The successful result is missing or contradicts $Name.expectedProfile."
        }
        if ($Blade.contourMatches -isnot [bool] -or -not $Blade.contourMatches) {
            throw "The observed $Name tip contour differs from the scaled base contour."
        }
        foreach ($field in @('baseBoundsMinMm', 'baseBoundsMaxMm', 'tipBoundsMinMm', 'tipBoundsMaxMm')) {
            Assert-ObservationVector $Blade.$field 2 "$Name.$field"
        }
        Assert-ObservationVector $Blade.measuredEndScale 2 "$Name.measuredEndScale"
        for ($axis = 0; $axis -lt 2; $axis++) {
            $baseMin = $Profile.baseMinMm[$axis]
            $baseMax = $baseMin + $Bounds[$axis]
            $tipMin = $baseMin * $Profile.endScale
            $tipMax = $baseMax * $Profile.endScale
            if ([math]::Abs($Blade.baseBoundsMinMm[$axis] - $baseMin) -gt 0.1 -or
                [math]::Abs($Blade.baseBoundsMaxMm[$axis] - $baseMax) -gt 0.1 -or
                [math]::Abs($Blade.tipBoundsMinMm[$axis] - $tipMin) -gt 0.1 -or
                [math]::Abs($Blade.tipBoundsMaxMm[$axis] - $tipMax) -gt 0.1 -or
                $Blade.baseBoundsMaxMm[$axis] -le $Blade.baseBoundsMinMm[$axis] -or
                $Blade.tipBoundsMaxMm[$axis] -le $Blade.tipBoundsMinMm[$axis]) {
                throw "The observed $Name base or tip does not match the requested profile."
            }
            $baseSize = $Blade.baseBoundsMaxMm[$axis] - $Blade.baseBoundsMinMm[$axis]
            $tipSize = $Blade.tipBoundsMaxMm[$axis] - $Blade.tipBoundsMinMm[$axis]
            $ratio = $tipSize / $baseSize
            if ($Blade.measuredEndScale[$axis] -le 0 -or
                [math]::Abs($ratio - $Profile.endScale) -gt 0.001 -or
                [math]::Abs($Blade.measuredEndScale[$axis] - $ratio) -gt [math]::Max($ratio * 0.00001, 0.000001)) {
                throw "The observed $Name scale disagrees with its measured base and tip."
            }
            $expectedMin[$axis] = [math]::Min($baseMin, $tipMin)
            $expectedMax[$axis] = [math]::Max($baseMax, $tipMax)
        }
    }
    for ($axis = 0; $axis -lt 3; $axis++) {
        $expectedSize = $expectedMax[$axis] - $expectedMin[$axis]
        if ([math]::Abs($Blade.boundsMinMm[$axis] - $expectedMin[$axis]) -gt 0.1 -or
            [math]::Abs($Blade.boundsMaxMm[$axis] - $expectedMax[$axis]) -gt 0.1 -or
            [math]::Abs($Blade.boundsSizeMm[$axis] - $expectedSize) -gt 0.1 -or
            $Blade.viewportMax[$axis] -lt $Blade.viewportMin[$axis] -or $Blade.viewportMin[$axis] -le 0) {
            throw "The observed $Name bounds disagree with the expected dimensions or viewport."
        }
        if ($axis -lt 2 -and ($Blade.viewportMax[$axis] -ge 1 -or $Blade.viewportMax[$axis] -le $Blade.viewportMin[$axis])) {
            throw "The observed $Name bounds are outside the viewport."
        }
    }
}

function Assert-HandleObservation($Saber, [string] $Name, $Expectation, $ExpectedMeshId, [long] $FramePixels, [switch] $Cylinder) {
    $expectedCount = [int] ($null -ne $Expectation)
    if (-not (Test-Integer $Saber.handleRendererCount) -or $Saber.handleRendererCount -ne $expectedCount -or
        ($null -ne $Saber.handle) -ne ($expectedCount -eq 1)) {
        throw "The successful result does not contain the requested number of handle renderers at $Name."
    }
    if ($expectedCount -eq 0) {
        return
    }
    $handle = $Saber.handle
    Assert-MeshObservation $handle $Name $Expectation.expectedBoundsMm -Handle -Cylinder:$Cylinder
    Assert-BoxMaterial $handle $Name $Expectation $FramePixels -Handle
    foreach ($field in @('rendererInstanceId', 'materialInstanceId')) {
        if (-not (Test-Integer $Saber.$field) -or $Saber.$field -eq 0 -or
            -not (Test-Integer $handle.$field) -or $handle.$field -eq 0) {
            throw "The successful result does not identify both parts' $field values at $Name."
        }
    }
    if ($handle.meshInstanceId -ne $ExpectedMeshId -or $handle.meshInstanceId -eq $Saber.meshInstanceId -or
        $handle.rendererInstanceId -eq $Saber.rendererInstanceId -or $handle.materialInstanceId -eq $Saber.materialInstanceId) {
        throw "The successful result does not identify the independent handle mesh, renderer, and material at $Name."
    }
    Assert-ObservationVector $handle.renderedRootWorld 3 "$Name.renderedRootWorld"
    Assert-ObservationVector $handle.renderedEndWorld 3 "$Name.renderedEndWorld"
    if ($handle.renderedTracksGame -isnot [bool] -or -not $handle.renderedTracksGame -or
        -not (Test-FiniteNumber $handle.renderedLengthMm) -or -not (Test-FiniteNumber $handle.renderedRootErrorMm) -or
        -not (Test-FiniteNumber $handle.renderedDirectionErrorDegrees) -or
        [math]::Abs($handle.renderedLengthMm - $Expectation.expectedBoundsMm[2]) -gt 0.1 -or
        $handle.renderedRootErrorMm -lt 0 -or $handle.renderedRootErrorMm -gt 1 -or
        $handle.renderedDirectionErrorDegrees -lt 0 -or $handle.renderedDirectionErrorDegrees -gt 0.1) {
        throw "The rendered handle at $Name does not extend backwards from the measured game blade root."
    }
}

function Get-EtchedSaberMotionColor([single] $Speed, [int[]] $Rest, [int[]] $Fast) {
    $amount = [math]::Min([double] $Speed / 8.0, 1.0)
    $channels = foreach ($index in 0..2) {
        [int] [math]::Floor($rest[$index] + ($fast[$index] - $rest[$index]) * $amount + 0.5)
    }
    return ('#{0:X2}{1:X2}{2:X2}' -f $channels[0], $channels[1], $channels[2])
}

function Get-EtchedSaberLight([double] $Angle, [double] $Tilt, [double] $Width) {
    $radians = [math]::PI / 180.0
    $sinTilt = [math]::Sin($Tilt * $radians)
    return @(($sinTilt * [math]::Cos($Angle * $radians)), ($sinTilt * [math]::Sin($Angle * $radians)),
        [math]::Cos($Tilt * $radians), [math]::Cos($Width * $radians))
}

function Assert-EtchedSaberSurface($Part, [string] $Name, [bool] $Grip) {
    $surface = $Part.surface
    if ($Part.materialShader -cne 'ScriptSaber/Surface' -or $surface.matches -isnot [bool] -or -not $surface.matches) {
        throw "The successful result is missing the verified ScriptSaber surface shader and uniforms at $Name."
    }
    $matCap = if ($Grip) { 0 } else { 1 }
    if (-not (Test-FiniteNumber $surface.matCapEnabled) -or $surface.matCapEnabled -ne $matCap) {
        throw "The successful result has the wrong MatCap setting at $Name."
    }
    $vectors = if ($Grip) {
        @{
            stripeParams = @(12, 1, 0, 0); stripeColorA = @(1, 1, 1, 1)
            stripeColorB = @((128 / 255), (128 / 255), (128 / 255), 1)
            colorNoiseParams = @(0, 1, 1, 0); normalNoiseParams = @(0, 0, 0, 0)
        }
    } else {
        @{
            stripeParams = @(0, 0, 0, 0)
            colorNoiseParams = @(0.0015, 0.82, 1, 0); colorNoiseSeed = @(7, 0, 0, 0)
            normalNoiseParams = @(0.0015, 0.00008, 0, 0); normalNoiseSeed = @(7, 0, 0, 0)
            matCapColor = @((0xC6 / 255), (0xC6 / 255), (0xC6 / 255), 1)
            matCapLight0 = Get-EtchedSaberLight 135 35 12
            matCapLight0Color = @(1, 1, 1, 1)
            matCapLight1 = Get-EtchedSaberLight 310 55 25
            matCapLight1Color = @((0xA3 / 255), (0xCF / 255), 1, 1)
            matCapIntensities = @(1, 0.4, 0, 0)
        }
    }
    foreach ($field in $vectors.Keys) {
        Assert-ObservationVector $surface.$field 4 "$Name.surface.$field"
        for ($index = 0; $index -lt 4; $index++) {
            $expected = $vectors[$field][$index]
            if ([math]::Abs($surface.$field[$index] - $expected) -gt [math]::Max([math]::Abs($expected) * 0.00001, 0.0000001)) {
                throw "The observed $Name.surface.$field disagrees with the expected value."
            }
        }
    }
    if ($Grip) {
        $stripes = $Part.gripStripes
        if ($stripes.matches -isnot [bool] -or -not $stripes.matches -or
            -not (Test-Integer $stripes.pairs) -or $stripes.pairs -ne 9 -or
            -not (Test-Integer $stripes.contrastingPairs) -or $stripes.contrastingPairs -lt 6 -or $stripes.contrastingPairs -gt 9 -or
            -not (Test-FiniteNumber $stripes.lightLuma) -or $stripes.lightLuma -gt 1 -or
            -not (Test-FiniteNumber $stripes.darkLuma) -or $stripes.darkLuma -lt 0 -or
            $stripes.lightLuma - $stripes.darkLuma -lt 0.04) {
            throw "The successful result does not show the expected alternating grip stripes at $Name."
        }
    }
}

function Assert-EtchedSaberObservation($Saber, $LeftReference, $SideReference, [string] $Name, [long] $FramePixels,
    [switch] $Motion, [switch] $Full) {
    $names = @('body', 'rib', 'handle', 'collar')
    $kinds = @('blade', 'blade', 'grip', 'grip')
    $colors = @('#A4ADB9', '#275D88', '#465369', '#C7A67A')
    $emissions = @(1.15, 1.5, 1, 1.15)
    if ($Full) { $emissions = @(1, 1.5, 1, 1) }
    if ($Saber.namedMeshes -isnot [array] -or $Saber.namedMeshes.Count -ne $names.Count) {
        throw "The successful result does not identify the four surviving $Name named meshes."
    }
    if (-not (Test-Integer $Saber.stockTrailRendererId) -or $Saber.stockTrailRendererId -eq 0 -or
        $Saber.stockTrailRendererId -ne $SideReference.stockTrailRendererId) {
        throw "The successful result is missing a consistent stock trail renderer at $Name."
    }
    if ($Motion) {
        $speed = $Saber.gameBladeSpeedMetresPerSecond
        if (-not (Test-FiniteNumber $speed) -or $speed -lt 0) {
            throw "The successful motion case does not identify the measured saber speed at $Name."
        }
        $colors[1] = Get-EtchedSaberMotionColor $speed @(0x27, 0x5D, 0x88) @(0x80, 0xE8, 0xF2)
        if ($Full) {
            $colors[0] = Get-EtchedSaberMotionColor $speed @(0x28, 0x63, 0xAD) @(0x52, 0xF4, 0xFF)
        }
    }
    $cylinderBounds = @{
        rib = @{ size = @(3, 3, 680); min = @(-1.5, 5.5, 10); max = @(1.5, 8.5, 690) }
        handle = @{ size = @(40, 40, 150); min = @(-20, -20, -150); max = @(20, 20, 0) }
        collar = @{ size = @(44, 44, 8); min = @(-22, -22, -10); max = @(22, 22, -2) }
    }
    for ($index = 0; $index -lt $names.Count; $index++) {
        $part = $Saber.namedMeshes[$index]
        $partName = "$Name.$($names[$index])"
        if ($part.name -cne $names[$index] -or $part.kind -cne $kinds[$index]) {
            throw "The successful result does not identify the expected $partName."
        }
        if (($Motion -or $null -ne $part.expectedColor) -and ($part.expectedColor -cne $colors[$index] -or
            -not (Test-FiniteNumber $part.expectedEmission) -or [math]::Abs($part.expectedEmission - $emissions[$index]) -gt 0.000001)) {
            throw "The observed $partName material expectation disagrees with the fixture and measured speed."
        }
        foreach ($field in @('meshInstanceId', 'rendererInstanceId', 'materialInstanceId')) {
            $reference = if ($field -ceq 'meshInstanceId') { $LeftReference } else { $SideReference }
            if (-not (Test-Integer $part.$field) -or $part.$field -eq 0 -or $part.$field -ne $reference.namedMeshes[$index].$field) {
                throw "The successful result is missing or contradicts $partName.$field."
            }
        }
        if ($part.tracksSaber -isnot [bool] -or -not $part.tracksSaber -or
            -not (Test-FiniteNumber $part.originErrorMm) -or $part.originErrorMm -lt 0 -or $part.originErrorMm -gt 1 -or
            -not (Test-FiniteNumber $part.directionError) -or $part.directionError -lt 0 -or $part.directionError -gt 0.1) {
            throw "The successful result is missing or contradicts $partName placement."
        }
        if ($Full) {
            Assert-EtchedSaberSurface $part $partName ($part.name -ceq 'handle')
        }
        if ($index -eq 0) {
            if ($part.meshInstanceId -ne $Saber.meshInstanceId -or $part.rendererInstanceId -ne $Saber.rendererInstanceId -or
                $part.materialInstanceId -ne $Saber.materialInstanceId) {
                throw "The observed $partName differs from the primary blade."
            }
            if ($Full) {
                $rgb = @(0..2 | ForEach-Object { [Convert]::ToInt32($colors[0].Substring(1 + 2 * $_, 2), 16) / 255.0 })
                for ($channel = 0; $channel -lt $rgb.Count; $channel++) {
                    if ([math]::Abs($Saber.materialRgba[$channel] - $rgb[$channel]) -gt 0.00001) {
                        throw "The measured $partName RGB differs from the fixture color at $speed m/s."
                    }
                }
            }
            continue
        }
        $bounds = $cylinderBounds[$part.name]
        Assert-MeshObservation $part $partName $bounds.size -Cylinder -MinimumMm $bounds.min -MaximumMm $bounds.max
        Assert-BoxMaterial $part $partName @{ expectedColor = $colors[$index]; requirePixels = $Motion -and $index -eq 1 } $FramePixels -Handle
        if (-not (Test-FiniteNumber $part.axialLengthMm) -or [math]::Abs($part.axialLengthMm - $bounds.size[2]) -gt 0.1) {
            throw "The observed $partName length differs from the expected length."
        }
        if ($part.name -ceq 'handle' -and ($part.meshInstanceId -ne $Saber.handle.meshInstanceId -or
            $part.rendererInstanceId -ne $Saber.handle.rendererInstanceId -or
            $part.materialInstanceId -ne $Saber.handle.materialInstanceId)) {
            throw "The observed $partName differs from the primary handle."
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

function Assert-MotionFrames($Frames, $Observed, [double[]] $Bounds, $Material) {
    $meshId = $Observed.left.meshInstanceId
    $handleMeshId = $Observed.left.handle.meshInstanceId
    $expectedRendererCount = Get-ExpectedReplacementRendererCount $Material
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
            $blade = $frame.$side
            $name = "$($frame.image).$side"
            Assert-BladeObservation $blade $name $Bounds $Material.expectedBladeProfile
            $framePixels = [long] $frame.width * $frame.height
            Assert-BoxMaterial $blade $name $Material $framePixels
            if ($blade.trails -isnot [array]) {
                throw "The successful result is missing the observed trails at $name."
            }
            foreach ($trail in $blade.trails) {
                foreach ($field in @('name', 'kind', 'rendererInstanceId', 'meshInstanceId', 'sampleCount', 'rendererShown', 'lengthMm', 'widthMm')) {
                    if ($null -eq $trail.$field) {
                        throw "The observed trail at $name is missing $field."
                    }
                }
                Assert-ObservationVector $trail.colorRgba 4 "$name.trail.colorRgba"
            }
            Assert-HandleObservation $blade "$Name.handle" $Material.expectedHandle $handleMeshId $framePixels -Cylinder:([bool] $Material.expectEtchedSaberStatic)
            if (-not (Test-Integer $blade.replacementRendererCount) -or $blade.replacementRendererCount -ne $expectedRendererCount) {
                throw "The successful result does not contain the expected $expectedRendererCount replacement renderers at $name."
            }
            if ($Material.expectEtchedSaberStatic) {
                Assert-EtchedSaberObservation $blade $Observed.left $Observed.$side $name $framePixels `
                    -Motion:([bool] $Material.expectEtchedSaberMotion) -Full:([bool] $Material.expectEtchedSaberFull)
            }
            if (-not (Test-Integer $blade.bladeRendererCount) -or $blade.bladeRendererCount -ne 1) {
                throw "The successful result does not contain a single blade renderer at $Name."
            }
            if ($blade.meshInstanceId -ne $meshId) {
                throw "The observed mesh generation changes at $name."
            }
            foreach ($field in @('gameBladeInViewport', 'gameBladeTracksMovement', 'renderedBladeTracksGame')) {
                if ($blade.$field -isnot [bool] -or -not $blade.$field) {
                    throw "The successful result is missing or contradicts $name.$field."
                }
            }
            foreach ($field in @(
                'gameBladeBaseWorld', 'gameBladeTipWorld', 'gameBladeBaseViewport', 'gameBladeTipViewport',
                'renderedBladeBaseWorld', 'renderedBladeTipWorld'
            )) {
                Assert-ObservationVector $blade.$field 3 "$name.$field"
            }
            foreach ($field in @('gameBladeSpeedMetresPerSecond', 'gameBladeMovementTimeSeconds')) {
                if (-not (Test-FiniteNumber $blade.$field) -or $blade.$field -le 0) {
                    throw "The successful result has an invalid $name.$field."
                }
            }
            foreach ($field in @('renderedBladeLengthMm', 'renderedBladeBaseErrorMm', 'renderedBladeDirectionErrorDegrees')) {
                if (-not (Test-FiniteNumber $blade.$field) -or $blade.$field -lt 0) {
                    throw "The successful result has an invalid $name.$field."
                }
            }
            if ([math]::Abs($blade.renderedBladeLengthMm - $Bounds[2]) -gt 0.1 -or
                $blade.renderedBladeBaseErrorMm -gt 1 -or $blade.renderedBladeDirectionErrorDegrees -gt 0.1) {
                throw "The rendered blade at $name does not align with the measured game blade."
            }
        }
    }
    $primary = $Frames[1]
    if ($primary.frame -ne $Observed.frame -or $primary.width -ne $Observed.width -or $primary.height -ne $Observed.height) {
        throw 'The observed frame metadata does not match frame.png.'
    }
    if ($Material.expectEtchedSaberStatic) {
        $parts = @($Observed.left.namedMeshes) + @($Observed.right.namedMeshes)
        if ($Observed.left.stockTrailRendererId -eq $Observed.right.stockTrailRendererId -or
            @($Observed.left.namedMeshes.meshInstanceId | Sort-Object -Unique).Count -ne 4 -or
            @($parts.rendererInstanceId | Sort-Object -Unique).Count -ne 8 -or
            @($parts.materialInstanceId | Sort-Object -Unique).Count -ne 8) {
            throw 'The observed Etched Saber resource identities contradict the expected per-part geometry, renderers, materials, or stock trails.'
        }
    }
    if ($Material.expectEtchedSaberMotion) {
        $differentHands = @($Frames | Where-Object {
            [math]::Abs($_.left.gameBladeSpeedMetresPerSecond - $_.right.gameBladeSpeedMetresPerSecond) -gt 0.1 -and
            $_.left.namedMeshes[1].expectedColor -cne $_.right.namedMeshes[1].expectedColor
        })
        if ($differentHands.Count -eq 0) {
            throw 'The successful motion case did not report different rib colors for hands moving at different speeds.'
        }
        foreach ($side in @('left', 'right')) {
            $colors = @($Frames | ForEach-Object { $_.$side.namedMeshes[1].expectedColor } | Sort-Object -Unique)
            if ($colors.Count -lt 2) {
                throw "The successful motion case did not report varying rib colors for the $side hand."
            }
        }
    }
}

function Assert-CaseResult($Result, $Done, [string] $InputSnapshot, [double[]] $Bounds, [int] $ProcessId, $Material) {
    if (@('passed', 'failed') -cnotcontains $Result.outcome -or $Done.outcome -cne $Result.outcome) {
        throw 'result.json and done.json have inconsistent outcomes.'
    }
    $failed = @()
    $gates = @(
        'leftReplacementShown', 'rightReplacementShown', 'sharedMesh', 'vertexCount',
        'indexCount', 'finiteMesh', 'bounds', 'leftInViewport', 'rightInViewport', 'noGameErrors',
        'inputMatchesRequest', 'motionFrames', 'motionTimingRecorded', 'motionViews', 'motionPhasesMatched',
        'gameBladeTracking', 'motionTrajectory', 'allFramesReplacementShown', 'allFramesMesh', 'allFramesInViewport',
        'allFramesRenderedBladeTracksGame', 'allFramesLeftMaterial', 'allFramesRightMaterial', 'requiredBladePixelsMeasured',
        'bladeRendererCounts', 'replacementRendererCounts', 'allFramesHandlePresence', 'allFramesHandleMesh', 'allFramesHandleInViewport',
        'allFramesRenderedHandleTracksGame', 'allFramesLeftHandleMaterial', 'allFramesRightHandleMaterial', 'requiredHandlePixelsMeasured',
        'allFramesStockTrails', 'allFramesCustomTrails', 'customTrailMeasurements'
    )
    $profile = $Material.expectedBladeProfile
    if ($null -ne $profile) {
        $gates += 'bladeProfile'
    }
    if ($Material.expectEtchedSaberStatic) {
        $gates += @('allFramesNamedMeshPresence', 'allFramesNamedMeshGeometry', 'allFramesNamedMeshPlacement',
            'allFramesNamedMeshMaterial')
    }
    if ($Material.expectEtchedSaberMotion) {
        $gates += @('allFramesMotionRibPixels', 'motionRibVariesWithSpeed', 'motionRibDiffersBetweenHands')
    }
    if ($Material.expectEtchedSaberFull) {
        $gates += @('motionBodyVariesWithSpeed', 'motionBodyDiffersBetweenHands',
            'allFramesEtchedSurfaceUniforms', 'allFramesGripStripeContrast')
    }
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
    if ($Material.expectEtchedSaberStatic -and
        ($observed.expectEtchedSaberStatic -isnot [bool] -or -not $observed.expectEtchedSaberStatic)) {
        throw 'The result does not identify the requested static Etched Saber case.'
    }
    if ($Material.expectEtchedSaberMotion -and
        ($observed.expectEtchedSaberMotion -isnot [bool] -or -not $observed.expectEtchedSaberMotion)) {
        throw 'The result does not identify the requested motion Etched Saber case.'
    }
    if ($Material.expectEtchedSaberFull -and
        ($observed.expectEtchedSaberFull -isnot [bool] -or -not $observed.expectEtchedSaberFull)) {
        throw 'The result does not identify the requested full Etched Saber case.'
    }
    if ($observed.expectedColor -cne $Material.expectedColor -or
        -not (Test-FiniteNumber $observed.expectedEmission) -or
        [math]::Abs($observed.expectedEmission - $Material.expectedEmission) -gt 0.000001 -or
        $observed.requireBladePixels -isnot [bool] -or $observed.requireBladePixels -ne $Material.requireBladePixels -or
        @('Linear', 'Gamma') -cnotcontains $observed.activeColorSpace) {
        throw 'The result does not identify the requested blade material expectations and active color space.'
    }
    if (($null -ne $observed.expectedBladeProfile) -ne ($null -ne $profile)) {
        throw 'The result does not identify the requested blade profile expectation.'
    }
    if ($null -ne $profile) {
        $reportedProfile = $observed.expectedBladeProfile
        Assert-ObservationVector $reportedProfile.baseMinMm 2 'expectedBladeProfile.baseMinMm'
        for ($axis = 0; $axis -lt 2; $axis++) {
            $minimum = $profile.baseMinMm[$axis]
            if ([math]::Abs($reportedProfile.baseMinMm[$axis] - $minimum) -gt [math]::Max([math]::Abs($minimum) * 0.000001, 0.000001)) {
                throw 'The game-side blade base minimum differs from the requested profile.'
            }
        }
        if (-not (Test-FiniteNumber $reportedProfile.endScale) -or
            [math]::Abs($reportedProfile.endScale - $profile.endScale) -gt $profile.endScale * 0.000001) {
            throw 'The game-side blade end scale differs from the requested profile.'
        }
    }
    $expectedHandle = $Material.expectedHandle
    if (($null -ne $observed.expectedHandle) -ne ($null -ne $expectedHandle)) {
        throw 'The result does not identify the requested handle expectation.'
    }
    if ($null -ne $expectedHandle) {
        $handle = $observed.expectedHandle
        if ($handle.expectedColor -cne $expectedHandle.expectedColor -or -not (Test-FiniteNumber $handle.expectedEmission) -or
            [math]::Abs($handle.expectedEmission - $expectedHandle.expectedEmission) -gt 0.000001 -or
            $handle.requirePixels -isnot [bool] -or $handle.requirePixels -ne $expectedHandle.requirePixels) {
            throw 'The result does not identify the requested handle material and pixel expectations.'
        }
        Assert-ReportedBounds $handle.expectedBoundsMm $expectedHandle.expectedBoundsMm 'handle'
    }
    if (-not (Test-Integer $observed.bladeRendererCount) -or $observed.bladeRendererCount -lt 0 -or
        -not (Test-Integer $observed.handleRendererCount) -or $observed.handleRendererCount -lt 0 -or
        -not (Test-Integer $observed.replacementRendererCount) -or $observed.replacementRendererCount -lt 0) {
        throw 'The result does not identify the observed replacement renderer counts.'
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
    if ($observed.appliedInputSha256 -ne $expectedHash) {
        throw 'The successful result does not identify the input applied to the displayed mesh.'
    }
    $expectedRendererCount = Get-ExpectedReplacementRendererCount $Material
    if ($observed.bladeRendererCount -ne 2 -or $observed.handleRendererCount -ne 2 * [int] ($null -ne $expectedHandle) -or
        $observed.replacementRendererCount -ne 2 * $expectedRendererCount) {
        throw 'The successful result contradicts the requested replacement renderer counts.'
    }
    Assert-ReportedBounds $observed.expectedBoundsMm $Bounds 'blade'
    Assert-BladeObservation $observed.left 'left' $Bounds $profile
    Assert-BladeObservation $observed.right 'right' $Bounds $profile
    foreach ($saber in @($observed.left, $observed.right)) {
        if (-not (Test-Integer $saber.replacementRendererCount) -or $saber.replacementRendererCount -ne $expectedRendererCount) {
            throw "The successful reference frame does not contain the expected $expectedRendererCount replacement renderers per saber."
        }
    }
    if ($observed.left.meshInstanceId -ne $observed.right.meshInstanceId) {
        throw 'The successful result reports different mesh IDs for the two sabers.'
    }
    Assert-MotionFrames $Result.frames $observed $Bounds $Material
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

function Complete-Case($Run, [int] $TimeoutSeconds, $InputSnapshot, [double[]] $Bounds, [ref] $Phase, $Material) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $Phase.Value = 'result'
    $result = Wait-Signal $Run 'result' $Run.caseId $timer $TimeoutSeconds
    $Phase.Value = 'done'
    $done = Wait-Signal $Run 'done' $Run.caseId $timer $TimeoutSeconds
    $failed = @(Assert-CaseResult $result $done $InputSnapshot $Bounds $Run.gameProcess.Id $Material)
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

function Assert-ExpectedBounds([double[]] $Bounds, [string] $Name = 'ExpectedBoundsMm') {
    if ($Bounds.Count -ne 3) {
        throw "$Name must contain X, Y, and Z in millimeters."
    }
    foreach ($dimension in $Bounds) {
        if ($dimension -le 0 -or [double]::IsNaN($dimension) -or [double]::IsInfinity($dimension)) {
            throw "$Name dimensions must be finite and positive."
        }
    }
}

function Assert-ReportedBounds($Observed, [double[]] $Bounds, [string] $Name) {
    Assert-ObservationVector $Observed 3 "$Name.expectedBoundsMm"
    for ($axis = 0; $axis -lt 3; $axis++) {
        if ([math]::Abs($Observed[$axis] - $Bounds[$axis]) -gt [math]::Max($Bounds[$axis] * 0.000001, 0.000001)) {
            throw "The game-side $Name bounds expectation differs from the requested dimensions."
        }
    }
}

function New-BladeProfileExpectation([double[]] $BaseMinMm, [Nullable[double]] $EndScale) {
    if ($null -eq $BaseMinMm -and $null -eq $EndScale) {
        return
    }
    if ($null -eq $BaseMinMm -or $BaseMinMm.Count -ne 2 -or
        -not (Test-FiniteNumber $BaseMinMm[0]) -or -not (Test-FiniteNumber $BaseMinMm[1])) {
        throw 'ExpectedBladeBaseMinMm must contain finite X and Y coordinates in millimeters.'
    }
    if ($null -eq $EndScale -or -not ($EndScale -gt 0 -and $EndScale -le 1)) {
        throw 'ExpectedBladeEndScale must be greater than 0 and at most 1 when verifying a blade profile.'
    }
    return @{
        baseMinMm = $BaseMinMm
        endScale = $EndScale
    }
}

function New-BladeMaterialExpectation([string] $Color, [double] $Emission, [bool] $RequirePixels) {
    if ($Color -cne 'context.playerColor') {
        if ($Color -cnotmatch '\A#[0-9A-Fa-f]{6}\z') {
            throw 'ExpectedColor must be context.playerColor or #RRGGBB.'
        }
        $Color = $Color.ToUpperInvariant()
    }
    if (-not ($Emission -ge 0 -and $Emission -le 8)) {
        throw 'ExpectedEmission must be a number from 0 through 8.'
    }
    return @{
        expectedColor = $Color
        expectedEmission = $Emission
        requireBladePixels = $RequirePixels
    }
}

function New-HandleExpectation([double[]] $Bounds, [string] $Color, [double] $Emission, [bool] $RequirePixels) {
    if ($null -eq $Bounds) {
        if ($Color -cne 'context.playerColor' -or $Emission -ne 1 -or $RequirePixels) {
            throw 'Specify -ExpectedHandleBoundsMm when expecting handle material or pixel measurements.'
        }
        return
    }
    Assert-ExpectedBounds $Bounds 'ExpectedHandleBoundsMm'
    $material = New-BladeMaterialExpectation $Color $Emission $RequirePixels
    return @{
        expectedBoundsMm = $Bounds
        expectedColor = $material.expectedColor
        expectedEmission = $material.expectedEmission
        requirePixels = $material.requireBladePixels
    }
}

function New-EtchedSaberStaticExpectation([switch] $Motion, [switch] $Full) {
    $emission = if ($Full) { 1 } else { 1.15 }
    $color = if ($Full) { '#2863AD' } else { '#A4ADB9' }
    $material = New-BladeMaterialExpectation $color $emission $true
    $material.expectedBladeProfile = New-BladeProfileExpectation @(-20, -5) 0.15
    $material.expectedHandle = New-HandleExpectation @(40, 40, 150) '#465369' 1 $true
    $material.expectEtchedSaberStatic = $true
    if ($Motion -or $Full) { $material.expectEtchedSaberMotion = $true }
    if ($Full) { $material.expectEtchedSaberFull = $true }
    return $material
}

function Get-ExpectedReplacementRendererCount($Material) {
    if ($Material.expectEtchedSaberStatic) { return 4 }
    return 1 + [int] ($null -ne $Material.expectedHandle)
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
