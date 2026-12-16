[CmdletBinding()]
param(
    [string]$Task,
    [Parameter(Position = 0)]
    [string]$Instructions,
    [string]$PromptFile,
    [string]$Branch,
    [string]$Base = 'main',
    [string]$CommitMessage,
    [switch]$NoCommit,
    [string]$Profile,
    [string]$Model,
    [string]$Effort,
    [int]$TimeoutSeconds = 3600,
    [string]$Codex
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
Initialize-AgentConsole
Assert-NotNestedAgent

$note = Read-AgentTextInput -Text $Instructions -PromptFile $PromptFile -Label 'Instructions'
if (-not $note) {
    throw 'Specify agreed instructions with -Instructions <text|-> or -PromptFile <path>.'
}

$repo = Get-AgentRepoInfo
$lock = Enter-AgentLock -RepoRoot $repo.RepoRoot
try {
    $dirty = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('status', '--porcelain=v1')).Text
    if ($dirty) {
        throw "Working tree has uncommitted changes. Clean or save them before running Implement.ps1.`n$dirty"
    }

    $baseSha = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', '--verify', '--end-of-options', "$Base^{commit}")).Text

    if ($Branch) {
        if ($Branch -eq 'main' -or $Branch -eq 'master') {
            throw "Refusing to run implementation directly on '$Branch'. Specify a dedicated branch."
        }
        $exists = Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('show-ref', '--verify', '--quiet', "refs/heads/$Branch") -AllowFailure
        if ($exists.ExitCode -eq 0) {
            [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('checkout', '-q', $Branch))
        } else {
            [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('checkout', '-q', '-b', $Branch, $baseSha))
        }
    } else {
        $current = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('branch', '--show-current')).Text
        if (-not $current -or $current -eq 'main' -or $current -eq 'master') {
            throw "Current checkout is on '$current' (or detached HEAD). Specify a dedicated work branch with -Branch."
        }
        $Branch = $current
    }

    $startHead = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', 'HEAD')).Text
    $ticket = if ($Task) { Resolve-TaskTicketPath -RepoRoot $repo.RepoRoot -TaskId $Task } else { $null }
    $modelCfg = Resolve-AgentModelConfig -RepoInfo $repo -Profile $Profile -Model $Model -Effort $Effort

    $roleSpec = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'implement.md'), $script:AgentUtf8NoBom).TrimEnd()
    $payload = ConvertTo-Json -InputObject ([ordered]@{
        task         = $Task
        ticket       = $ticket
        branch       = $Branch
        base         = $baseSha
        start        = $startHead
        instructions = $note
    }) -Compress

    $prompt = "$roleSpec`n`n---`n`n$payload"
    $runDir = New-AgentRunDir -RepoRoot $repo.RepoRoot -Role 'implement'
    $result = Invoke-AgentCodex -RepoRoot $repo.RepoRoot -RunDir $runDir -Prompt $prompt `
        -Sandbox 'workspace-write' -Model $modelCfg.Model -Effort $modelCfg.Effort `
        -TimeoutSeconds $TimeoutSeconds -CodexCommand $Codex

    $afterBranch = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('branch', '--show-current')).Text
    $afterHead = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', 'HEAD')).Text
    if ($afterBranch -ne $Branch -or $afterHead -ne $startHead) {
        throw "Branch or HEAD changed unexpectedly during worker execution (expected $Branch @ $startHead, got $afterBranch @ $afterHead). Inspect: $runDir"
    }

    $changes = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('status', '--porcelain=v1', '--untracked-files=all')).Lines |
        Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    $finalHead = $startHead
    $committed = $false

    if ($changes.Count -gt 0 -and -not $NoCommit) {
        [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('add', '-A', '--', '.'))
        $check = Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('diff', '--cached', '--check') -AllowFailure
        if ($check.ExitCode -ne 0) {
            [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('reset', '-q'))
            throw "Whitespace / conflict marker check failed (git diff --cached --check):`n$($check.Text)"
        }
        $msg = if ($CommitMessage) {
            $CommitMessage
        } elseif ($Task) {
            "wip: $Task implementation"
        } else {
            "wip: $Branch implementation"
        }
        [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('commit', '-q', '-m', $msg))
        $finalHead = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', 'HEAD')).Text
        $committed = $true
    }

    $meta = [ordered]@{
        role          = 'implement'
        task          = $Task
        ticket        = $ticket
        branch        = $Branch
        base          = $baseSha
        start         = $startHead
        head          = $finalHead
        changed_count = $changes.Count
        committed     = $committed
        model         = $modelCfg.Model
        effort        = $modelCfg.Effort
        profile       = $modelCfg.Profile
        duration_ms   = $result.DurationMs
        finished_at   = [DateTimeOffset]::UtcNow.ToString('o')
    }
    Write-AgentUtf8File -Path (Join-Path $runDir 'meta.json') -Content (ConvertTo-Json -InputObject $meta -Depth 8)

    [Console]::Out.WriteLine($result.Answer)
    [Console]::Out.WriteLine('')
    [Console]::Out.WriteLine("[implement] branch=$Branch head=$finalHead changed=$($changes.Count) committed=$committed log=$runDir")
} finally {
    $lock.Dispose()
}
