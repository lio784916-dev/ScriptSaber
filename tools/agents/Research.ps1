[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Question,
    [string]$PromptFile,
    [string]$Revision = 'HEAD',
    [string]$Profile,
    [string]$Model,
    [string]$Effort,
    [int]$TimeoutSeconds = 1800,
    [string]$Codex
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
Initialize-AgentConsole
Assert-NotNestedAgent

$query = Read-AgentTextInput -Text $Question -PromptFile $PromptFile -Label 'Question'
if (-not $query) {
    throw 'Specify a question with -Question <text|-> or -PromptFile <path>.'
}

$repo = Get-AgentRepoInfo
$lock = Enter-AgentLock -RepoRoot $repo.RepoRoot
try {
    $revSha = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', '--verify', '--end-of-options', "$Revision^{commit}")).Text
    $modelCfg = Resolve-AgentModelConfig -RepoInfo $repo -Profile $Profile -Model $Model -Effort $Effort
    $roleSpec = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'research.md'), $script:AgentUtf8NoBom).TrimEnd()
    $payload = ConvertTo-Json -InputObject ([ordered]@{
        revision = $revSha
        question = $query
    }) -Compress

    $prompt = "$roleSpec`n`n---`n`n$payload"
    $runDir = New-AgentRunDir -RepoRoot $repo.RepoRoot -Role 'research'
    $result = Invoke-AgentCodex -RepoRoot $repo.RepoRoot -RunDir $runDir -Prompt $prompt `
        -Sandbox 'read-only' -Model $modelCfg.Model -Effort $modelCfg.Effort `
        -TimeoutSeconds $TimeoutSeconds -CodexCommand $Codex

    $meta = [ordered]@{
        role        = 'research'
        revision    = $revSha
        model       = $modelCfg.Model
        effort      = $modelCfg.Effort
        profile     = $modelCfg.Profile
        duration_ms = $result.DurationMs
        finished_at = [DateTimeOffset]::UtcNow.ToString('o')
    }
    Write-AgentUtf8File -Path (Join-Path $runDir 'meta.json') -Content (ConvertTo-Json -InputObject $meta -Depth 8)

    [Console]::Out.WriteLine($result.Answer)
    [Console]::Out.WriteLine('')
    [Console]::Out.WriteLine("[research] revision=$revSha log=$runDir")
} finally {
    $lock.Dispose()
}
