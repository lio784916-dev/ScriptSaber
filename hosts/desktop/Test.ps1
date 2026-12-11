[CmdletBinding()]
param([switch]$BatchOnly, [string]$Executable)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$exe = if ($Executable) { (Resolve-Path -LiteralPath $Executable).Path } else { Join-Path $repo 'target/desktop/ScriptSaber.exe' }
$runId = [guid]::NewGuid().ToString('N')
$output = "target/desktop/runs/$runId"
$fixture = "$output/library"
$sample = 'sample.scriptsaber'
$original = 'crates/core/tests/fixtures/compact-prism-core.scriptsaber'
$studioFixture = 'crates/core/tests/fixtures/etched-saber.scriptsaber'

function Invoke-Desktop {
    param([string]$Arguments, [string]$Name, [string]$Commands, [string]$InputPath)
    $path = "$output/$Name.json"
    $redirect = @{}
    if ($InputPath) {
        $redirect.RedirectStandardInput = $InputPath
        $redirect.RedirectStandardOutput = "$output/$Name.stdout.txt"
    }
    $process = Start-Process -FilePath $exe -ArgumentList "$Arguments --json $path $Commands" `
        -WindowStyle Hidden -Wait -PassThru @redirect
    $reply = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($process.ExitCode -ne 0 -or !$reply.ok) { throw "$Name failed. $($reply.error)" }
    $reply.results
}

function Click {
    param([double]$X, [double]$Y, [int]$Width, [int]$Height)
    $culture = [Globalization.CultureInfo]::InvariantCulture
    'click ' + ($X / $Width).ToString('R', $culture) + ' ' + ($Y / $Height).ToString('R', $culture)
}

function Tab-Centers {
    param([int]$Width)
    $left = 38 + ($Width - 36) * 0.48
    # Workspace, panel and strip insets leave four 4 px gaps between the five tabs.
    $unit = (($Width - 36) * 0.52 - 44) / 5.03
    @(
        ($left + $unit / 2),
        ($left + 4 + $unit * 1.69),
        ($left + 8 + $unit * 2.88),
        ($left + 12 + $unit * 3.88),
        ($left + 16 + $unit * 4.705)
    )
}

function Read-PngSize {
    param([string]$Path)
    $png = [IO.File]::ReadAllBytes($Path)
    if ($png.Length -lt 24 -or [BitConverter]::ToString($png, 0, 8) -ne '89-50-4E-47-0D-0A-1A-0A') {
        throw "Expected a PNG at $Path"
    }
    [pscustomobject]@{
        Width = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($png, 16))
        Height = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($png, 20))
    }
}

function Capture-Layout {
    param([string]$HostOptions, [int]$Width, [int]$Height, [string]$Language, [string]$Mode)
    $label = "$Mode-${Width}x${Height}-$Language"
    $centers = Tab-Centers $Width
    $tabs = 'sabers', 'adjustments', 'events', 'source', 'ai'
    $sequence = for ($index = 0; $index -lt $tabs.Count; $index++) {
        Click $centers[$index] 36 $Width $Height
        "capture $output/$label-$($tabs[$index]).png"
    }
    $sequence += @(
        (Click $centers[2] 36 $Width $Height),
        (Click 64 30 $Width $Height),
        "capture $output/$label-file.png",
        (Click 240 28 $Width $Height)
    )
    $captures = @(Invoke-Desktop $HostOptions $label ($sequence -join ' --then ') | Where-Object command -eq 'capture')
    $expectedTabs = $tabs + 'events'
    if ($captures.Count -ne $expectedTabs.Count) { throw "Expected six captures for $label" }
    for ($index = 0; $index -lt $captures.Count; $index++) {
        $status = $captures[$index].status
        $png = Read-PngSize $captures[$index].path
        if ($status.viewer.page -ne $expectedTabs[$index] -or $status.viewer.settings.language -ne $Language -or
            $status.previewClip[2] -ge ($Width / 2) -or $status.previewClip[2] -le $status.previewClip[0] -or
            $status.previewMeshes.Count -lt 2 -or $png.Width -ne $Width -or $png.Height -ne $Height) {
            throw "Unexpected layout in $($captures[$index].path)"
        }
    }
    if ($captures[5].status.previewClip[1] -le $captures[2].status.previewClip[1]) {
        throw "The File menu did not make space above the preview in $label"
    }
    foreach ($index in @(3, 4)) {
        $clip = $captures[$index].status.previewClip
        if (($clip[2] - $clip[0]) -lt 400 -or ($clip[3] - $clip[1]) -lt 300) {
            throw "The preview is smaller than 400x300 in $($captures[$index].path)"
        }
    }
    Write-Output "$label`: 6 PNG"
}

function Test-AiGuide {
    param([string]$Pipe)
    $arguments = 'ai-guide'
    $live = 'live ai'
    if ($Pipe) {
        $arguments += " --pipe $Pipe"
        $live = "live --pipe $Pipe ai"
    }
    $path = "$output/guide-$Pipe.txt"
    $process = Start-Process -FilePath $exe -ArgumentList $arguments -RedirectStandardOutput $path -WindowStyle Hidden -Wait -PassThru
    $guide = Get-Content -LiteralPath $path -Raw -Encoding UTF8
    if ($process.ExitCode -ne 0 -or !$guide.Contains('ScriptSaber v1 DSL reference') -or
        !$guide.Contains([string][char]0x2014) -or !$guide.Contains('"' + $exe + '" ' + $live + ' get')) {
        throw "AI guide failed for pipe '$Pipe'"
    }
}

function Test-AiCommands {
    param([string]$HostOptions, [string]$Label)
    $captureOptions = 'view iso focus grip.handle zoom 1.5 mode 3d step last swing 60 0.25 highlight'
    $destination = "--out $output/$Label-preview.png"
    $captureArgs = if ($Label -eq 'batch-ai') { "$destination $captureOptions" } else { "$captureOptions $destination" }
    $commands = @(
        'ai get',
        "ai write --file $studioFixture",
        'ai complete 1 1',
        'ai step grain',
        'ai rotate 25',
        'ai swing play 60 advance 0.25',
        'ai event note-cut left',
        'ai combo 12',
        "ai capture $captureArgs",
        'ai write --stdin',
        'ai get --fields source,diagnostics',
        'ai diagnostics',
        'ai get fields steps',
        'ai bounds blade.body',
        "ai capture --out $output/$Label-default.png",
        "ai new $Label",
        "ai save `"$Label Saved`"",
        'ai diagnostics',
        "select $sample"
    ) -join ' --then '
    # Keep standard input separate from the library so redirection cannot lock a catalog file.
    $inputPath = Join-Path $repo $original
    $reply = @(Invoke-Desktop $HostOptions $Label $commands $inputPath)
    $capture = $reply[8].result
    if ($reply.Count -ne 19 -or !$reply[0].result.source -or $reply[0].result.file -ne $sample -or
        'steps' -in $reply[0].result.PSObject.Properties.Name -or $reply[0].result.stepCount -le 0 -or
        $reply[1].result.diagnostics.Count -ne 0 -or $reply[1].status.viewer.source.source -notmatch 'bodyRest' -or
        $null -eq $reply[2].result.candidates -or $reply[3].result.displayMode -ne 'texture' -or
        $reply[4].result.angleDeg -ne 25 -or $reply[5].result.swing.bpm -ne 60 -or
        $reply[5].result.previewTime -ne 0.25 -or $reply[6].result.event -ne 'noteCut' -or
        $reply[6].result.hand -ne 'left' -or $reply[7].result.combo -ne 12 -or
        $capture.angleDeg -ne 35 -or $capture.pitchDeg -ne 30 -or $capture.focus -ne 'grip.handle' -or
        $capture.zoom -ne 1.5 -or !$capture.highlight -or
        $capture.stop -ne $capture.steps -or $capture.displayMode -ne 'preview' -or
        $reply[8].status.viewer.page -ne 'ai' -or ![IO.Path]::IsPathRooted($capture.output) -or
        $reply[9].result.diagnostics.Count -ne 0 -or !$reply[9].result.overwroteUnsavedDraft -or
        $reply[10].result.source -cne [IO.File]::ReadAllText($inputPath) -or
        $reply[10].result.PSObject.Properties.Name.Count -ne 2 -or
        $reply[11].result.PSObject.Properties.Name.Count -ne 3 -or !$reply[11].result.dirty -or
        $reply[12].result.steps.Count -le 0 -or $reply[13].result.parts[0].name -ne 'blade.body' -or
        $reply[14].result.focus -ne 'all' -or $reply[14].result.pitchDeg -ne 0 -or
        $null -ne $reply[14].result.swing -or $reply[14].result.highlight -or
        $reply[14].result.stop -ne $reply[14].result.steps -or
        !$reply[15].result.created -or $reply[15].result.file -ne "$Label.scriptsaber" -or
        !$reply[16].result.saved -or $reply[16].result.file -ne "$Label Saved.scriptsaber" -or
        $reply[17].result.dirty -or !(Test-Path -LiteralPath "$fixture/$Label Saved.scriptsaber") -or
        [IO.File]::ReadAllText("$fixture/$Label Saved.scriptsaber") -notmatch 'box\(20mm, 20mm, 1m\)') {
        throw "Unexpected AI reply for $Label"
    }
    $rect = $capture.capturePreviewRect
    $status = $reply[8].status
    $dpi = $status.dpiScale
    $x = [Math]::Max(0, [Math]::Min($status.width - 1, [Math]::Floor($rect[0] * $dpi)))
    $y = [Math]::Max(0, [Math]::Min($status.height - 1, [Math]::Floor($rect[1] * $dpi)))
    $width = [Math]::Max($x + 1, [Math]::Min($status.width, [Math]::Ceiling($rect[2] * $dpi))) - $x
    $height = [Math]::Max($y + 1, [Math]::Min($status.height, [Math]::Ceiling($rect[3] * $dpi))) - $y
    $png = Read-PngSize $capture.output
    if ($rect.Count -ne 4 -or $width -ge $status.width -or $height -ge $status.height -or
        $capture.width -ne $width -or $capture.height -ne $height -or $png.Width -ne $width -or $png.Height -ne $height) {
        throw "Unexpected cropped PNG size for $Label"
    }
    Write-Output "$Label PNG: $width x $height"
}

Push-Location $repo
try {
    New-Item -ItemType Directory -Path $fixture -Force | Out-Null
    $batch = "batch --folder $fixture"
    $builtinCount = (Invoke-Desktop $batch 'builtins' 'list').sources.Count
    if ($builtinCount -lt 1) { throw 'Expected at least one built-in source' }
    $source = (Get-Content -LiteralPath $original -Raw -Encoding UTF8).Replace(
        'blade {', "blade {`r`n    event hit = when events.bombCut.count > 0")
    Set-Content -LiteralPath "$fixture/$sample" -Value $source -Encoding Ascii -NoNewline
    $sourceHash = (Get-FileHash -LiteralPath "$fixture/$sample").Hash
    $initial = [ordered]@{ version = 1; enabled = $false; language = 'en'; selected = $sample; events = @($true) * 5; swing_bpm = 15 }
    $initial | ConvertTo-Json -Compress | Set-Content -LiteralPath "$fixture/runtime-state.json" -Encoding Ascii
    Test-AiGuide
    Test-AiGuide 'custom-test'
    $centers = Tab-Centers 960
    $commands = @(
        'status',
        (Click $centers[1] 36 960 600),
        (Click 870 160 960 600),
        (Click $centers[2] 36 960 600),
        (Click 620 79 960 600),
        'state'
    ) -join ' --then '
    $changed = @(Invoke-Desktop $batch 'adjusted-save' $commands)
    $parent = $changed[0].status.viewer.contentId
    $derived = "$fixture/adjusted/$parent.scriptsaber"
    $saved = $changed[-1].saved
    if (!(Test-Path -LiteralPath $derived) -or !$changed[-1].status.viewer.adjusted -or
        $saved.enabled -ne $false -or ($saved.events -join ',') -ne 'True,True,True,False,True' -or
        $saved.selected -ne $sample -or (Get-FileHash -LiteralPath "$fixture/$sample").Hash -ne $sourceHash) {
        throw 'Adjusted write or automatic state round trip failed'
    }
    $other = "$output/separate-library"
    New-Item -ItemType Directory -Path $other | Out-Null
    Copy-Item -LiteralPath "$fixture/$sample" -Destination "$other/$sample"
    $initial | ConvertTo-Json -Compress | Set-Content -LiteralPath "$other/runtime-state.json" -Encoding Ascii
    $switched = @(Invoke-Desktop $batch 'adjusted-folder-scope' "status --then folder $other --then folder $fixture")
    if (!$switched[0].status.viewer.adjusted -or $switched[1].status.viewer.adjusted -or
        $switched[1].status.viewer.contentId -ne $parent -or !$switched[2].status.viewer.adjusted) {
        throw 'Adjusted sources leaked across folders'
    }
    $commands = @(
        'list',
        'status',
        (Click 64 30 960 600),
        (Click 117 158 960 600),
        'state'
    ) -join ' --then '
    $restored = @(Invoke-Desktop $batch 'adjusted-reset' $commands)
    if (!$restored[0].status.viewer.adjusted -or $restored[0].sources.Count -ne ($builtinCount + 1) -or
        $restored[-1].status.viewer.adjusted -or $restored[-1].status.viewer.contentId -ne $parent -or
        (Test-Path -LiteralPath $derived) -or $restored[-1].saved.events -contains $false) {
        throw 'Adjusted reload or Reset failed'
    }
    $commands = "studio open $studioFixture --then studio diagnostics --then studio steps " +
        '--then studio step 1 --then studio step 2 --then studio step 17 --then studio step last ' +
        "--then capture $output/source-preview.png"
    $source = @(Invoke-Desktop $batch 'source' $commands)
    if ($source[0].status.viewer.page -ne 'source' -or $source[0].result.diagnostics -ne 0 -or
        $source[3].status.viewer.source.displayMode -ne 'texture' -or $source[3].status.previewVisible -or
        $source[4].status.viewer.source.displayMode -ne 'material' -or !$source[4].status.previewVisible -or
        $source[5].status.viewer.source.displayMode -ne 'section' -or $source[5].status.previewVisible -or
        $source[6].status.viewer.source.displayMode -ne 'preview' -or !$source[6].status.previewVisible) {
        throw 'Source commands failed'
    }
    Test-AiCommands "$batch --size 1280 720 --dpi 1.25" 'batch-ai'
    $colors = Invoke-Desktop $batch 'preview-colors' 'preview-colors 010203 040506'
    if ($colors.status.previewMeshes[0].color -ne 4278387201 -or
        $colors.status.previewMeshes[1].color -ne 4278584580) { throw 'Preview player colors failed' }

    # Preview swing row: [Slower 0.85, Play 0.95, Faster 0.85, Tempo 0.85, Hand 0.85, Reset view 1.5] with 4 px gaps.
    $swingUnit = ((960 - 36) * 0.48 - 20 - 20) / 5.85
    $play = Click (22 + 0.85 * $swingUnit + 4 + 0.475 * $swingUnit) 564 960 600
    $faster = Click (22 + 1.8 * $swingUnit + 8 + 0.425 * $swingUnit) 564 960 600
    $swing = @(Invoke-Desktop $batch 'swing-save' "$play --then $faster --then $play --then state")
    $reopened = @(Invoke-Desktop $batch 'swing-restore' "status --then $play --then status")
    if ($null -ne $swing[-1].status.viewer.swingPlayback -or $swing[-1].saved.swing_bpm -ne 30 -or
        $null -ne $reopened[0].status.viewer.swingPlayback -or
        $reopened[-1].status.viewer.swingPlayback.bpm -ne 30) {
        throw 'Swing tempo did not survive restart'
    }

    foreach ($language in @('en', 'ja')) {
        $initial.language = $language
        $initial | ConvertTo-Json -Compress | Set-Content -LiteralPath "$fixture/runtime-state.json" -Encoding Ascii
        foreach ($size in @('960 600', '1280 720')) {
            $width, $height = $size -split ' '
            Capture-Layout "$batch --size $size" $width $height $language 'batch'
            if ($BatchOnly) { continue }
            $pipe = "test-$runId-$width-$language"
            $window = Start-Process -FilePath $exe -ArgumentList "gui --hidden --pipe $pipe --folder $fixture --size $size" `
                -WindowStyle Hidden -PassThru
            try {
                Capture-Layout "live --pipe $pipe" $width $height $language 'live'
                if ($width -eq 960 -and $language -eq 'en') {
                    Test-AiCommands "live --pipe $pipe" 'live-ai'
                }
            } finally {
                if (!$window.HasExited) {
                    $quit = Start-Process -FilePath $exe -ArgumentList "live --pipe $pipe quit" `
                        -WindowStyle Hidden -Wait -PassThru
                    if ($quit.ExitCode -ne 0 -and !$window.HasExited) {
                        $window.Kill()
                        $window.WaitForExit()
                    }
                }
            }
        }
    }
    Write-Output (Join-Path $repo $output)
} finally {
    Pop-Location
}
