[CmdletBinding(DefaultParameterSetName = 'List')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Start')]
    [switch]$Start,
    [Parameter(Mandatory, ParameterSetName = 'Finish')]
    [switch]$Finish,
    [Parameter(Mandatory, ParameterSetName = 'Review')]
    [switch]$Review,
    [Parameter(Mandatory, ParameterSetName = 'List')]
    [switch]$List,

    [Parameter(Mandatory, ParameterSetName = 'Start')]
    [ValidateNotNullOrEmpty()]
    [string]$Harness,
    [Parameter(Mandatory, ParameterSetName = 'Start')]
    [ValidateSet('OpenCode', 'Codex', 'CodexSubagent')]
    [string]$Backend,
    [Parameter(Mandatory, ParameterSetName = 'Start')]
    [ValidateSet('research', 'implementation')]
    [string]$Kind,
    [Parameter(Mandatory, ParameterSetName = 'Start')]
    [ValidateNotNullOrEmpty()]
    [string]$Model,
    [Parameter(Mandatory, ParameterSetName = 'Start')]
    [ValidateNotNullOrEmpty()]
    [string]$Effort,
    [Parameter(ParameterSetName = 'Start')]
    [ValidateNotNullOrEmpty()]
    [string]$TaskId,
    [Parameter(Mandatory, ParameterSetName = 'Start')]
    [ValidateNotNullOrEmpty()]
    [string]$Request,

    [Parameter(Mandatory, ParameterSetName = 'Finish')]
    [Parameter(Mandatory, ParameterSetName = 'Review')]
    [ValidatePattern('^[0-9a-f]{32}$')]
    [string]$AttemptId,
    [Parameter(Mandatory, ParameterSetName = 'Finish')]
    [ValidateSet('completed', 'failed', 'timed_out')]
    [string]$Execution,
    [Parameter(ParameterSetName = 'Finish')]
    [string]$SessionId,
    [Parameter(ParameterSetName = 'Finish')]
    [int]$ExitCode,
    [Parameter(ParameterSetName = 'Finish')]
    [ValidateScript({ $_ -ge 0 })]
    [decimal]$CostUsd,
    [Parameter(ParameterSetName = 'Finish')]
    [switch]$CostPartial,
    [Parameter(ParameterSetName = 'Finish')]
    [AllowEmptyString()]
    [string]$Report,

    [Parameter(Mandatory, ParameterSetName = 'Review')]
    [ValidateSet('accepted', 'needs_followup', 'rejected')]
    [string]$Verdict,
    [Parameter(Mandatory, ParameterSetName = 'Review')]
    [ValidateScript({ -not [string]::IsNullOrWhiteSpace($_) })]
    [string]$Note
)

$ErrorActionPreference = 'Stop'
$utf8 = [System.Text.UTF8Encoding]::new($false)
$repoRoot = Split-Path -Parent $PSScriptRoot
$runsDir = Join-Path $repoRoot '.local-notes/ai/runs'

function Write-AttemptRecord($record, [string]$path) {
    $tempPath = "$path.$([guid]::NewGuid().ToString('N')).tmp"
    $line = ConvertTo-Json -InputObject $record -Compress
    try {
        [System.IO.File]::WriteAllLines($tempPath, [string[]]@($line), $utf8)
        if ([System.IO.File]::Exists($path)) {
            [System.IO.File]::Replace($tempPath, $path, [NullString]::Value)
        } else {
            [System.IO.File]::Move($tempPath, $path)
        }
    } finally {
        [System.IO.File]::Delete($tempPath)
    }
}

function Read-AttemptRecord([string]$path) {
    $share = [System.IO.FileShare]::Read -bor [System.IO.FileShare]::Delete
    $stream = [System.IO.File]::Open($path, 'Open', 'Read', $share)
    $reader = [System.IO.StreamReader]::new($stream, $utf8)
    try { $reader.ReadLine() } finally { $reader.Dispose() }
}

if ($List) {
    if (Test-Path -LiteralPath $runsDir -PathType Container) {
        foreach ($run in Get-ChildItem -LiteralPath $runsDir -Directory) {
            $path = Join-Path $run.FullName 'attempt.jsonl'
            if ([System.IO.File]::Exists($path)) {
                Read-AttemptRecord $path
            }
        }
    }
    return
}

$now = [DateTimeOffset]::UtcNow
if ($Start) {
    $AttemptId = [guid]::NewGuid().ToString('N')
    if (-not $TaskId) { $TaskId = $AttemptId }
    $runDir = Join-Path $runsDir $AttemptId
    [void][System.IO.Directory]::CreateDirectory($runDir)
    [System.IO.File]::WriteAllText((Join-Path $runDir 'request.md'), $Request, $utf8)
    $record = [ordered]@{
        task_id = $TaskId
        attempt_id = $AttemptId
        harness = $Harness
        backend = $Backend
        kind = $Kind.ToLowerInvariant()
        model = $Model
        effort = $Effort.ToLowerInvariant()
        started_at = $now.ToString('o')
        finished_at = $null
        duration_ms = $null
        session_id = $null
        execution = 'running'
        exit_code = $null
        cost_usd = $null
        cost_partial = $false
        verdict = $null
        note = $null
        reviewed_at = $null
        request_file = 'request.md'
        report_file = $null
    }
    Write-AttemptRecord $record (Join-Path $runDir 'attempt.jsonl')
    $AttemptId
    return
}

$runDir = Join-Path $runsDir $AttemptId.ToLowerInvariant()
$path = Join-Path $runDir 'attempt.jsonl'
$record = Read-AttemptRecord $path | ConvertFrom-Json
if ($Finish) {
    if ($record.execution -ne 'running') { throw "Attempt $AttemptId already has an execution result." }
    $record.execution = $Execution.ToLowerInvariant()
    $record.finished_at = $now.ToString('o')
    $record.duration_ms = [long]($now - [DateTimeOffset]$record.started_at).TotalMilliseconds
    if ($SessionId) { $record.session_id = $SessionId }
    if ($PSBoundParameters.ContainsKey('ExitCode')) { $record.exit_code = $ExitCode }
    if ($PSBoundParameters.ContainsKey('CostUsd')) {
        $record.cost_usd = $CostUsd
        $record.cost_partial = [bool]$CostPartial
    }
    if ($Report.Length -gt 0) {
        [System.IO.File]::WriteAllText((Join-Path $runDir 'report.md'), $Report, $utf8)
        $record.report_file = 'report.md'
    }
} else {
    if ($record.execution -eq 'running') { throw "Finish attempt $AttemptId before reviewing it." }
    $record.verdict = $Verdict.ToLowerInvariant()
    $record.note = ($Note.Trim() -replace '\s+', ' ')
    $record.reviewed_at = $now.ToString('o')
}
Write-AttemptRecord $record $path
