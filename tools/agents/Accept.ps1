[CmdletBinding()]
param(
    [string]$Candidate = 'HEAD',
    [string]$Base = 'main',
    [string]$Task,
    [string]$Instructions,
    [string]$PromptFile,
    [switch]$SkipRustTests,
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
$repo = Get-AgentRepoInfo
$lock = Enter-AgentLock -RepoRoot $repo.RepoRoot
try {
    $dirty = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('status', '--porcelain=v1')).Text
    if ($dirty) {
        throw "Working tree must be clean before running Accept.ps1.`n$dirty"
    }

    $headSha = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', 'HEAD')).Text
    $candidateSha = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', '--verify', '--end-of-options', "$Candidate^{commit}")).Text
    if ($candidateSha -ne $headSha) {
        throw "Candidate ($candidateSha) does not match current HEAD ($headSha). Check out the candidate branch in this working tree first."
    }
    $baseSha = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', '--verify', '--end-of-options', "$Base^{commit}")).Text
    $anc = Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('merge-base', '--is-ancestor', $baseSha, $candidateSha) -AllowFailure
    if ($anc.ExitCode -ne 0) {
        throw "Base ($Base / $baseSha) is not an ancestor of candidate ($candidateSha). Rebase onto $Base first."
    }

    $changedFiles = @((Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('diff', '--name-only', $baseSha, $candidateSha)).Lines |
        Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    if ($changedFiles.Count -eq 0) {
        throw "No diff between $Base ($baseSha) and candidate ($candidateSha)."
    }

    $runDir = New-AgentRunDir -RepoRoot $repo.RepoRoot -Role 'accept'
    $psExe = Get-AgentPowerShellExe
    $passedChecks = [System.Collections.Generic.List[string]]::new()

    function Invoke-AcceptCheck {
        param(
            [string]$Name,
            [string]$FilePath,
            [string[]]$Arguments
        )
        $logPath = Join-Path $runDir "$Name.log"
        $prevPref = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        Push-Location -LiteralPath $repo.RepoRoot
        try {
            $out = & $FilePath @Arguments 2>&1
            $code = $LASTEXITCODE
        } finally {
            Pop-Location
            $ErrorActionPreference = $prevPref
        }
        $text = (@($out | ForEach-Object { [string]$_ }) -join "`n")
        Write-AgentUtf8File -Path $logPath -Content $text
        if ($code -ne 0) {
            throw "Mechanical check '$Name' failed ($code). See: $logPath"
        }
        $passedChecks.Add($Name)
    }

    Invoke-AcceptCheck -Name 'git-diff-check' -FilePath 'git' -Arguments @('-C', $repo.RepoRoot, 'diff', '--check', $baseSha, $candidateSha)
    Invoke-AcceptCheck -Name 'status-check' -FilePath $psExe -Arguments @('-NoProfile', '-NonInteractive', '-File', (Join-Path $repo.RepoRoot 'tools/Status.ps1'), '-Check')
    Invoke-AcceptCheck -Name 'doc-links' -FilePath $psExe -Arguments @('-NoProfile', '-NonInteractive', '-File', (Join-Path $repo.RepoRoot 'tools/CheckDocLinks.ps1'))
    Invoke-AcceptCheck -Name 'read-budget' -FilePath $psExe -Arguments @('-NoProfile', '-NonInteractive', '-File', (Join-Path $repo.RepoRoot 'tools/ReadBudget.ps1'), '-Strict')
    if (-not $SkipRustTests) {
        Invoke-AcceptCheck -Name 'cargo-test' -FilePath 'cargo' -Arguments @('test', '--workspace', '--locked', '--offline')
    }

    $afterChecksDirty = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('status', '--porcelain=v1')).Text
    if ($afterChecksDirty) {
        throw "Mechanical checks left uncommitted changes in the working tree.`n$afterChecksDirty"
    }

    $ticket = if ($Task) { Resolve-TaskTicketPath -RepoRoot $repo.RepoRoot -TaskId $Task } else { $null }
    $modelCfg = Resolve-AgentModelConfig -RepoInfo $repo -Profile $Profile -Model $Model -Effort $Effort
    $roleSpec = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'accept.md'), $script:AgentUtf8NoBom).TrimEnd()
    $payload = ConvertTo-Json -InputObject ([ordered]@{
        base            = $baseSha
        candidate       = $candidateSha
        task            = $Task
        ticket          = $ticket
        instructions    = $note
        passedChecks    = $passedChecks.ToArray()
        skippedChecks   = if ($SkipRustTests) { @('cargo-test') } else { @() }
        changedFiles    = $changedFiles
    }) -Compress

    $prompt = "$roleSpec`n`n---`n`n$payload"
    $result = Invoke-AgentCodex -RepoRoot $repo.RepoRoot -RunDir $runDir -Prompt $prompt `
        -Sandbox 'read-only' -Model $modelCfg.Model -Effort $modelCfg.Effort `
        -TimeoutSeconds $TimeoutSeconds -CodexCommand $Codex

    $afterReviewDirty = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('status', '--porcelain=v1')).Text
    if ($afterReviewDirty) {
        throw "Working tree changed during read-only review.`n$afterReviewDirty"
    }

    $nonEmpty = @($result.Answer -split "`r?`n" | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    $lastLine = if ($nonEmpty.Count -gt 0) { $nonEmpty[$nonEmpty.Count - 1].Trim() } else { '' }
    $m = [regex]::Match($lastLine, '^VERDICT:\s*(PASS|BLOCK|ESCALATE)$')
    if (-not $m.Success) {
        throw "Review answer did not end with a valid 'VERDICT: PASS|BLOCK|ESCALATE' line. See: $runDir"
    }
    $verdict = $m.Groups[1].Value

    $meta = [ordered]@{
        role         = 'accept'
        base         = $baseSha
        candidate    = $candidateSha
        task         = $Task
        ticket       = $ticket
        verdict      = $verdict
        passed       = $passedChecks.ToArray()
        model        = $modelCfg.Model
        effort       = $modelCfg.Effort
        profile      = $modelCfg.Profile
        duration_ms  = $result.DurationMs
        finished_at  = [DateTimeOffset]::UtcNow.ToString('o')
    }
    Write-AgentUtf8File -Path (Join-Path $runDir 'meta.json') -Content (ConvertTo-Json -InputObject $meta -Depth 8)

    [Console]::Out.WriteLine($result.Answer)
    [Console]::Out.WriteLine('')
    [Console]::Out.WriteLine("[accept] verdict=$verdict candidate=$candidateSha base=$baseSha log=$runDir")
    if ($verdict -eq 'PASS') {
        $currentBranch = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('branch', '--show-current')).Text
        $mergeTarget = if ($Candidate -ne 'HEAD') { $Candidate } elseif ($currentBranch) { $currentBranch } else { $candidateSha }
        [Console]::Out.WriteLine("After human approval, integrate on primary main:")
        [Console]::Out.WriteLine("  powershell -NoProfile -File tools/agents/Merge.ps1 -Candidate $mergeTarget -ExpectedHead $candidateSha -Message '<English commit subject>' -Approved")
        exit 0
    } elseif ($verdict -eq 'BLOCK') {
        exit 2
    } else {
        exit 3
    }
} finally {
    $lock.Dispose()
}
