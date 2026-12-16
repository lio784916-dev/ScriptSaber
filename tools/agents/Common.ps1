# Common helpers for tools/agents/*.ps1 (Windows PowerShell 5.1 & PowerShell 7 compatible).

$script:AgentUtf8NoBom = [System.Text.UTF8Encoding]::new($false)

function Initialize-AgentConsole {
    try { [Console]::InputEncoding = $script:AgentUtf8NoBom } catch {}
    try { [Console]::OutputEncoding = $script:AgentUtf8NoBom } catch {}
    $script:OutputEncoding = $script:AgentUtf8NoBom
}

function Assert-NotNestedAgent {
    if ($env:SCRIPTSABER_AGENT_ACTIVE -eq '1') {
        throw 'Nested agent invocation is forbidden (SCRIPTSABER_AGENT_ACTIVE=1).'
    }
}

function Get-AgentPowerShellExe {
    $isWin = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
    if ($PSVersionTable.PSEdition -eq 'Desktop') {
        return (Join-Path $PSHOME 'powershell.exe')
    }
    if ($isWin) {
        return (Join-Path $PSHOME 'pwsh.exe')
    }
    return (Join-Path $PSHOME 'pwsh')
}

function Invoke-AgentGit {
    param(
        [Parameter(Mandatory)][string]$RepoRoot,
        [Parameter(Mandatory)][string[]]$Arguments,
        [switch]$AllowFailure
    )
    $prevPref = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & git -C $RepoRoot -c core.quotepath=false @Arguments 2>&1
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevPref
    }
    $lines = @($output | ForEach-Object { [string]$_ })
    if (-not $AllowFailure -and $code -ne 0) {
        $detail = ($lines -join [Environment]::NewLine).Trim()
        throw "git $($Arguments[0]) failed ($code): $detail"
    }
    return [pscustomobject]@{
        ExitCode = $code
        Lines    = $lines
        Text     = ($lines -join "`n").Trim()
    }
}

function Get-AgentRepoInfo {
    param([string]$WorkingDirectory = (Get-Location).Path)

    $resolved = (Resolve-Path -LiteralPath $WorkingDirectory).Path
    $top = (Invoke-AgentGit -RepoRoot $resolved -Arguments @('rev-parse', '--show-toplevel')).Text
    if (-not $top) { throw "Not inside a Git repository: $resolved" }
    $repoRoot = [System.IO.Path]::GetFullPath($top)

    $commonRaw = (Invoke-AgentGit -RepoRoot $repoRoot -Arguments @('rev-parse', '--git-common-dir')).Text
    $commonDir = if ([System.IO.Path]::IsPathRooted($commonRaw)) {
        [System.IO.Path]::GetFullPath($commonRaw)
    } else {
        [System.IO.Path]::GetFullPath((Join-Path $repoRoot $commonRaw))
    }
    $primaryRoot = Split-Path -Parent $commonDir

    return [pscustomobject]@{
        RepoRoot    = $repoRoot
        CommonDir   = $commonDir
        PrimaryRoot = $primaryRoot
        IsPrimary   = ($repoRoot.TrimEnd('\', '/').Equals($primaryRoot.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase))
    }
}

function Enter-AgentLock {
    param([Parameter(Mandatory)][string]$RepoRoot)

    $runsRoot = Join-Path $RepoRoot 'target/agent-runs'
    [void][System.IO.Directory]::CreateDirectory($runsRoot)
    $lockPath = Join-Path $runsRoot '.agent.lock'
    try {
        return [System.IO.File]::Open($lockPath, [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
    } catch [System.IO.IOException] {
        throw "Another agent run is already active in this working tree: $RepoRoot (lock: $lockPath)"
    }
}

function Read-AgentTextInput {
    param(
        [string]$Text,
        [string]$PromptFile,
        [string]$Label = 'Prompt'
    )
    if ($Text -and $PromptFile) {
        throw "Specify either -$Label or -PromptFile, not both."
    }
    if ($PromptFile) {
        if (-not (Test-Path -LiteralPath $PromptFile -PathType Leaf)) {
            throw "Prompt file not found: $PromptFile"
        }
        return [System.IO.File]::ReadAllText((Resolve-Path -LiteralPath $PromptFile).Path, $script:AgentUtf8NoBom).Trim()
    }
    if ($Text -eq '-') {
        return [Console]::In.ReadToEnd().Trim()
    }
    if ($Text) {
        return $Text.Trim()
    }
    return ''
}

function Resolve-AgentModelConfig {
    param(
        [Parameter(Mandatory)]$RepoInfo,
        [string]$Profile,
        [string]$Model,
        [string]$Effort
    )
    $resolvedModel = $Model
    $resolvedEffort = $Effort
    $profilePath = $null

    if ($Profile) {
        if ($Profile -notmatch '^[a-zA-Z0-9._-]+$') {
            throw "Invalid profile name: $Profile"
        }
        $candidates = @(
            (Join-Path $RepoInfo.RepoRoot ".codex/agents/$Profile.toml"),
            (Join-Path $RepoInfo.RepoRoot ".local-notes/codex/agents/$Profile.toml"),
            (Join-Path $RepoInfo.PrimaryRoot ".codex/agents/$Profile.toml"),
            (Join-Path $RepoInfo.PrimaryRoot ".local-notes/codex/agents/$Profile.toml")
        )
        foreach ($cand in $candidates) {
            if (Test-Path -LiteralPath $cand -PathType Leaf) {
                $profilePath = (Resolve-Path -LiteralPath $cand).Path
                break
            }
        }
        if (-not $profilePath) {
            throw "Profile '$Profile' was not found under .codex/agents/ or .local-notes/codex/agents/."
        }
        $toml = [System.IO.File]::ReadAllText($profilePath, $script:AgentUtf8NoBom)
        if (-not $resolvedModel) {
            $m = [regex]::Match($toml, '(?m)^\s*model\s*=\s*"([^"]+)"')
            if ($m.Success) { $resolvedModel = $m.Groups[1].Value }
        }
        if (-not $resolvedEffort) {
            $e = [regex]::Match($toml, '(?m)^\s*model_reasoning_effort\s*=\s*"([^"]+)"')
            if ($e.Success) { $resolvedEffort = $e.Groups[1].Value }
        }
    }

    return [pscustomobject]@{
        Profile     = $Profile
        ProfilePath = $profilePath
        Model       = $resolvedModel
        Effort      = $resolvedEffort
    }
}

function Quote-AgentWinArg {
    param([string]$Value)
    if ($null -eq $Value -or $Value.Length -eq 0) { return '""' }
    if ($Value -notmatch '[\s"]') { return $Value }
    $sb = [System.Text.StringBuilder]::new('"')
    $slashes = 0
    foreach ($ch in $Value.ToCharArray()) {
        if ($ch -eq '\') {
            $slashes++
        } elseif ($ch -eq '"') {
            [void]$sb.Append('\', $slashes * 2 + 1)
            [void]$sb.Append('"')
            $slashes = 0
        } else {
            if ($slashes -gt 0) { [void]$sb.Append('\', $slashes); $slashes = 0 }
            [void]$sb.Append($ch)
        }
    }
    if ($slashes -gt 0) { [void]$sb.Append('\', $slashes * 2) }
    [void]$sb.Append('"')
    return $sb.ToString()
}

function New-AgentRunDir {
    param(
        [Parameter(Mandatory)][string]$RepoRoot,
        [Parameter(Mandatory)][string]$Role
    )
    $stamp = [DateTime]::Now.ToString('yyyyMMdd-HHmmss')
    $shortId = [guid]::NewGuid().ToString('N').Substring(0, 6)
    $dir = Join-Path $RepoRoot "target/agent-runs/$Role-$stamp-$shortId"
    [void][System.IO.Directory]::CreateDirectory($dir)
    return $dir
}

function Write-AgentUtf8File {
    param(
        [Parameter(Mandatory)][string]$Path,
        [AllowEmptyString()][string]$Content
    )
    [System.IO.File]::WriteAllText($Path, $Content, $script:AgentUtf8NoBom)
}

function Invoke-AgentCodex {
    param(
        [Parameter(Mandatory)][string]$RepoRoot,
        [Parameter(Mandatory)][string]$RunDir,
        [Parameter(Mandatory)][string]$Prompt,
        [Parameter(Mandatory)][ValidateSet('read-only', 'workspace-write')][string]$Sandbox,
        [string]$Model,
        [string]$Effort,
        [int]$TimeoutSeconds = 3600,
        [string]$CodexCommand
    )
    if ($TimeoutSeconds -le 0 -or $TimeoutSeconds -gt 86400) {
        throw "Timeout must be between 1 and 86400 seconds."
    }

    Write-AgentUtf8File -Path (Join-Path $RunDir 'request.md') -Content $Prompt

    $executable = if ($CodexCommand) {
        $CodexCommand
    } elseif ($env:SCRIPTSABER_AGENT_CODEX) {
        $env:SCRIPTSABER_AGENT_CODEX
    } else {
        'codex'
    }

    $isWin = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
    $cmd = Get-Command $executable -CommandType Application, ExternalScript -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $cmd -and (Test-Path -LiteralPath $executable -PathType Leaf)) {
        $cmd = [pscustomobject]@{ Source = (Resolve-Path -LiteralPath $executable).Path }
    }
    if (-not $cmd -and $isWin) {
        $freshPath = @([Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')) -join ';'
        $env:PATH = "$env:PATH;$freshPath"
        $cmd = Get-Command $executable -CommandType Application, ExternalScript -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    if (-not $cmd) {
        throw "Codex CLI executable not found: $executable. Install and authenticate Codex CLI, or pass -Codex."
    }

    $execFile = $cmd.Source
    if ($isWin -and $execFile -match '\.(cmd|bat)$') {
        $shim = [System.IO.Path]::ChangeExtension($execFile, '.ps1')
        if (Test-Path -LiteralPath $shim -PathType Leaf) { $execFile = $shim }
    }

    $argList = [System.Collections.Generic.List[string]]::new()
    $argList.AddRange([string[]]@(
        'exec', '--json', '--ephemeral', '--sandbox', $Sandbox,
        '-c', 'approval_policy="never"',
        '--disable', 'multi_agent', '--disable', 'multi_agent_v2'
    ))
    if ($Model) { $argList.AddRange([string[]]@('--model', $Model)) }
    if ($Effort) { $argList.AddRange([string[]]@('-c', "model_reasoning_effort=`"$Effort`"")) }
    if ($isWin) { $argList.AddRange([string[]]@('-c', 'windows.sandbox="unelevated"')) }
    $argList.Add('-')

    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    foreach ($key in @(
        'CODEX_WINDOWS_REGISTERED_CORE', 'CODEX_WINDOWS_SANDBOX_PACKAGE_FAMILY',
        'CODEX_APP_TOOLS_PIPE_PATH', 'CODEX_SESSION_ID', 'CODEX_THREAD_ID',
        'CODEX_TOOL_CALL_ID', 'CODEX_INTERNAL_ORIGINATOR_OVERRIDE'
    )) {
        $psi.EnvironmentVariables.Remove($key)
    }
    $psi.EnvironmentVariables['SCRIPTSABER_AGENT_ACTIVE'] = '1'
    $psi.EnvironmentVariables['CARGO_NET_OFFLINE'] = 'true'

    $processArgs = $argList.ToArray()
    if ($execFile -match '\.ps1$') {
        $psExe = Get-AgentPowerShellExe
        $psi.EnvironmentVariables['SCRIPTSABER_AGENT_SHIM_PATH'] = $execFile
        $psi.EnvironmentVariables['SCRIPTSABER_AGENT_SHIM_ARGS'] = ConvertTo-Json -InputObject $processArgs -Compress
        $wrapper = @('-NoProfile', '-NonInteractive')
        if ($isWin) { $wrapper += @('-ExecutionPolicy', 'Bypass') }
        $wrapper += @('-Command', '$a = ConvertFrom-Json $env:SCRIPTSABER_AGENT_SHIM_ARGS; & $env:SCRIPTSABER_AGENT_SHIM_PATH @a; exit $LASTEXITCODE')
        $execFile = $psExe
        $processArgs = $wrapper
    }

    $psi.FileName = $execFile
    if ($psi.PSObject.Properties['ArgumentList']) {
        foreach ($a in $processArgs) { $psi.ArgumentList.Add($a) }
    } else {
        $psi.Arguments = ($processArgs | ForEach-Object { Quote-AgentWinArg $_ }) -join ' '
    }
    $psi.WorkingDirectory = $RepoRoot
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $script:AgentUtf8NoBom
    $psi.StandardErrorEncoding = $script:AgentUtf8NoBom

    $prevInEncoding = $null
    if ($psi.PSObject.Properties['StandardInputEncoding']) {
        $psi.StandardInputEncoding = $script:AgentUtf8NoBom
    } else {
        try {
            $prevInEncoding = [Console]::InputEncoding
            [Console]::InputEncoding = $script:AgentUtf8NoBom
        } catch {}
    }

    $proc = [System.Diagnostics.Process]::new()
    $proc.StartInfo = $psi
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $timedOut = $false
    $inputError = $null
    $stdoutText = ''
    $stderrText = ''
    $exitCode = 1

    try {
        try {
            [void]$proc.Start()
        } finally {
            if ($null -ne $prevInEncoding) {
                try { [Console]::InputEncoding = $prevInEncoding } catch {}
            }
        }
        $timeoutMs = $TimeoutSeconds * 1000
        $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
        $stderrTask = $proc.StandardError.ReadToEndAsync()
        try {
            $timedOut = -not $proc.StandardInput.WriteAsync($Prompt).Wait($timeoutMs)
            if (-not $timedOut) { $proc.StandardInput.Close() }
        } catch {
            $inputError = $_.Exception.GetBaseException().Message
        }

        if (-not $timedOut) {
            $remainingMs = [int][Math]::Max(0, $timeoutMs - $timer.ElapsedMilliseconds)
            $timedOut = -not $proc.WaitForExit($remainingMs)
        }
        if ($timedOut -and -not $proc.HasExited) {
            try {
                if ($isWin -and $PSVersionTable.PSEdition -eq 'Desktop') {
                    & taskkill.exe /T /F /PID $proc.Id 2>$null | Out-Null
                } else {
                    $proc.Kill($true)
                }
            } catch {
                try { $proc.Kill() } catch {}
            }
            [void]$proc.WaitForExit(5000)
        }

        $stdoutText = if (-not $timedOut -or $stdoutTask.Wait(1000)) { $stdoutTask.GetAwaiter().GetResult() } else { '' }
        $stderrText = if (-not $timedOut -or $stderrTask.Wait(1000)) { $stderrTask.GetAwaiter().GetResult() } else { '' }
        $exitCode = if ($timedOut) { -1 } else { $proc.ExitCode }
    } finally {
        $proc.Dispose()
    }

    Write-AgentUtf8File -Path (Join-Path $RunDir 'stdout.jsonl') -Content $stdoutText
    Write-AgentUtf8File -Path (Join-Path $RunDir 'stderr.log') -Content $stderrText

    $reply = ''
    $completed = $false
    $turnError = ''
    foreach ($line in ($stdoutText -split "`r?`n")) {
        $trimmed = $line.Trim()
        if ($trimmed.Length -eq 0) { continue }
        try { $ev = $trimmed | ConvertFrom-Json } catch { continue }
        switch ($ev.type) {
            'item.completed' {
                if ($ev.item -and $ev.item.type -eq 'agent_message' -and $null -ne $ev.item.text) {
                    $reply = [string]$ev.item.text
                }
            }
            'turn.completed' { $completed = $true }
            'turn.failed' {
                $completed = $false
                if ($ev.error -and $ev.error.message) { $turnError = [string]$ev.error.message }
            }
            'error' {
                if ($ev.message) { $turnError = [string]$ev.message }
            }
        }
    }

    if ($reply.Length -gt 0) {
        Write-AgentUtf8File -Path (Join-Path $RunDir 'answer.md') -Content $reply
    }

    if ($timedOut) {
        throw "Codex timed out after $TimeoutSeconds seconds. See: $RunDir"
    }
    if ($inputError) {
        throw "Failed to send prompt to Codex: $inputError. See: $RunDir"
    }
    if ($exitCode -ne 0) {
        $msg = if ($turnError) { $turnError } elseif ($stderrText.Trim()) { $stderrText.Trim() } else { "exit code $exitCode" }
        throw "Codex exited with error ($exitCode): $msg. See: $RunDir"
    }
    if (-not $completed -or [string]::IsNullOrWhiteSpace($reply)) {
        $msg = if ($turnError) { $turnError } else { 'no completed agent_message event' }
        throw "Codex did not return a completed answer ($msg). See: $RunDir"
    }

    return [pscustomobject]@{
        Answer     = $reply
        RunDir     = $RunDir
        DurationMs = [long]$timer.ElapsedMilliseconds
    }
}

function Resolve-TaskTicketPath {
    param(
        [Parameter(Mandatory)][string]$RepoRoot,
        [Parameter(Mandatory)][string]$TaskId
    )
    if ($TaskId -notmatch '^T\d+$') { return $null }
    $psExe = Get-AgentPowerShellExe
    $statusScript = Join-Path $RepoRoot 'tools/Status.ps1'
    if (-not (Test-Path -LiteralPath $statusScript -PathType Leaf)) { return $null }
    $json = & $psExe -NoProfile -NonInteractive -File $statusScript -SkipBudget -Json
    if ($LASTEXITCODE -ne 0 -or -not $json) { return $null }
    $parsed = ($json -join "`n") | ConvertFrom-Json
    foreach ($t in @($parsed.tasks)) {
        if ($t.id -eq $TaskId) { return [string]$t.path }
    }
    return $null
}
