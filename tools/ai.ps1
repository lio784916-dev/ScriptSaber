[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Prompt,
    [string]$File,
    [switch]$ReadOnly,
    [string]$Session,
    [ValidateNotNullOrEmpty()]
    [string]$Harness = "cli",
    [ValidateNotNullOrEmpty()]
    [string]$TaskId,
    [ValidateSet("Codex", "OpenCode")]
    [string]$Backend = "Codex",
    [ValidateNotNullOrEmpty()]
    [string]$Model,
    [ValidatePattern('^[a-z]+$')]
    [string]$Effort,
    [int]$Timeout = 600,
    [string]$Opencode = "opencode",
    [string]$Codex = "codex"
)

$ErrorActionPreference = "Stop"
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $utf8NoBom
$OutputEncoding = $utf8NoBom

if ($env:SCRIPTSABER_AI_ACTIVE -eq "1") {
    [Console]::Error.WriteLine("error: recursive ai.ps1 call is forbidden. You are already running as the worker subagent; perform the task directly.")
    exit 2
}

function Quote-WinArg([string]$Value) {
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

if ([string]::IsNullOrEmpty($Prompt) -and [string]::IsNullOrEmpty($File)) {
    [Console]::Error.WriteLine("Usage: .\tools\ai.ps1 [-Backend Codex|OpenCode] [-ReadOnly] [-Session <id>] [-Harness <name>] [-TaskId <id>] [-Model <id>] [-Effort <level>] [-Timeout <sec>] (<prompt> | -File <path>)")
    [Console]::Error.WriteLine("-Model and -Effort are available with the Codex backend.")
    exit 2
}
if (-not [string]::IsNullOrEmpty($Prompt) -and -not [string]::IsNullOrEmpty($File)) {
    [Console]::Error.WriteLine("error: specify either <prompt> or -File, not both.")
    exit 2
}
if ($Timeout -le 0 -or $Timeout -gt [int]::MaxValue / 1000) {
    [Console]::Error.WriteLine("error: -Timeout must be between 1 and 2147483 seconds.")
    exit 2
}
$useCodex = $Backend -eq "Codex"
$overrideModel = $PSBoundParameters.ContainsKey("Model")
$overrideEffort = $PSBoundParameters.ContainsKey("Effort")
if (-not $useCodex -and ($overrideModel -or $overrideEffort)) {
    [Console]::Error.WriteLine("error: -Model and -Effort are available with the Codex backend.")
    exit 2
}

$message = if (-not [string]::IsNullOrEmpty($File)) {
    if (-not (Test-Path -LiteralPath $File)) {
        [Console]::Error.WriteLine("error: file not found: $File")
        exit 2
    }
    [System.IO.File]::ReadAllText((Resolve-Path -LiteralPath $File).Path, $utf8NoBom)
} else {
    $Prompt
}

if ([string]::IsNullOrWhiteSpace($message)) {
    [Console]::Error.WriteLine("error: prompt is empty.")
    exit 2
}
if (-not $useCodex -and $message.Length -gt 30000) {
    [Console]::Error.WriteLine("error: prompt exceeds 30,000 characters (Windows command-line limit).")
    exit 2
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$agent = if ($ReadOnly) { "ai-read" } else { "ai-worker" }
$isWindowsHost = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
$backendName = if ($useCodex) { "Codex" } else { "OpenCode" }
$executable = if ($useCodex) { $Codex } else { $Opencode }

$argList = [System.Collections.Generic.List[string]]::new()

if ($useCodex) {
    $resolvedModel = if ($overrideModel) { $Model } elseif ($ReadOnly) { "gpt-6-luna" } else { "gpt-6.2-sol" }
    $resolvedEffort = if ($overrideEffort) { $Effort.ToLowerInvariant() } elseif ($ReadOnly) { "high" } else { "medium" }
    $sandbox = if ($ReadOnly) { "read-only" } else { "workspace-write" }
    $argList.AddRange([string[]]@(
        "exec", "--json", "--sandbox", $sandbox, "--model", $resolvedModel,
        "-c", "model_reasoning_effort=$resolvedEffort", "-c", "approval_policy=never",
        "--disable", "multi_agent", "--disable", "multi_agent_v2"
    ))
    # Without a Windows sandbox mode, Codex silently runs with the whole drive read-only and rejects shell commands.
    if ($isWindowsHost) { $argList.AddRange([string[]]@("-c", 'windows.sandbox="unelevated"')) }
    if ($Session) { $argList.AddRange([string[]]@("resume", $Session)) }
    $argList.Add("-")
    $workerInstructions = @'
あなたは作業を委任された実行担当です。指示の範囲で直接作業を完結させてください。追加のサブエージェントや AI CLI に再委任せず、確認が必要な点は報告してください。
Git の履歴、ブランチ、作業ツリーを書き換える Git 操作は行わず、秘密情報を読み取らないでください。変更したファイル、検証の結果、未確認事項を報告してください。
'@
    if ($ReadOnly) {
        $workerInstructions += "`n読み取り専用です。ファイルや外部サービスのデータを変更しないでください。"
    }
    $message = "$workerInstructions`n`n$message"
} else {
    $resolvedModel = "openrouter/deepseek/deepseek-v4.1-flash-1017"
    $resolvedEffort = "high"
    $argList.AddRange([string[]]@("run", "--standalone", "--format", "json", "--agent", $agent, "--model", "$resolvedModel#$resolvedEffort"))
    if ($Session) { $argList.AddRange([string[]]@("--session", $Session)) }
    $argList.Add($message)
}

$history = Join-Path $PSScriptRoot 'ai-log.ps1'
$kind = if ($ReadOnly) { 'research' } else { 'implementation' }
$startArgs = @{
    Harness = $Harness
    Backend = $backendName
    Kind = $kind
    Model = $resolvedModel
    Effort = $resolvedEffort
    Request = $message
}
if ($TaskId) { $startArgs.TaskId = $TaskId }
$attemptId = & $history -Start @startArgs
if (-not $TaskId) { $TaskId = $attemptId }
$result = @{ AttemptId = $attemptId; Execution = 'failed' }
if ($Session) { $result.SessionId = $Session }
$latestLog = '-'

try {
    $cmd = Get-Command $executable -CommandType Application, ExternalScript -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $cmd -and $isWindowsHost) {
        $freshPath = @([Environment]::GetEnvironmentVariable("Path", "Machine"), [Environment]::GetEnvironmentVariable("Path", "User")) -join ";"
        $env:PATH = "$env:PATH;$freshPath"
        $cmd = Get-Command $executable -CommandType Application, ExternalScript -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    if (-not $cmd) {
        [Console]::Error.WriteLine("error: $backendName executable not found: $executable")
        $result.ExitCode = 2
        exit 2
    }

    $execFile = $cmd.Source
    if ($isWindowsHost -and $execFile -match '\.(cmd|bat)$') {
        $shim = [System.IO.Path]::ChangeExtension($execFile, ".ps1")
        if (Test-Path -LiteralPath $shim -PathType Leaf) { $execFile = $shim }
    }

    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $processArgs = $argList
    if ($execFile -match '\.ps1$') {
        $shellName = if ($PSVersionTable.PSEdition -eq "Desktop") {
            "powershell.exe"
        } elseif ($isWindowsHost) {
            "pwsh.exe"
        } else {
            "pwsh"
        }
        $processArgs = @("-NoProfile", "-NonInteractive")
        if ($isWindowsHost) { $processArgs += "-ExecutionPolicy", "Bypass" }
        if ($useCodex) {
            # Windows PowerShell's -File parser cannot forward Codex's lone "-" argument.
            $psi.EnvironmentVariables["SCRIPTSABER_AI_SHIM_PATH"] = $execFile
            $psi.EnvironmentVariables["SCRIPTSABER_AI_SHIM_ARGS"] = ConvertTo-Json -InputObject ($argList.ToArray()) -Compress
            $processArgs += "-Command", '$shimArgs = ConvertFrom-Json $env:SCRIPTSABER_AI_SHIM_ARGS; & $env:SCRIPTSABER_AI_SHIM_PATH @shimArgs; exit $LASTEXITCODE'
        } else {
            $processArgs += @("-File", $execFile) + $argList.ToArray()
        }
        $execFile = Join-Path $PSHOME $shellName
    }
    $psi.FileName = $execFile
    if ($psi.PSObject.Properties["ArgumentList"]) {
        foreach ($argument in $processArgs) { $psi.ArgumentList.Add($argument) }
    } else {
        $psi.Arguments = ($processArgs | ForEach-Object { Quote-WinArg $_ }) -join " "
    }
    $psi.WorkingDirectory = $repoRoot
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8NoBom
    $psi.StandardErrorEncoding = $utf8NoBom
    if ($useCodex) {
        if ($psi.PSObject.Properties["StandardInputEncoding"]) {
            $psi.StandardInputEncoding = $utf8NoBom
        } else {
            [Console]::InputEncoding = $utf8NoBom
        }
    } else {
        $psi.EnvironmentVariables["OPENCODE_CONFIG"] = Join-Path $PSScriptRoot "ai-opencode.jsonc"
    }
    $psi.EnvironmentVariables["SCRIPTSABER_AI_ACTIVE"] = "1"

    $proc = [System.Diagnostics.Process]::new()
    $proc.StartInfo = $psi
    try {
        [void]$proc.Start()
    } catch {
        [Console]::Error.WriteLine("error: failed to start ${backendName}: $($_.Exception.Message)")
        $proc.Dispose()
        $result.ExitCode = 2
        exit 2
    }

    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $timeoutMs = $Timeout * 1000
    $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
    $stderrTask = $proc.StandardError.ReadToEndAsync()
    $timedOut = $false
    $inputError = $null
    try {
        if ($useCodex) { $timedOut = -not $proc.StandardInput.WriteAsync($message).Wait($timeoutMs) }
        if (-not $timedOut) { $proc.StandardInput.Close() }
    } catch {
        $inputError = $_.Exception.GetBaseException().Message
    }

    if (-not $timedOut) {
        $remainingMs = [int][Math]::Max(0, $timeoutMs - $timer.ElapsedMilliseconds)
        $timedOut = -not $proc.WaitForExit($remainingMs)
    }
    if ($timedOut) {
        $result.Execution = 'timed_out'
        $result.ExitCode = 1
    }
    if ($timedOut -and -not $proc.HasExited) {
        try {
            if ($isWindowsHost -and $PSVersionTable.PSEdition -eq 'Desktop') {
                & {
                    $ErrorActionPreference = 'SilentlyContinue'
                    & taskkill.exe /T /F /PID $proc.Id 2>$null | Out-Null
                }
            } else {
                $proc.Kill($true)
            }
        } catch {
            if (-not $proc.HasExited) {
                [Console]::Error.WriteLine("warning: could not stop backend process tree: $_")
            }
        }
        if (-not $proc.HasExited) {
            try { $proc.Kill() } catch {
                if (-not $proc.HasExited) {
                    [Console]::Error.WriteLine("warning: could not stop backend process: $_")
                }
            }
        }
        [void]$proc.WaitForExit(5000)
    }

    # A surviving descendant can keep the redirected pipe open after a timeout.
    $stdoutText = if (-not $timedOut -or $stdoutTask.Wait(1000)) { $stdoutTask.GetAwaiter().GetResult() } else { '' }
    $stderrText = if (-not $timedOut -or $stderrTask.Wait(1000)) { $stderrTask.GetAwaiter().GetResult() } else { '' }
    $exitCode = if ($timedOut) { -1 } else { $proc.ExitCode }
    $proc.Dispose()

    $sessionId = ""
    $cost = [decimal]0
    $costReported = $false
    $missingStepCost = $false
    $stopMessageId = $null
    $texts = [System.Collections.Generic.List[object]]::new()
    $reply = ""
    $completed = $false
    $turnError = ""

    foreach ($line in ($stdoutText -split "`r?`n")) {
        $trimmed = $line.Trim()
        if ($trimmed.Length -eq 0) { continue }
        try {
            $ev = $trimmed | ConvertFrom-Json
        } catch {
            continue
        }
        if ($useCodex) {
            switch ($ev.type) {
                "thread.started" { $sessionId = [string]$ev.thread_id }
                "item.completed" {
                    if ($ev.item.type -eq "agent_message") { $reply = [string]$ev.item.text }
                }
                "turn.completed" { $completed = $true }
                "turn.failed" {
                    $completed = $false
                    $turnError = [string]$ev.error.message
                }
                "error" { $turnError = [string]$ev.message }
            }
            continue
        }
        if ($ev.PSObject.Properties["sessionID"] -and $ev.sessionID) {
            $sessionId = [string]$ev.sessionID
        } elseif ($ev.PSObject.Properties["part"] -and $ev.part -and $ev.part.PSObject.Properties["sessionID"] -and $ev.part.sessionID) {
            $sessionId = [string]$ev.part.sessionID
        }
        if (-not ($ev.PSObject.Properties["part"] -and $ev.part)) { continue }
        $part = $ev.part
        switch ($ev.type) {
            "text" {
                $mid = if ($part.PSObject.Properties["messageID"]) { [string]$part.messageID } else { "" }
                $txt = if ($part.PSObject.Properties["text"]) { [string]$part.text } else { "" }
                $texts.Add([PSCustomObject]@{ MessageId = $mid; Text = $txt })
            }
            "step_finish" {
                if ($part.PSObject.Properties["cost"] -and $null -ne $part.cost) {
                    $cost += [decimal]$part.cost
                    $costReported = $true
                } else {
                    $missingStepCost = $true
                }
                if ($part.PSObject.Properties["reason"] -and $part.reason -eq "stop" -and $part.PSObject.Properties["messageID"]) {
                    $stopMessageId = [string]$part.messageID
                }
            }
        }
    }

    if (-not $useCodex) {
        $completed = $null -ne $stopMessageId
        if ($completed) {
            $reply = (($texts | Where-Object { $_.MessageId -eq $stopMessageId } | ForEach-Object { $_.Text }) -join "")
        } elseif ($texts.Count -gt 0) {
            $lastMid = $texts[$texts.Count - 1].MessageId
            $reply = (($texts | Where-Object { $_.MessageId -eq $lastMid } | ForEach-Object { $_.Text }) -join "")
        }
    }

    if ($reply.Length -gt 0) {
        [Console]::Out.Write($reply)
        if (-not $reply.EndsWith("`n")) { [Console]::Out.WriteLine() }
    }

    if ($timedOut) {
        [Console]::Error.WriteLine("error: timed out after $Timeout seconds.")
    }
    if ($inputError -and -not $timedOut) {
        [Console]::Error.WriteLine("error: could not send the prompt: $inputError")
    }
    if (-not [string]::IsNullOrWhiteSpace($stderrText) -and ($timedOut -or $exitCode -ne 0 -or -not $completed -or $reply.Length -eq 0)) {
        [Console]::Error.WriteLine($stderrText.TrimEnd())
    }
    if (-not $completed -and -not $timedOut) {
        if ($turnError) {
            [Console]::Error.WriteLine("error: $turnError")
        } elseif ($exitCode -eq 0) {
            [Console]::Error.WriteLine("error: $backendName did not report a completed turn.")
        }
    }

    if ($sessionId) { $result.SessionId = $sessionId }
    $result.Report = $reply
    if (-not $timedOut) {
        if ($exitCode -ne 0) {
            $result.ExitCode = $exitCode
        } elseif (-not $completed -or $inputError) {
            $result.ExitCode = 1
        } else {
            $result.Execution = 'completed'
            $result.ExitCode = 0
        }
    }
    if ($costReported) {
        $result.CostUsd = $cost
        $result.CostPartial = $missingStepCost -or $result.Execution -ne 'completed'
    }

    try {
        $logDir = Join-Path $repoRoot 'target/ai'
        [void][System.IO.Directory]::CreateDirectory($logDir)
        [System.IO.File]::WriteAllText((Join-Path $logDir 'last.jsonl'), $stdoutText, $utf8NoBom)
        [System.IO.File]::WriteAllText((Join-Path $logDir 'last.stderr.log'), $stderrText, $utf8NoBom)
        $latestLog = 'target/ai/last.jsonl'
    } catch {
        [Console]::Error.WriteLine("warning: could not save latest backend output: $_")
    }
    exit $result.ExitCode
} finally {
    & $history -Finish @result
    $costLabel = if ($result.ContainsKey('CostUsd')) {
        '$' + $result.CostUsd.ToString('0.0000', [System.Globalization.CultureInfo]::InvariantCulture)
    } else {
        '-'
    }
    $sessionLabel = if ($result.SessionId) { $result.SessionId } else { '-' }
    [Console]::Out.WriteLine("---")
    [Console]::Out.WriteLine("[ai] backend=$backendName mode=$agent model=$resolvedModel effort=$resolvedEffort session=$sessionLabel cost=$costLabel log=$latestLog task=$TaskId attempt=$attemptId")
    if ($ReadOnly) {
        [Console]::Out.WriteLine("[必須確認] 根拠を確認してから、試行 ID を指定して tools/ai-log.ps1 -Review で受け入れ判定と所見を記録してください。")
    } else {
        [Console]::Out.WriteLine("[必須確認] 差分とテスト結果を確認してから、試行 ID を指定して tools/ai-log.ps1 -Review で受け入れ判定と所見を記録してください。")
    }
}
