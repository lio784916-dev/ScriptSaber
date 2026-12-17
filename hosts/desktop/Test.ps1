[CmdletBinding()]
param([switch]$BatchOnly, [string]$Executable)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$exe = if ($Executable) { (Resolve-Path -LiteralPath $Executable).Path } else { Join-Path $repo 'target/desktop/ScriptSaber.exe' }
$runId = [guid]::NewGuid().ToString('N')
$output = "target/desktop/runs/$runId"
$fixture = "$output/library"
$sample = 'sample.scriptsaber'
$original = 'crates/lang/tests/fixtures/compact-prism.scriptsaber'
$studioFixture = 'crates/lang/tests/fixtures/etched-saber.scriptsaber'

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
    if ($process.ExitCode -ne 0 -or !$reply.ok) {
        $index = @($reply.results).Count
        $operation = ($Commands -split ' --then ')[$index]
        throw "$Name failed at results[$index] ($operation) in $path. $($reply.error)"
    }
    $reply.results
}

function Click {
    param([double]$X, [double]$Y, [int]$Width, [int]$Height)
    $culture = [Globalization.CultureInfo]::InvariantCulture
    'click ' + ($X / $Width).ToString('R', $culture) + ' ' + ($Y / $Height).ToString('R', $culture)
}

function Invoke-DesktopJsonSaveFailure {
    param([string]$HostOptions, [string]$Name, [string]$Commands)
    $path = "$output/missing-json-folder/$Name.json"
    $stdout = "$output/$Name.stdout.txt"
    $process = Start-Process -FilePath $exe -ArgumentList "$HostOptions --json $path $Commands" `
        -RedirectStandardOutput $stdout -WindowStyle Hidden -Wait -PassThru
    $reply = Get-Content -LiteralPath $stdout -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($process.ExitCode -ne 1 -or !$reply.jsonError -or (Test-Path -LiteralPath $path)) {
        throw "Expected JSON save failure with exit code 1 in $stdout"
    }
    $reply
}

function Test-JsonSaveFailures {
    param([string]$HostOptions, [string]$Label)
    $savedName = "$Label-json-save"
    $commands = "studio open $original --then ai save $savedName"
    $success = Invoke-DesktopJsonSaveFailure $HostOptions "$Label-json-success" $commands
    if ($success.ok -ne $true -or $success.results.Count -ne 2 -or !$success.results[1].result.saved -or
        !(Test-Path -LiteralPath "$fixture/$savedName.scriptsaber" -PathType Leaf)) {
        throw "$Label lost the successful command results or the saved file after JSON save failure"
    }
    $failure = Invoke-DesktopJsonSaveFailure $HostOptions "$Label-json-failure" `
        'status --then key unknown --then ai save JsonNotReached'
    if ($failure.ok -ne $false -or $failure.results.Count -ne 1 -or $failure.results[0].command -ne 'status' -or
        $failure.error -notlike '*Unknown key*' -or (Test-Path -LiteralPath "$fixture/JsonNotReached.scriptsaber")) {
        throw "$Label lost the partial command results or the command error after JSON save failure"
    }
}

$targets = Get-Content -Raw -LiteralPath "$repo/tools/TestHarness/fixtures/workspace-targets.json" | ConvertFrom-Json

function Tab-Centers {
    param([int]$Width)
    $left = 38 + ($Width - 36) * 0.48
    foreach ($name in 'sabers', 'adjustments', 'events', 'source', 'ai') {
        $left + ($Width - 26 - $left) * $targets.tabs.$name
    }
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

function Test-DesktopHelp {
    $path = "$output/help.txt"
    $process = Start-Process -FilePath $exe -ArgumentList '--help' -RedirectStandardOutput $path -WindowStyle Hidden -Wait -PassThru
    $help = Get-Content -LiteralPath $path -Raw -Encoding UTF8
    $keys = (($help -split 'Keys: ')[-1].Trim() -split ', ')
    if ($process.ExitCode -ne 0 -or !$help.Contains('[hand both|left|right]') -or
        ($keys | Sort-Object -Unique).Count -ne 25 -or 'f2' -notin $keys -or 'select-end' -notin $keys) {
        throw "Incomplete capture or keyboard help in $path"
    }
}

function Test-LiveTextFile {
    param([string]$Pipe)
    $client = Join-Path $repo "$output/client"
    New-Item -ItemType Directory -Path $client | Out-Null
    $text = '// text from the client'
    Set-Content -LiteralPath "$client/client.txt" -Value $text -NoNewline -Encoding Ascii
    Copy-Item -LiteralPath $original -Destination "$client/open.scriptsaber"
    $commands = 'studio open open.scriptsaber --then key select-all --then text-file client.txt'
    $process = Start-Process -FilePath $exe -WorkingDirectory $client -WindowStyle Hidden -Wait -PassThru `
        -ArgumentList "live --pipe $Pipe --json reply.json $commands"
    $reply = Get-Content -LiteralPath "$client/reply.json" -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($process.ExitCode -ne 0 -or !$reply.ok -or $reply.results[-1].status.viewer.source.source -cne $text) {
        throw "live text-file did not use the client folder. $($reply.error)"
    }
}

function Test-LiveResults {
    param([string]$Pipe)
    # Each status carries the source. The complete reply must span several pipe messages.
    $source = [IO.File]::ReadAllText((Join-Path $repo $original)) + "`n//"
    $source = $source.PadRight(65536, 'x')
    $file = "$output/long.scriptsaber"
    Set-Content -LiteralPath $file -Value $source -Encoding Ascii -NoNewline
    $commands = (@("studio open $file") + @('status') * 64 + @('ai save LongReply')) -join ' --then '
    $results = @(Invoke-Desktop "live --pipe $Pipe" 'long-reply' $commands)
    if ($results.Count -ne 66 -or $results[0].status.viewer.source.source -cne $source -or
        $results[64].status.viewer.source.source -cne $source -or !$results[65].result.saved -or
        [IO.File]::ReadAllText((Join-Path $repo "$fixture/LongReply.scriptsaber")) -cne $source -or
        (Get-Item -LiteralPath "$output/long-reply.json").Length -le 4MB) {
        throw 'The long live reply lost results or disagreed with the saved source'
    }
    $path = "$output/long-error.json"
    $commands = (@('status') * 65 + @('key unknown', 'ai save NotReached')) -join ' --then '
    $process = Start-Process -FilePath $exe -WindowStyle Hidden -Wait -PassThru `
        -ArgumentList "live --pipe $Pipe --json $path $commands"
    $reply = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($process.ExitCode -eq 0 -or $reply.ok -or $reply.results.Count -ne 65 -or
        $reply.error -notlike '*Unknown key*' -or (Test-Path -LiteralPath "$fixture/NotReached.scriptsaber")) {
        throw "Unexpected partial live reply. $($reply.error)"
    }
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

function Test-Particles {
    param([string]$Options)
    Add-Type -AssemblyName System.Drawing
    function GreenPixels([string]$Name) {
        $image = [Drawing.Bitmap]::new("$repo/$output/$Name.png")
        try {
            $count = 0
            for ($y = 0; $y -lt $image.Height; $y += 3) {
                for ($x = 0; $x -lt $image.Width; $x += 3) {
                    $p = $image.GetPixel($x, $y)
                    if ($p.G -gt 180 -and $p.R -lt 110 -and $p.B -lt 110) { $count++ }
                }
            }
            return $count
        } finally { $image.Dispose() }
    }
    $source = 'blade {let body=box(2mm,2mm,1m)} grip {} trail {} particles {let dust=point(y=80mm,z=300mm,rate=RATE,size=140mm,color=#00FF00,lifetime=2s,shape=circle,blend=alpha).burst(on=events.noteCut,count=1)}'
    foreach ($rate in 0, 60) {
        $path = "$output/dust-$rate.scriptsaber"
        [IO.File]::WriteAllText("$repo/$path", $source.Replace('RATE', "$rate"))
        $commands = @("ai write --file $path", 'ai swing play 60 advance 0.25',
            "capture $output/swing-$rate.png", "ai capture hand both --out $output/dust-$rate.png")
        if (!$rate) {
            $commands += 'ai event note-cut left', "ai capture hand both --out $output/burst.png"
        }
        $null = Invoke-Desktop $Options "dust-$rate" ($commands -join ' --then ')
    }
    foreach ($name in 'burst', 'dust-60', 'swing-60') {
        $baseline = if ($name -eq 'swing-60') { 'swing-0' } else { 'dust-0' }
        $delta = (GreenPixels $name) - (GreenPixels $baseline)
        if ($delta -lt 10) { throw "Particle capture $name gained only $delta green samples" }
    }

    # Seed the constant buffer with a different camera before entering the mesh-free preview.
    $commands = @("ai write --file $output/dust-0.scriptsaber", "ai capture zoom 16 --out $output/dust-zoom.png",
        (Click 448 684 1280 720), "ai capture mode 3d step 0 --out $output/dust-checker-0.png",
        'ai event note-cut left', "ai capture mode 3d step 0 --out $output/dust-checker-burst.png")
    $captures = @(Invoke-Desktop $Options 'dust-checker' ($commands -join ' --then '))
    foreach ($index in 3, 5) {
        $status = $captures[$index].status
        if (!$status.previewVisible -or $status.previewGridLines -ne 0 -or $status.previewMeshes.Count -ne 0) {
            throw 'Particle-only capture requires a visible preview without grid lines or meshes'
        }
    }
    $delta = (GreenPixels 'dust-checker-burst') - (GreenPixels 'dust-checker-0')
    if ($delta -lt 10) { throw "Particle-only checker capture gained only $delta green samples" }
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
    $operations = $commands -split ' --then '
    if ($reply.Count -ne $operations.Count) {
        throw "$Label returned $($reply.Count) results for $($operations.Count) commands in $output/$Label.json"
    }
    function Assert-AiResult([int]$Index, [bool]$MatchesExpected) {
        if (!$MatchesExpected) {
            throw "$Label mismatch at results[$Index] ($($operations[$Index])) in $output/$Label.json"
        }
    }
    Assert-AiResult 0 ($reply[0].result.source -and $reply[0].result.file -eq $sample -and
        'steps' -notin $reply[0].result.PSObject.Properties.Name -and $reply[0].result.stepCount -gt 0)
    Assert-AiResult 1 ($reply[1].result.diagnostics.Count -eq 0 -and $reply[1].status.viewer.source.source -match 'bodyRest')
    Assert-AiResult 2 ($null -ne $reply[2].result.candidates)
    Assert-AiResult 3 ($reply[3].result.displayMode -eq 'texture')
    Assert-AiResult 4 ($reply[4].result.angleDeg -eq 25)
    Assert-AiResult 5 ($reply[5].result.swing.bpm -eq 60 -and $reply[5].result.previewTime -eq 0.25)
    Assert-AiResult 6 ($reply[6].result.event -eq 'noteCut' -and $reply[6].result.hand -eq 'left')
    Assert-AiResult 7 ($reply[7].result.combo -eq 12)
    Assert-AiResult 8 ($capture.angleDeg -eq 35 -and $capture.pitchDeg -eq 30 -and $capture.focus -eq 'grip.handle' -and
        $capture.zoom -eq 1.5 -and $capture.highlight -and $capture.stop -eq $capture.steps -and
        $capture.displayMode -eq 'preview' -and $reply[8].status.viewer.page -eq 'ai' -and [IO.Path]::IsPathRooted($capture.output))
    Assert-AiResult 9 ($reply[9].result.diagnostics.Count -eq 0 -and $reply[9].result.overwroteUnsavedDraft)
    Assert-AiResult 10 ($reply[10].result.source -ceq [IO.File]::ReadAllText($inputPath) -and $reply[10].result.PSObject.Properties.Name.Count -eq 2)
    Assert-AiResult 11 ($reply[11].result.PSObject.Properties.Name.Count -eq 3 -and $reply[11].result.dirty)
    Assert-AiResult 12 ($reply[12].result.steps.Count -gt 0)
    Assert-AiResult 13 ($reply[13].result.parts[0].name -eq 'blade.body')
    Assert-AiResult 14 ($reply[14].result.focus -eq 'all' -and $reply[14].result.pitchDeg -eq 0 -and
        $null -eq $reply[14].result.swing -and !$reply[14].result.highlight -and $reply[14].result.stop -eq $reply[14].result.steps)
    Assert-AiResult 15 ($reply[15].result.created -and $reply[15].result.file -eq "$Label.scriptsaber")
    Assert-AiResult 16 ($reply[16].result.saved -and $reply[16].result.file -eq "$Label Saved.scriptsaber" -and
        (Test-Path -LiteralPath "$fixture/$Label Saved.scriptsaber") -and
        [IO.File]::ReadAllText("$fixture/$Label Saved.scriptsaber") -match 'box\(20mm, 20mm, 1m\)')
    Assert-AiResult 17 (!$reply[17].result.dirty)
    Assert-AiResult 18 ($reply[18].status.viewer.settings.selected -eq $sample)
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
    $builtins = (Invoke-Desktop $batch 'builtins' 'list').sources
    $builtinCount = $builtins.Count
    $examples = @(Get-ChildItem -LiteralPath "$repo/examples" -File -Filter '*.scriptsaber' |
        ForEach-Object { "builtin/$($_.BaseName)" })
    if (!$builtinCount -or (Compare-Object $examples @($builtins.id) -CaseSensitive)) {
        throw 'Built-in source IDs differ from examples'
    }
    $source = (Get-Content -LiteralPath $original -Raw -Encoding UTF8).Replace(
        'blade {', "blade {`r`n    event hit = when events.bombCut.count > 0")
    Set-Content -LiteralPath "$fixture/$sample" -Value $source -Encoding Ascii -NoNewline
    $sourceHash = (Get-FileHash -LiteralPath "$fixture/$sample").Hash
    $initial = [ordered]@{ version = 1; enabled = $false; language = 'en'; selected = $sample; events = @($true) * 5; swing_bpm = 15 }
    $initial | ConvertTo-Json -Compress | Set-Content -LiteralPath "$fixture/runtime-state.json" -Encoding Ascii
    Test-DesktopHelp
    Test-AiGuide
    Test-AiGuide 'custom-test'
    $tab = Invoke-Desktop "$batch --size 960 600" 'source-tab' 'click 0.865 0.06'
    if ($tab.status.viewer.page -ne 'source') { throw "README example opened $($tab.status.viewer.page)" }
    $centers = Tab-Centers 960
    $reads = "$output/read-results"
    New-Item -ItemType Directory -Path $reads | Out-Null
    Copy-Item -LiteralPath $original -Destination "$reads/$sample"
    Set-Content -LiteralPath "$reads/broken.scriptsaber" -Value 'blade {' -Encoding Ascii -NoNewline
    $openSource = Click $centers[3] 36 960 600
    $read = @(Invoke-Desktop "batch --folder $reads" 'read-invalid' (
        "select broken.scriptsaber --then $openSource --then studio diagnostics --then select $sample"))
    if ($read[0].status.lastAction.result -ne 0 -or $read[1].status.viewer.source.source -cne 'blade {' -or
        'error' -notin $read[2].result.severity -or $read[3].status.viewer.settings.selected -ne $sample -or
        $read[3].status.lastAction.result -ne 0) {
        throw 'Reading an invalid work should expose its diagnostics and allow another selection'
    }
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
    $literalFile = "$output/value.scriptsaber"
    $literalSource = 'let a = 2mm blade { let body = box(a, 4mm, 5mm) } grip {} trail {}'
    Set-Content -LiteralPath $literalFile -Value $literalSource -Encoding Ascii -NoNewline
    $operations = @("studio open $literalFile", 'key home') + @('key right') * $literalSource.IndexOf('2mm') +
        @('key f2', 'text 8', "capture $output/value.png", 'key enter', 'key undo')
    $values = @(Invoke-Desktop $batch 'value' ($operations -join ' --then '))
    if (!$values[-3].status.viewer.source.editing -or $values[-3].status.viewer.source.source -ne $literalSource -or
        $values[-2].status.viewer.source.source -ne $literalSource.Replace('2mm','8mm') -or
        $values[-1].status.viewer.source.source -ne $literalSource) { throw 'Inline value preview, commit or undo failed' }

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
    Test-Particles "$batch --size 1280 720"
    Test-AiCommands "$batch --size 1280 720 --dpi 1.25" 'batch-ai'
    $clock = @(Invoke-Desktop $batch 'preview-clock' 'ai swing play 15 advance 0.25 --then frame 3 2 --then reset-song')
    foreach ($index in 0..2) {
        $status = $clock[$index].status
        if ($status.previewTime -ne 0.25 -or $status.viewer.source.previewTime -ne 0.25 -or
            $status.diagnosticTime -ne @(0, 3, 0)[$index]) { throw 'Preview clock mismatch' }
    }
    $colors = Invoke-Desktop $batch 'preview-colors' 'preview-colors 010203 040506'
    if ($colors.status.previewMeshes[0].color -ne 4278387201 -or
        $colors.status.previewMeshes[1].color -ne 4278584580) { throw 'Preview player colors failed' }

    $swingWidth = (960 - 36) * 0.48 - 20
    $play = Click (22 + $targets.swing.play * $swingWidth) 564 960 600
    $faster = Click (22 + $targets.swing.faster * $swingWidth) 564 960 600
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
                    Test-LiveTextFile $pipe
                    Test-LiveResults $pipe
                    Test-JsonSaveFailures "live --pipe $pipe" 'live'
                }
                if ($window.HasExited) { throw "$pipe exited before quit" }
                $commands = if ($width -eq 960 -and $language -eq 'en') {
                    (@('status') * 65 + @('quit')) -join ' --then '
                } else { 'quit' }
                $closed = @(Invoke-Desktop "live --pipe $pipe" "quit-$width-$language" $commands)
                if ($closed[-1].command -ne 'quit' -or !$window.WaitForExit(10000) -or $window.ExitCode -ne 0) {
                    throw "$pipe did not exit cleanly after quit"
                }
            } finally {
                if (!$window.HasExited) {
                    $window.Kill()
                    $window.WaitForExit()
                }
                $window.Dispose()
            }
        }
    }
    Test-JsonSaveFailures $batch 'batch'
    Write-Output (Join-Path $repo $output)
} finally {
    Pop-Location
}
