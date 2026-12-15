[CmdletBinding(DefaultParameterSetName = 'Start')]
param(
    [Parameter(Mandatory)] [string] $QueueDir,
    [Parameter(Mandatory, ParameterSetName = 'Start')] [string] $Config,
    [Parameter(Mandatory, ParameterSetName = 'Stop')] [switch] $Stop
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
$queue = Resolve-FileSystemPath $QueueDir
Assert-LocalPath $queue
$endpoint = Join-Path $queue 'service.json'
if ($Stop) {
    $service = Read-JsonFile $endpoint
    if (-not $service) { throw 'No TestHarness service is accepting jobs.' }
    $null = [IO.Directory]::CreateDirectory((Join-Path $service.root 'stop'))
    exit 0
}

$null = [IO.Directory]::CreateDirectory($queue)
$owner = Open-InstanceLock (Join-Path $queue 'service.lock')
$root = Join-Path $queue ([Guid]::NewGuid().ToString('N'))
$harnessVrSignal = Join-Path $root 'vr-busy'
$stopPath = Join-Path $root 'stop'
$slots = @()
$exitCode = 0
try {
    [IO.File]::Delete($endpoint)
    $null = [IO.Directory]::CreateDirectory($root)
    Assert-SteamVrStopped
    $settings = Read-JsonFile (Resolve-FileSystemPath $Config)
    if (-not $settings.slots) { throw 'Configure at least one slot.' }
    foreach ($map in $settings.slots) {
        $number = $slots.Count + 1
        $versions = @($map.PSObject.Properties.Name)
        if (-not $versions.Count) { throw "Slot $number has no game directories." }
        foreach ($version in $versions) { $map.$version = Resolve-FileSystemPath $map.$version }
        $worker = Start-Job -ScriptBlock {
            param($scriptPath, $root, $number, $json)
            & $scriptPath $root $number $json
        } -ArgumentList (Join-Path $PSScriptRoot 'ServiceSlot.ps1'), $root, $number, ($map | ConvertTo-Json -Compress)
        $slots += @{
            worker = $worker; versions = $versions
            ready = Join-Path $root "$number.ready"
            inbox = Join-Path $root "$number.job"
        }
    }
    $versions = @($slots | ForEach-Object { $_.versions } | Sort-Object -Unique)
    $accepting = $false
    while (-not [IO.Directory]::Exists($stopPath)) {
        Assert-SteamVrStopped
        foreach ($slot in $slots) {
            if ($slot.worker.State -notin 'Running', 'NotStarted') {
                if ($slot.worker.ChildJobs[0].JobStateInfo.Reason) { throw $slot.worker.ChildJobs[0].JobStateInfo.Reason }
                throw 'A TestHarness slot exited unexpectedly.'
            }
        }
        if (-not $accepting -and -not @($slots | Where-Object { -not [IO.File]::Exists($_.ready) }).Count) {
            Write-JsonFile $endpoint @{ root = $root; processId = $PID; versions = $versions }
            $accepting = $true
        }
        # Reserve the least flexible free slot first, leaving multi-version slots available.
        $free = @($slots | Where-Object { [IO.File]::Exists($_.ready) } | Sort-Object { $_.versions.Count })
        if ($accepting -and $free.Count) {
            foreach ($file in (Get-ChildItem -LiteralPath $root -Filter '*.pending' | Sort-Object CreationTimeUtc)) {
                $version = (Read-JsonFile $file.FullName).version
                $slot = $free | Where-Object { $version -in $_.versions } | Select-Object -First 1
                if (-not $slot) { continue }
                [IO.File]::Delete($slot.ready)
                Write-JsonFile $slot.inbox @{ jobId = $file.BaseName }
                [IO.File]::Delete($file.FullName)
                $free = @($free | Where-Object { $_ -ne $slot })
                if (-not $free.Count) { break }
            }
        }
        Start-Sleep -Milliseconds 125
    }
} catch {
    if (Test-VrBusyError $_) { $exitCode = $vrBusyExitCode } else { $exitCode = 1 }
    [Console]::Error.WriteLine($_.Exception.Message)
} finally {
    $null = [IO.Directory]::CreateDirectory($stopPath)
    foreach ($slot in $slots) {
        $null = Wait-Job $slot.worker
        if ($slot.worker.State -ne 'Completed') {
            $exitCode = 1
            [Console]::Error.WriteLine("Slot failed: $($slot.worker.ChildJobs[0].JobStateInfo.Reason)")
        }
    }
    if ([IO.Directory]::Exists($harnessVrSignal)) { $exitCode = $vrBusyExitCode }
    [IO.File]::Delete($endpoint)
    $owner.Dispose()
}
exit $exitCode
