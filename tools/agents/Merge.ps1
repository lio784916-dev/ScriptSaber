[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{40}$')][string]$ExpectedHead,
    [Parameter(Mandatory)][string]$Message,
    [switch]$Approved
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'Common.ps1')
Initialize-AgentConsole
Assert-NotNestedAgent

if (-not $Approved) {
    throw 'Pass -Approved only after explicit human approval of this exact candidate commit.'
}
if ([string]::IsNullOrWhiteSpace($Message)) {
    throw 'Specify an English commit subject with -Message.'
}

$repo = Get-AgentRepoInfo
if (-not $repo.IsPrimary) {
    throw "Run Merge.ps1 from the primary checkout ($($repo.PrimaryRoot))."
}

$lock = Enter-AgentLock -RepoRoot $repo.RepoRoot
try {
    $branch = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('branch', '--show-current')).Text
    if ($branch -ne 'main') {
        throw "Primary checkout must be on 'main' (currently '$branch')."
    }
    $dirty = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('status', '--porcelain=v1')).Text
    if ($dirty) {
        throw "Primary main has uncommitted changes. Clean or commit them first.`n$dirty"
    }

    $mainSha = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', 'HEAD')).Text
    $candidateSha = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', '--verify', '--end-of-options', "$Candidate^{commit}")).Text
    if (-not $candidateSha.Equals($ExpectedHead, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Candidate '$Candidate' resolved to $candidateSha, which does not match -ExpectedHead ($ExpectedHead)."
    }

    $anc = Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('merge-base', '--is-ancestor', $mainSha, $candidateSha) -AllowFailure
    if ($anc.ExitCode -ne 0) {
        throw "Current main ($mainSha) is not an ancestor of $candidateSha. Rebase and re-verify before integrating."
    }

    $diffFiles = @((Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('diff', '--name-only', $mainSha, $candidateSha)).Lines |
        Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    if ($diffFiles.Count -eq 0) {
        throw "No changes to integrate between main ($mainSha) and $candidateSha."
    }

    $candidateTree = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', "$candidateSha^{tree}")).Text
    [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('merge', '--squash', '--no-commit', $candidateSha))
    $stagedTree = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('write-tree')).Text
    if ($stagedTree -ne $candidateTree) {
        [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('reset', '--merge') -AllowFailure)
        throw "Staged tree ($stagedTree) differs from reviewed candidate tree ($candidateTree). Integration aborted."
    }

    [void](Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('commit', '-q', '-m', $Message.Trim()))
    $newMain = (Invoke-AgentGit -RepoRoot $repo.RepoRoot -Arguments @('rev-parse', 'HEAD')).Text
    [Console]::Out.WriteLine("[merge] integrated=$newMain candidate=$candidateSha files=$($diffFiles.Count)")
} finally {
    $lock.Dispose()
}
