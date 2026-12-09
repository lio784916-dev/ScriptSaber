[CmdletBinding()]
param([switch]$BatchOnly)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$exe = Join-Path $repo 'target/desktop/ScriptSaber.exe'
$runId = [guid]::NewGuid().ToString('N')
$output = "target/desktop/runs/$runId"
$fixture = "$output/library"
$sample = 'sample.scriptsaber'
$original = 'examples/compact-prism-core.scriptsaber'

function Invoke-Desktop {
    param([string]$Arguments, [string]$Name, [string]$Commands)
    $path = "$output/$Name.json"
    $process = Start-Process -FilePath $exe -ArgumentList "$Arguments --json $path $Commands" `
        -WindowStyle Hidden -Wait -PassThru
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
    $unit = (($Width - 36) * 0.52 - 40) / 4.38
    @(
        ($left + $unit / 2),
        ($left + 4 + $unit * 1.69),
        ($left + 8 + $unit * 2.88),
        ($left + 12 + $unit * 3.88)
    )
}

function Capture-Layout {
    param([string]$HostOptions, [int]$Width, [int]$Height, [string]$Language, [string]$Mode)
    $label = "$Mode-${Width}x${Height}-$Language"
    $centers = Tab-Centers $Width
    $tabs = 'sabers', 'adjustments', 'events', 'source'
    $sequence = for ($index = 0; $index -lt $tabs.Count; $index++) {
        Click $centers[$index] 36 $Width $Height
        "capture $output/$label-$($tabs[$index]).png"
    }
    $sequence += @(
        (Click $centers[2] 36 $Width $Height),
        (Click 64 30 $Width $Height),
        "capture $output/$label-file.png",
        (Click 240 28 $Width $Height),
        (Click $centers[3] 36 $Width $Height),
        'studio share',
        "capture $output/$label-share.png",
        'studio edit'
    )
    $captures = @(Invoke-Desktop $HostOptions $label ($sequence -join ' --then ') | Where-Object command -eq 'capture')
    $expectedTabs = $tabs + @('events', 'source')
    if ($captures.Count -ne $expectedTabs.Count) { throw "Expected six captures for $label" }
    for ($index = 0; $index -lt $captures.Count; $index++) {
        $status = $captures[$index].status
        $png = [IO.File]::ReadAllBytes($captures[$index].path)
        $pngWidth = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($png, 16))
        $pngHeight = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($png, 20))
        if ($status.viewer.page -ne $expectedTabs[$index] -or $status.viewer.settings.language -ne $Language -or
            $status.previewClip[2] -ge ($Width / 2) -or $status.previewClip[2] -le $status.previewClip[0] -or
            $status.previewMeshes.Count -lt 2 -or $pngWidth -ne $Width -or $pngHeight -ne $Height) {
            throw "Unexpected layout in $($captures[$index].path)"
        }
    }
    if ($captures[4].status.previewClip[1] -le $captures[2].status.previewClip[1]) {
        throw "The File menu did not make space above the preview in $label"
    }
    if ($captures[5].status.viewer.sourceSubPage -ne 'share') {
        throw "Share did not open in $label"
    }
    foreach ($index in @(3, 5)) {
        $clip = $captures[$index].status.previewClip
        if (($clip[2] - $clip[0]) -lt 400 -or ($clip[3] - $clip[1]) -lt 300) {
            throw "The Source preview is smaller than 400x300 in $($captures[$index].path)"
        }
    }
    Write-Output "$label`: 6 PNG"
}

Push-Location $repo
try {
    New-Item -ItemType Directory -Path $fixture -Force | Out-Null
    $source = (Get-Content -LiteralPath $original -Raw -Encoding UTF8).Replace(
        'blade {', "blade {`r`n    event hit = when events.bombCut.count > 0")
    Set-Content -LiteralPath "$fixture/$sample" -Value $source -Encoding Ascii -NoNewline
    $sourceHash = (Get-FileHash -LiteralPath "$fixture/$sample").Hash
    $batch = "batch --folder $fixture"
    $initial = [ordered]@{ version = 1; enabled = $false; language = 'en'; selected = $sample; events = @($true) * 5; swing_bpm = 15 }
    $initial | ConvertTo-Json -Compress | Set-Content -LiteralPath "$fixture/runtime-state.json" -Encoding Ascii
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
    if (!$restored[0].status.viewer.adjusted -or $restored[0].sources.Count -ne 6 -or
        $restored[-1].status.viewer.adjusted -or $restored[-1].status.viewer.contentId -ne $parent -or
        (Test-Path -LiteralPath $derived) -or $restored[-1].saved.events -contains $false) {
        throw 'Adjusted reload or Reset failed'
    }
    $commands = 'studio open examples/etched-saber.scriptsaber --then studio diagnostics --then studio steps ' +
        '--then studio step 1 --then studio step 2 --then studio step 17 --then studio step last ' +
        "--then capture $output/source-preview.png --then studio share --then studio edit"
    $source = @(Invoke-Desktop $batch 'source' $commands)
    if ($source[0].status.viewer.page -ne 'source' -or $source[0].result.diagnostics -ne 0 -or
        $source[3].status.viewer.source.displayMode -ne 'texture' -or $source[3].status.previewVisible -or
        $source[4].status.viewer.source.displayMode -ne 'material' -or !$source[4].status.previewVisible -or
        $source[5].status.viewer.source.displayMode -ne 'section' -or $source[5].status.previewVisible -or
        $source[6].status.viewer.source.displayMode -ne 'preview' -or !$source[6].status.previewVisible -or
        $source[8].status.viewer.sourceSubPage -ne 'share' -or
        $source[9].status.viewer.sourceSubPage -ne 'edit') { throw 'Source commands failed' }
    $colors = Invoke-Desktop $batch 'preview-colors' 'preview-colors 010203 040506'
    if ($colors.status.previewMeshes[0].color -ne 4278387201 -or
        $colors.status.previewMeshes[1].color -ne 4278584580) { throw 'Preview player colors failed' }

    $play = Click 169 564 960 600
    $faster = Click 268 564 960 600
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
