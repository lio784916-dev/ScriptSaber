<#
.SYNOPSIS
    Derive ScriptSaber project status (tasks, git state, read budget, canonical docs) from SSoT files.
.DESCRIPTION
    Run from the repository root:
        ./tools/Status.ps1
        ./tools/Status.ps1 -Check
        ./tools/Status.ps1 -Json
        ./tools/Status.ps1 -SkipBudget
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$Json,
    [switch]$SkipBudget
)

$ErrorActionPreference = 'Stop'
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
try { [Console]::OutputEncoding = $utf8NoBom } catch {}
$OutputEncoding = $utf8NoBom

$root = [System.IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))

$phaseOrder = [ordered]@{
    'repro'         = @{ Index = 1; Label = '実機での再発待ち' }
    'now'           = @{ Index = 2; Label = '直近（v0.x 期間）' }
    'pre-expansion' = @{ Index = 3; Label = '拡張前検討' }
    'future'        = @{ Index = 4; Label = '将来フェーズ' }
}
$allowedMetaKeys = @('phase', 'owner', 'order', 'label')
$allowedOwners = @('local', 'pr')

function Strip-InlineMarkdown([string]$text) {
    if ([string]::IsNullOrWhiteSpace($text)) { return '' }
    $s = [regex]::Replace($text, '\[([^\]]+)\]\([^)]+\)', '$1')
    $s = $s -replace '\*\*(.+?)\*\*', '$1'
    $s = $s -replace '`([^`]+)`', '$1'
    $s = ($s -replace '\s+', ' ').Trim()
    if ($s.Length -gt 120) {
        return $s.Substring(0, 117) + '...'
    }
    return $s
}

function Parse-TaskFile([string]$fullPath, [string]$relPath, [System.Collections.Generic.List[string]]$issues) {
    $lines = [System.IO.File]::ReadAllLines($fullPath, $utf8NoBom)
    if ($lines.Length -eq 0 -or $lines[0].Trim() -ne '---') {
        $issues.Add("${relPath}: missing YAML frontmatter starting with '---'")
        return $null
    }

    $fmEnd = -1
    for ($i = 1; $i -lt $lines.Length; $i++) {
        if ($lines[$i].Trim() -eq '---') {
            $fmEnd = $i
            break
        }
    }
    if ($fmEnd -lt 0) {
        $issues.Add("${relPath}: unterminated YAML frontmatter")
        return $null
    }

    $meta = @{}
    for ($i = 1; $i -lt $fmEnd; $i++) {
        $raw = $lines[$i].Trim()
        if ($raw -eq '' -or $raw.StartsWith('#')) { continue }
        if ($raw -match '^([a-z0-9_-]+)\s*:\s*(.*)$') {
            $key = $Matches[1]
            $val = $Matches[2].Trim()
            # Strip trailing inline comment preceded by whitespace
            $val = [regex]::Replace($val, '\s+#.*$', '').Trim()
            if (($val.StartsWith('"') -and $val.EndsWith('"') -and $val.Length -ge 2) -or
                ($val.StartsWith("'") -and $val.EndsWith("'") -and $val.Length -ge 2)) {
                $val = $val.Substring(1, $val.Length - 2)
            }
            if ($key -notin $allowedMetaKeys) {
                $issues.Add("${relPath}: unknown frontmatter key '$key'")
                continue
            }
            if ($meta.ContainsKey($key)) {
                $issues.Add("${relPath}: duplicate frontmatter key '$key'")
                continue
            }
            $meta[$key] = $val
        } else {
            $issues.Add("${relPath}: invalid frontmatter line '$raw'")
        }
    }

    $phase = $meta['phase']
    if ([string]::IsNullOrWhiteSpace($phase) -or -not $phaseOrder.Contains($phase)) {
        $allowed = ($phaseOrder.Keys -join ', ')
        $issues.Add("${relPath}: invalid or missing 'phase' (expected one of: $allowed)")
    }

    $owner = 'local'
    if ($meta.ContainsKey('owner') -and -not [string]::IsNullOrWhiteSpace($meta['owner'])) {
        if ($meta['owner'] -cin $allowedOwners) {
            $owner = $meta['owner']
        } else {
            $allowedO = ($allowedOwners -join ', ')
            $issues.Add("${relPath}: invalid 'owner' '$($meta['owner'])' (expected one of: $allowedO)")
        }
    }

    $orderVal = $null
    if ($meta.ContainsKey('order') -and -not [string]::IsNullOrWhiteSpace($meta['order'])) {
        $parsedOrder = 0
        if ([int]::TryParse($meta['order'], [ref]$parsedOrder)) {
            $orderVal = $parsedOrder
        } else {
            $issues.Add("${relPath}: 'order' must be an integer, got '$($meta['order'])'")
        }
    }

    $id = $null
    $num = $null
    $title = $null
    $inFence = $false
    $checked = 0
    $total = 0
    $inPurpose = $false
    $purposeSummary = ''
    $fallbackSummary = ''

    for ($i = $fmEnd + 1; $i -lt $lines.Length; $i++) {
        $line = $lines[$i]
        if ($line -match '^\s*(```|~~~)') {
            $inFence = -not $inFence
            continue
        }
        if ($inFence) { continue }

        if ($null -eq $title -and $line -match '^#\s+(.+?)\s*$') {
            $h1 = $Matches[1].Trim()
            if ($h1 -match '^T(\d+):\s*(.+)$') {
                $num = [int]$Matches[1]
                $id = "T$($Matches[1])"
                $title = $Matches[2].Trim()
            } else {
                $issues.Add("${relPath}: H1 heading must match '# T<num>: <title>', got '$h1'")
                $title = $h1
            }
            continue
        }

        if ($line -match '^##\s+(.+?)\s*$') {
            $sec = $Matches[1].Trim()
            $inPurpose = ($sec -eq '目的')
            continue
        }

        if ($line -match '^\s*-\s+\[([ xX])\]\s+') {
            $total++
            if ($Matches[1] -ne ' ') { $checked++ }
            continue
        }

        $trimmed = $line.Trim()
        if ($trimmed -ne '' -and -not $trimmed.StartsWith('#') -and -not $trimmed.StartsWith('-') -and -not $trimmed.StartsWith('|')) {
            if ($inPurpose -and $purposeSummary -eq '') {
                $purposeSummary = Strip-InlineMarkdown $trimmed
            } elseif ($null -ne $title -and $fallbackSummary -eq '') {
                $fallbackSummary = Strip-InlineMarkdown $trimmed
            }
        }
    }

    if ($null -eq $title) {
        $issues.Add("${relPath}: missing '# T<num>: <title>' heading")
    }

    $summary = if ($purposeSummary -ne '') { $purposeSummary } else { $fallbackSummary }
    $effectiveOrder = if ($null -ne $orderVal) { $orderVal } elseif ($null -ne $num) { $num } else { 999999 }
    $phaseRank = if ($phase -and $phaseOrder.Contains($phase)) { $phaseOrder[$phase].Index } else { 99 }

    [pscustomobject][ordered]@{
        id         = $id
        num        = $num
        slug       = [System.IO.Path]::GetFileNameWithoutExtension($fullPath)
        path       = $relPath
        phase      = $phase
        phase_rank = $phaseRank
        owner      = $owner
        order      = $effectiveOrder
        label      = if ($meta.ContainsKey('label') -and $meta['label'] -ne '') { $meta['label'] } else { $null }
        title      = $title
        summary    = $summary
        checked    = $checked
        total      = $total
    }
}

$issues = [System.Collections.Generic.List[string]]::new()
$tasksDir = Join-Path $root 'docs/tasks'
$taskList = [System.Collections.Generic.List[object]]::new()

if (Test-Path -LiteralPath $tasksDir -PathType Container) {
    $files = Get-ChildItem -LiteralPath $tasksDir -Filter '*.md' -File | Where-Object { $_.Name -cne 'README.md' } | Sort-Object Name
    foreach ($file in $files) {
        $rel = "docs/tasks/$($file.Name)"
        $parsed = Parse-TaskFile $file.FullName $rel $issues
        if ($null -ne $parsed) {
            $taskList.Add($parsed)
        }
    }
} else {
    $issues.Add('docs/tasks directory not found')
}

$seenIds = @{}
foreach ($t in $taskList) {
    if ($null -ne $t.num) {
        if ($seenIds.ContainsKey($t.num)) {
            $issues.Add("$($t.path): duplicate task ID $($t.id) (also in $($seenIds[$t.num]))")
        } else {
            $seenIds[$t.num] = $t.path
        }
    }
}

$sortedTasks = @($taskList | Sort-Object -Property phase_rank, order, num, path)

if ($Check) {
    if ($issues.Count -gt 0) {
        foreach ($err in $issues) {
            [Console]::Error.WriteLine($err)
        }
        exit 1
    }
    Write-Output "tasks ok ($($sortedTasks.Count) open tasks)"
    exit 0
}

# Compute next task ID from open tasks + git history of docs/tasks
$maxTaskNum = 0
foreach ($t in $sortedTasks) {
    if ($null -ne $t.num -and $t.num -gt $maxTaskNum) { $maxTaskNum = $t.num }
}
$gitHistoryAvailable = $false
try {
    $shallowRaw = ((& git -C $root rev-parse --is-shallow-repository 2>$null) -join '').Trim()
    if ($LASTEXITCODE -eq 0 -and $shallowRaw -eq 'false') {
        $histLines = & git -C $root log -p --unified=0 -- docs/tasks 2>$null
        if ($LASTEXITCODE -eq 0) {
            $gitHistoryAvailable = $true
            if ($histLines) {
                foreach ($hl in $histLines) {
                    if ($hl -match '^[+-]#\s+T(\d+):') {
                        $n = [int]$Matches[1]
                        if ($n -gt $maxTaskNum) { $maxTaskNum = $n }
                    }
                }
            }
        }
    }
} catch {}
$nextTaskId = if ($gitHistoryAvailable) { "T$($maxTaskNum + 1)" } else { $null }

# Canonical public docs (SSoT entrypoints)
$canonicalSpecs = @(
    @{ path = 'AGENTS.md'; role = '恒久ルール（SSoT・境界・規約）' },
    @{ path = 'docs/vision.md'; role = '最終ビジョン・長期ロードマップ' },
    @{ path = 'docs/tasks/README.md'; role = '現在地・タスク運用契約' },
    @{ path = 'docs/guides/commands.md'; role = 'ビルド・テスト・検証コマンド' },
    @{ path = 'README.md'; role = '公開概要・仕様目次' }
)
$canonicalDocs = @(foreach ($doc in $canonicalSpecs) {
    $full = Join-Path $root $doc.path
    [ordered]@{
        path   = $doc.path
        role   = $doc.role
        exists = (Test-Path -LiteralPath $full -PathType Leaf)
    }
})

# Git state
$branch = ''
$headShort = ''
$headSubject = ''
$staged = 0
$unstaged = 0
$untracked = 0
$dirtyTotal = 0
$changedFiles = [System.Collections.Generic.List[object]]::new()
$recentCommits = [System.Collections.Generic.List[object]]::new()

try {
    $branch = ((& git -C $root rev-parse --abbrev-ref HEAD 2>$null) -join '').Trim()
    $headInfo = ((& git -C $root log -n 1 --format=%h%x1f%s 2>$null) -join '').Trim()
    if ($headInfo) {
        $hp = $headInfo -split [char]0x1f, 2
        $headShort = $hp[0]
        if ($hp.Length -gt 1) { $headSubject = $hp[1] }
    }
    $porcelain = @(& git -C $root -c core.quotepath=false status --porcelain=v1 2>$null)
    foreach ($pl in $porcelain) {
        if ([string]::IsNullOrEmpty($pl) -or $pl.Length -lt 4) { continue }
        $dirtyTotal++
        $x = $pl.Substring(0, 1)
        $y = $pl.Substring(1, 1)
        $fp = $pl.Substring(3).Trim()
        if ($x -eq '?' -and $y -eq '?') {
            $untracked++
        } else {
            if ($x -ne ' ') { $staged++ }
            if ($y -ne ' ') { $unstaged++ }
        }
        if ($changedFiles.Count -lt 40) {
            $changedFiles.Add([ordered]@{ code = "$x$y"; path = $fp })
        }
    }
    $logLines = @(& git -C $root log -n 8 --format=%h%x1f%ai%x1f%s 2>$null)
    foreach ($ll in $logLines) {
        if ([string]::IsNullOrWhiteSpace($ll)) { continue }
        $lp = $ll -split [char]0x1f, 3
        if ($lp.Length -ge 3) {
            $recentCommits.Add([ordered]@{
                hash    = $lp[0]
                date    = $lp[1]
                subject = $lp[2]
            })
        }
    }
} catch {}

# ReadBudget (SSoT: delegate to ReadBudget.ps1 -Json)
$readBudget = $null
if (-not $SkipBudget) {
    $rbScript = Join-Path $PSScriptRoot 'ReadBudget.ps1'
    if (Test-Path -LiteralPath $rbScript -PathType Leaf) {
        $rbRaw = (& $rbScript -Json) -join "`n"
        if (-not [string]::IsNullOrWhiteSpace($rbRaw)) {
            $readBudget = $rbRaw | ConvertFrom-Json
        }
    }
}

$phasesMeta = @(foreach ($k in $phaseOrder.Keys) {
    [ordered]@{
        key   = $k
        label = $phaseOrder[$k].Label
        count = @($sortedTasks | Where-Object { $_.phase -eq $k }).Count
    }
})

$payload = [ordered]@{
    generated_at   = (Get-Date).ToString('yyyy-MM-ddTHH:mm:sszzz')
    repo_name      = [System.IO.Path]::GetFileName($root)
    canonical_docs = $canonicalDocs
    git            = [ordered]@{
        branch         = $branch
        head_short     = $headShort
        head_subject   = $headSubject
        dirty_count    = $dirtyTotal
        staged_count   = $staged
        unstaged_count = $unstaged
        untracked_count = $untracked
        changed_files  = @($changedFiles)
        recent_commits = @($recentCommits)
    }
    tasks          = @($sortedTasks)
    phases         = $phasesMeta
    next_task_id   = $nextTaskId
    next_task_id_verified = $gitHistoryAvailable
    read_budget    = $readBudget
    issues         = @($issues)
}

if ($Json) {
    $payload | ConvertTo-Json -Depth 8
    exit 0
}

# Human-readable CLI summary
Write-Output "=== $($payload.repo_name) Status ($($payload.generated_at)) ==="
Write-Output ("Git: {0} @ {1} | dirty: {2} (staged:{3} unstaged:{4} untracked:{5})" -f `
    $branch, $headShort, $dirtyTotal, $staged, $unstaged, $untracked)
if ($headSubject) {
    Write-Output "HEAD: $headSubject"
}

Write-Output ""
$nextDisplay = if ($null -ne $nextTaskId) { $nextTaskId } else { 'unknown (shallow clone or git history unavailable)' }
$prOwnedCount = @($sortedTasks | Where-Object { $_.owner -eq 'pr' }).Count
$prSuffix = if ($prOwnedCount -gt 0) { " (PR: $prOwnedCount)" } else { '' }
Write-Output ("Tasks: {0} open{1} | Next ID: {2}" -f $sortedTasks.Count, $prSuffix, $nextDisplay)
foreach ($pKey in $phaseOrder.Keys) {
    $group = @($sortedTasks | Where-Object { $_.phase -eq $pKey })
    if ($group.Count -eq 0) { continue }
    Write-Output ("  [{0}] {1} ({2})" -f $pKey, $phaseOrder[$pKey].Label, $group.Count)
    foreach ($t in $group) {
        $prog = if ($t.total -gt 0) { " [$($t.checked)/$($t.total)]" } else { '' }
        $lbl = if ($t.label) { " ($($t.label))" } else { '' }
        $own = if ($t.owner -eq 'pr') { '[PR] ' } else { '' }
        Write-Output ("    {0,-5} {1}{2}{3}{4}  -- {5}" -f $t.id, $own, $t.title, $lbl, $prog, $t.path)
    }
}

if ($null -ne $readBudget) {
    Write-Output ""
    $rbSummary = if ($readBudget.ok) { 'OK' } else { 'NG' }
    Write-Output ("ReadBudget: {0} | warn:{1} exception:{2} over:{3} dep-violations:{4}" -f `
        $rbSummary, $readBudget.warn_count, $readBudget.exception_count, $readBudget.over_count, @($readBudget.dependency_violations).Count)
    foreach ($row in @($readBudget.rows | Where-Object { $_.Status -ne 'ok' })) {
        Write-Output ("    [{0}] {1}: {2:N0} / {3:N0} bytes" -f $row.Status, $row.Unit, $row.Body, $row.BodyLimit)
    }
}

if ($issues.Count -gt 0) {
    Write-Output ""
    Write-Output "Task Issues:"
    foreach ($err in $issues) { Write-Output "  ! $err" }
}

Write-Output ""
Write-Output "Canonical Docs:"
foreach ($d in $canonicalDocs) {
    Write-Output ("  {0,-28} {1}" -f $d.path, $d.role)
}
exit 0
