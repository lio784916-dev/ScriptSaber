[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $QueueDir,
    [Parameter(Mandatory)] [string] $BundleDir,
    [string] $InputPath,
    [ValidateRange(1, 3600)] [int] $ReadyTimeoutSeconds = 180,
    [ValidateRange(1, 3600)] [int] $CaseTimeoutSeconds = 60,
    [string[]] $RequirePixels = @(),
    [switch] $MeasureSurface,
    [switch] $ColorOverride,
    [ValidateSet('Sequence', 'Handheld')] [string] $MenuCheck,
    [ValidateSet('Cuts', 'FullCombo')] [string] $EventCheck,
    [switch] $Smoke,
    [ValidateNotNullOrEmpty()] [string] $Environment = 'DefaultEnvironment',
    [switch] $ReflectionCheck,
    [switch] $SurfaceReflectionCheck
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
$jobId = [Guid]::NewGuid().ToString('N')
$summary = [ordered]@{ jobId = $jobId; ok = $false; phase = 'submit'; exitCode = 1 }
try {
    $endpoint = Join-Path (Resolve-FileSystemPath $QueueDir) 'service.json'
    Assert-LocalPath $endpoint
    $service = Read-JsonFile $endpoint
    if (-not $service) {
        Assert-SteamVrStopped
        throw 'No TestHarness service is accepting jobs.'
    }
    $root = $service.root
    $harnessVrSignal = Join-Path $root 'vr-busy'
    Assert-SteamVrStopped
    $bundle = Read-HarnessBundle $BundleDir
    $summary.version = $bundle.version
    $summary.stage = $bundle.stage
    $summary.hashes = $bundle.hashes
    if ($bundle.version -notin $service.versions) { throw "No slot for Beat Saber $($bundle.version)." }
    $options = @{}
    foreach ($key in $PSBoundParameters.Keys) {
        if ($key -in 'RequirePixels', 'MeasureSurface', 'ColorOverride', 'MenuCheck', 'EventCheck',
            'Smoke', 'Environment', 'ReflectionCheck', 'SurfaceReflectionCheck', 'CaseTimeoutSeconds') {
            $value = $PSBoundParameters[$key]
            if ($value -is [switch]) {
                if (-not $value) { continue }
                $value = $true
            }
            $options[$key] = $value
        }
    }
    if ($InputPath) {
        $source = Resolve-FileSystemPath $InputPath
        Assert-LocalPath $source
        $options.InputPath = Join-Path $root "$jobId.scriptsaber"
        [IO.File]::Copy($source, $options.InputPath)
        $summary.inputSha256 = (Get-FileHash -LiteralPath $options.InputPath -Algorithm SHA256).Hash
    }
    $resultPath = Join-Path $root "$jobId.result.json"
    Write-JsonFile (Join-Path $root "$jobId.request.json") @{
        jobId = $jobId; version = $bundle.version; stage = $bundle.stage; hashes = $bundle.hashes
        bundleDir = $bundle.directory; options = $options; inputSha256 = $summary.inputSha256
        readyTimeoutSeconds = $ReadyTimeoutSeconds
    }
    Write-JsonFile (Join-Path $root "$jobId.pending") @{ version = $bundle.version }
    $lockPath = Join-Path (Split-Path $endpoint) 'service.lock'
    while (-not [IO.File]::Exists($resultPath)) {
        $unowned = Open-InstanceLock $lockPath -Try
        if ($unowned) { $unowned.Dispose() }
        if ($unowned -or (Read-JsonFile $endpoint).root -ne $root) {
            if ([IO.File]::Exists($resultPath)) { break }
            Assert-SteamVrStopped
            throw 'The TestHarness service stopped before completing this job.'
        }
        Start-Sleep -Milliseconds 200
    }
    $summary = Read-JsonFile $resultPath
} catch {
    $summary.message = $_.Exception.Message
    if (Test-VrBusyError $_) {
        $summary.phase = 'vr-busy'
        $summary.exitCode = $vrBusyExitCode
    }
}
Write-HarnessSummary $summary
exit $summary.exitCode
