param([string] $Root, [int] $Number, [string] $MapJson)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
$map = ConvertFrom-Json -InputObject $MapJson
$harnessSlotLocks = @{}
$harnessVrSignal = Join-Path $Root 'vr-busy'
$stopPath = Join-Path $Root 'stop'
$ready = Join-Path $Root "$Number.ready"
$inbox = Join-Path $Root "$Number.job"
$resident = @{}

function Stop-SlotResident {
    if (-not $resident.id) { return }
    $timeout = if ([IO.Directory]::Exists($harnessVrSignal)) { 1 } else { 10 }
    $stopped = & "$PSScriptRoot/Stop.ps1" -SessionId $resident.id -ShutdownTimeoutSeconds $timeout | ConvertFrom-Json
    if (-not $stopped.ok) {
        Assert-GameStopped $resident.executable
        $resident.Clear()
        throw $stopped.message
    }
    $resident.Clear()
}

function Invoke-SlotRequest($Request, $Summary) {
    $bundle = Read-HarnessBundle $Request.bundleDir
    foreach ($key in $bundle.hashes.Keys) {
        if ($bundle.hashes[$key] -cne $Request.hashes.$key) { throw "Queued bundle changed: $key" }
    }
    $game = $map.($bundle.version)
    $options = @{}
    foreach ($property in $Request.options.PSObject.Properties) { $options[$property.Name] = $property.Value }
    if ($options.InputPath -and (Get-FileHash -LiteralPath $options.InputPath -Algorithm SHA256).Hash -cne $Request.inputSha256) {
        throw 'Queued input changed.'
    }
    if ($bundle.stage -eq 'smoke' -and -not ($options.Smoke -or $options.EventCheck)) {
        $Summary.phase = 'profile'
        throw 'The smoke harness supports standalone Smoke, Cuts or FullCombo only.'
    }
    $motion = $bundle.stage -eq 'full' -and -not ($options.MenuCheck -or $options.EventCheck -or
        $options.Smoke -or $options.SurfaceReflectionCheck)
    $identity = $bundle.hashes.Values -join ':'
    if ($resident.id -and (-not $motion -or $resident.identity -cne $identity)) {
        $Summary.phase = 'stop-resident'
        Stop-SlotResident
    }
    $launch = @{ BeatSaberDir = $game; BundleDir = $bundle.directory; ReadyTimeoutSeconds = $Request.readyTimeoutSeconds }
    if ($motion) {
        if (-not $resident.id) {
            $start = & "$PSScriptRoot/Start.ps1" @launch | ConvertFrom-Json
            if (-not $start.ok) { return $start }
            $resident.id = $start.sessionId
            $resident.identity = $identity
            $resident.executable = Join-Path $game 'Beat Saber.exe'
        }
        if (-not $options.InputPath) { $options.InputPath = Get-HarnessInputPath '' $bundle.fixtures }
        $case = & "$PSScriptRoot/RunCase.ps1" -SessionId $resident.id @options | ConvertFrom-Json
        if ($case.exitCode -eq 3 -and $case.sessionStop.ok) { $resident.Clear() }
        if ($case.runDirectory) {
            $log = Join-Path $game 'Logs/_latest.log'
            if ([IO.File]::Exists($log)) { [IO.File]::Copy($log, (Join-Path $case.runDirectory 'bsipa.log')) }
        }
        if ($case.exitCode -eq 1) { Stop-SlotResident }
        return $case
    }
    if ($options.MenuCheck -eq 'Sequence') {
        $Summary.runs = @()
        foreach ($step in 'Save', 'Restore', 'Hide', 'Reset') {
            Assert-SteamVrStopped
            $options.MenuCheck = $step
            $case = & "$PSScriptRoot/Run.ps1" @launch @options | ConvertFrom-Json
            $Summary.runs += $case
            if (-not $case.ok) { break }
        }
        return $case
    }
    & "$PSScriptRoot/Run.ps1" @launch @options | ConvertFrom-Json
}

try {
    foreach ($property in $map.PSObject.Properties) {
        $instance = Get-HarnessInstance $property.Value
        if ($harnessSlotLocks.ContainsKey($instance.lockPath)) { throw 'Each version requires its own game directory.' }
        $harnessSlotLocks[$instance.lockPath] = Open-InstanceLock $instance.lockPath
        Assert-GameStopped $instance.executable
    }
    Write-JsonFile $ready @{ slot = $Number }
    while (-not [IO.Directory]::Exists($stopPath)) {
        Assert-SteamVrStopped
        $assignment = Read-JsonFile $inbox
        if (-not $assignment) { Start-Sleep -Milliseconds 125; continue }
        [IO.File]::Delete($inbox)
        $jobId = $assignment.jobId
        $request = Read-JsonFile (Join-Path $Root "$jobId.request.json")
        $summary = [ordered]@{
            jobId = $jobId; slot = $Number; version = $request.version; stage = $request.stage
            hashes = $request.hashes; inputSha256 = $request.inputSha256
            ok = $false; phase = 'bundle'; exitCode = 1
        }
        try {
            $result = Invoke-SlotRequest $request $summary
            foreach ($property in $result.PSObject.Properties) { $summary[$property.Name] = $property.Value }
            if ($result.runDirectory) {
                $summary.artifacts = Get-HarnessArtifacts $result.runDirectory
                if ($summary.artifacts['input.scriptsaber']) {
                    $summary.inputSha256 = (Get-FileHash -LiteralPath $summary.artifacts['input.scriptsaber'] -Algorithm SHA256).Hash
                }
            }
        } catch {
            $summary.ok = $false
            $summary.exitCode = 1
            $summary.message = $_.Exception.Message
            if ((Test-VrBusyError $_) -or [IO.Directory]::Exists($harnessVrSignal)) {
                $summary.phase = 'vr-busy'
                $summary.exitCode = $vrBusyExitCode
            }
        }
        Write-JsonFile (Join-Path $Root "$jobId.result.json") $summary
        Write-JsonFile $ready @{ slot = $Number }
    }
} catch {
    if (-not (Test-VrBusyError $_)) { throw }
} finally {
    try { Stop-SlotResident } finally {
        foreach ($handle in $harnessSlotLocks.Values) { $handle.Dispose() }
    }
}
